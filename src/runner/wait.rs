//! wait 阶段：轮询等待旧进程退出，超时后按配置强杀或失败

use crate::config::Wait;
use crate::process;
use crate::progress::Progress;
use anyhow::{Result, bail};
use std::time::{Duration, Instant};

const KILL_SETTLE_TIMEOUT: Duration = Duration::from_secs(5);
const KILL_POLL_INTERVAL: Duration = Duration::from_millis(100);
const DEFAULT_INTERVAL_MS: u64 = 250;

/// 等待 `pids` 全部退出；空列表或没有存活进程时直接跳过
pub(crate) fn wait_for_exit(config: &Wait, progress: &Progress) -> Result<()> {
    let mut alive = alive_pids(&config.pids);
    if alive.is_empty() {
        tracing::info!(
            "wait stage skipped: no live process to wait (pids={:?})",
            config.pids
        );
        return Ok(());
    }

    let interval_ms = if config.interval == 0 {
        DEFAULT_INTERVAL_MS
    } else {
        config.interval
    };
    tracing::info!(
        "waiting for {} process(es) to exit: {:?} (timeout={}ms, interval={}ms, force_kill={})",
        alive.len(),
        alive,
        config.timeout,
        interval_ms,
        config.force_kill
    );

    let deadline = Instant::now() + Duration::from_millis(config.timeout);
    while !alive.is_empty() {
        let now = Instant::now();
        if now >= deadline {
            tracing::warn!(
                "wait timeout after {}ms: process(es) {:?} still alive",
                config.timeout,
                alive
            );
            if !config.force_kill {
                bail!(
                    "wait timeout: process(es) {alive:?} still alive after {}ms",
                    config.timeout
                );
            }
            tracing::info!("force killing process(es): {:?}", alive);
            progress.update(format!("[wait] force killing {} process(es)", alive.len()));
            for pid in &alive {
                process::kill(*pid)
                    .map_err(|error| anyhow::anyhow!("wait timeout and force kill failed: {error}"))?;
            }
            tracing::info!("kill signal sent, waiting for all target process(es) to fully exit");
            progress.update("[wait] kill signal sent, waiting to fully exit");
            let kill_deadline = Instant::now() + KILL_SETTLE_TIMEOUT;
            loop {
                let still = alive_pids(&config.pids);
                if still.is_empty() {
                    tracing::info!("all target process(es) fully exited");
                    progress.update("[wait] all target processes fully exited");
                    return Ok(());
                }
                if Instant::now() >= kill_deadline {
                    bail!("process(es) {still:?} terminated but still reported alive");
                }
                let remaining = kill_deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis();
                progress.update(format!(
                    "[wait] {} process(es) still reported alive after kill ({remaining}ms remaining)",
                    still.len()
                ));
                std::thread::sleep(KILL_POLL_INTERVAL);
            }
        }

        let remaining = deadline.saturating_duration_since(now).as_millis();
        progress.update(format!(
            "[wait] {} process(es) still alive ({alive:?}), {remaining}ms remaining",
            alive.len()
        ));
        tracing::info!(
            "process(es) {:?} still alive, keep waiting (remaining {remaining}ms)",
            alive
        );
        // 轮询间隔大于剩余超时时间时不要睡过头，保证超时边界准确
        let sleep = Duration::from_millis(interval_ms).min(deadline.saturating_duration_since(now));
        std::thread::sleep(sleep);
        alive = alive_pids(&config.pids);
    }

    tracing::info!("all target process(es) already exited, wait stage done");
    progress.update("[wait] all target processes exited");
    Ok(())
}

/// 当前仍存活的 PID，跳过 0 与重复项，保持输入顺序
pub(crate) fn alive_pids(pids: &[u32]) -> Vec<u32> {
    let mut seen = Vec::with_capacity(pids.len());
    let mut alive = Vec::new();
    for &pid in pids {
        if pid == 0 || seen.contains(&pid) {
            continue;
        }
        seen.push(pid);
        if process::exists(pid) {
            alive.push(pid);
        }
    }
    alive
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Wait;
    use crate::progress::Progress;

    #[test]
    fn empty_pids_skip_wait() {
        let config = Wait {
            pids: Vec::new(),
            timeout: 10,
            force_kill: false,
            interval: 1,
        };
        wait_for_exit(&config, &Progress::new(false)).unwrap();
    }

    #[test]
    fn alive_pids_deduplicates_and_skips_zero() {
        let current = std::process::id();
        let alive = alive_pids(&[0, current, current]);
        assert_eq!(alive, vec![current]);
        assert!(alive_pids(&[0]).is_empty());
    }

    #[test]
    fn timeout_without_force_kill_fails() {
        let config = Wait {
            pids: vec![std::process::id()],
            timeout: 0,
            force_kill: false,
            interval: 250,
        };
        let error = wait_for_exit(&config, &Progress::new(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("wait timeout"), "{error}");
    }
}
