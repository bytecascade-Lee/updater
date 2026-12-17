//! recovery 阶段：还原备份并重新启动旧进程

use crate::config::{Config, RecoveryLaunch};
use crate::process;
use crate::progress::Progress;
use anyhow::{Context, Result, anyhow, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// 执行恢复：按 `recovery.restore` 还原备份，再按 `recovery.launch` 重新启动旧进程
///
/// 还原与启动彼此独立：即使还原失败也会尝试启动旧进程；两者都尝试完后汇总错误。
pub(crate) fn execute(config: &Config, backup: Option<&Path>, progress: &Progress) -> Result<()> {
    tracing::info!(
        "recovery stage started: restore={} launch={:?} max_attempts={}",
        config.recovery.restore,
        config
            .recovery
            .launch
            .as_ref()
            .map(|launch| launch.execution.path.display().to_string()),
        config.recovery.max_attempts
    );

    let mut errors: Vec<anyhow::Error> = Vec::new();

    if config.recovery.restore
        && let Err(error) = restore(config, backup, progress)
    {
        tracing::error!("restore failed: {error:#}");
        errors.push(error);
    }

    match &config.recovery.launch {
        Some(recovery_launch) => {
            if let Err(error) = relaunch(config, recovery_launch, progress) {
                tracing::error!("fallback launch failed: {error:#}");
                errors.push(error);
            }
        }
        None => tracing::warn!("recovery.launch is empty; no process launched"),
    }

    if errors.is_empty() {
        Ok(())
    } else {
        let messages: Vec<String> = errors.iter().map(|error| format!("{error:#}")).collect();
        bail!("{}", messages.join("; "))
    }
}

/// 还原备份：先清理 target 中未保留的内容再拷贝，避免失败更新残留新文件
fn restore(config: &Config, backup: Option<&Path>, progress: &Progress) -> Result<()> {
    let backup = match backup {
        Some(backup) => backup,
        None => bail!("backup location is empty; nothing to restore"),
    };
    fs::metadata(backup).with_context(|| format!("backup location {}", backup.display()))?;
    let preserve = config.update.preserve_paths();
    let self_path = std::env::current_exe().ok();
    let log_file = crate::logger::file_path()
        .map(PathBuf::from)
        .or_else(|| config.runtime.log.file.clone());

    progress.update(format!(
        "[recovery] cleaning {} before restore",
        config.update.target.display()
    ));
    tracing::info!("cleaning target before restore: {}", config.update.target.display());
    super::update::clean_target(&config.update.target, &preserve, self_path.as_deref(), log_file.as_deref())
        .with_context(|| format!("clean before restore {}", config.update.target.display()))?;

    progress.update(format!(
        "[recovery] restoring {} -> {}",
        backup.display(),
        config.update.target.display()
    ));
    super::update::copy_dir_skipping_dst(backup, &config.update.target, &preserve)
        .with_context(|| format!("restore {} -> {}", backup.display(), config.update.target.display()))?;
    tracing::info!("restored {} -> {}", backup.display(), config.update.target.display());
    progress.update("[recovery] backup restored");
    Ok(())
}

/// 按恢复启动配置拉起旧进程（始终分离，重试 `max_attempts` 次）
fn relaunch(config: &Config, recovery_launch: &RecoveryLaunch, progress: &Progress) -> Result<()> {
    let execution = &recovery_launch.execution;
    fs::metadata(&execution.path).with_context(|| format!("fallback executable {}", execution.path.display()))?;
    let context = recovery_launch.resolve_context(&config.launch.context);

    let attempts = config.recovery.max_attempts;
    let mut last_error = None;
    for attempt in 0..attempts {
        progress.update(format!(
            "[recovery] launching fallback (attempt {}/{})",
            attempt + 1,
            attempts
        ));
        let mut command = super::launch::build_command(execution, &context)?;
        process::suppress_console_window(&mut command);
        command.stdout(Stdio::null()).stderr(Stdio::null());
        match command.spawn() {
            Ok(child) => {
                tracing::info!("fallback process launched (pid {})", child.id());
                return Ok(());
            }
            Err(error) => {
                tracing::error!("fallback launch attempt {}/{} failed: {error}", attempt + 1, attempts);
                last_error = Some(error);
            }
        }
    }
    Err(anyhow!(
        "fallback executable {} failed after {attempts} attempts: {}",
        execution.path.display(),
        last_error.map(|error| error.to_string()).unwrap_or_default()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::paths::TEST_DATA_PATH;
    use crate::config::{
        Backup, Config, Context, Execution, ExecutionMode, Launch, Recovery, RecoveryLaunch, Runtime, Update, UpdateMode,
        Wait,
    };
    use crate::progress::Progress;
    use std::path::PathBuf;

    fn scratch(tag: &str) -> PathBuf {
        let root = PathBuf::from(TEST_DATA_PATH).join(format!("updater-recovery-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn config(target: &Path) -> Config {
        Config {
            schema: String::new(),
            version: 4,
            runtime: Runtime::default(),
            wait: Wait::default(),
            update: Update {
                source: target.join("src"),
                target: target.to_path_buf(),
                mode: UpdateMode::Replace,
                preserve: Vec::new(),
            },
            backup: Backup::default(),
            launch: Launch {
                execution: Execution {
                    mode: Default::default(),
                    path: target.join("app.exe"),
                    interpreter: Vec::new(),
                },
                context: Default::default(),
                lifecycle: Default::default(),
            },
            recovery: Recovery {
                restore: true,
                launch: None,
                max_attempts: 1,
            },
        }
    }

    fn cmd_exe() -> PathBuf {
        std::env::var_os("ComSpec")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"))
    }

    /// 还原失败时仍尝试启动旧进程，并返回汇总错误
    #[test]
    fn launch_is_attempted_when_restore_fails() {
        let root = scratch("best-effort");
        let marker = root.join("marker.txt");
        let mut config = config(&root.join("app"));
        config.recovery.launch = Some(RecoveryLaunch {
            execution: Execution {
                mode: ExecutionMode::Direct,
                path: cmd_exe(),
                interpreter: Vec::new(),
            },
            context: Context {
                workspace: Some(root.clone()),
                args: Some(vec!["/c".to_owned(), "echo ok > marker.txt".to_owned()]),
                env: None,
            },
        });

        let error = execute(&config, None, &Progress::new(false)).unwrap_err().to_string();
        assert!(error.contains("backup location is empty"), "{error}");

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !marker.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(marker.exists(), "还原失败时仍应尝试启动 fallback");
        let _ = fs::remove_dir_all(root);
    }

    /// 备份完整还原到 target；fallback 为空时只还原不启动
    #[test]
    fn restores_backup_without_fallback() {
        let root = scratch("restore");
        let backup = root.join("backup");
        let target = root.join("app");
        fs::create_dir_all(backup.join("nested")).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(backup.join("app.exe"), "old").unwrap();
        fs::write(backup.join("nested/data.txt"), "old data").unwrap();
        fs::write(target.join("app.exe"), "new").unwrap();
        fs::write(target.join("stale.txt"), "leftover").unwrap();

        let config = config(&target);
        execute(&config, Some(&backup), &Progress::new(false)).unwrap();
        assert_eq!(fs::read_to_string(target.join("app.exe")).unwrap(), "old");
        assert_eq!(fs::read_to_string(target.join("nested/data.txt")).unwrap(), "old data");
        assert!(!target.join("stale.txt").exists(), "还原前清理应移除本次更新残留的新文件");
        let _ = fs::remove_dir_all(root);
    }

    /// 还原不得覆盖 preserve 目录中的现有文件
    #[test]
    fn restore_skips_preserved_entries() {
        let root = scratch("preserve");
        let backup = root.join("backup");
        let target = root.join("app");
        fs::create_dir_all(backup.join("temp")).unwrap();
        fs::create_dir_all(target.join("temp")).unwrap();
        fs::write(backup.join("app.exe"), "old").unwrap();
        fs::write(backup.join("temp/state.txt"), "backup state").unwrap();
        fs::write(target.join("app.exe"), "new").unwrap();
        fs::write(target.join("temp/state.txt"), "live state").unwrap();
        fs::write(target.join("stale.txt"), "leftover").unwrap();
        fs::write(target.join("live.log"), "live log").unwrap();

        let mut config = config(&target);
        config.update.preserve = vec![PathBuf::from("temp")];
        config.runtime.log.file = Some(target.join("live.log"));
        execute(&config, Some(&backup), &Progress::new(false)).unwrap();
        assert_eq!(fs::read_to_string(target.join("app.exe")).unwrap(), "old");
        assert_eq!(fs::read_to_string(target.join("temp/state.txt")).unwrap(), "live state");
        assert_eq!(fs::read_to_string(target.join("live.log")).unwrap(), "live log");
        assert!(!target.join("stale.txt").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn missing_backup_is_error() {
        let root = scratch("missing");
        let target = root.join("app");
        fs::create_dir_all(&target).unwrap();
        let config = config(&target);

        let error = execute(&config, None, &Progress::new(false)).unwrap_err().to_string();
        assert!(error.contains("backup location is empty"), "{error}");
        let error = execute(&config, Some(&root.join("nope")), &Progress::new(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("backup location"), "{error}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn missing_fallback_is_error() {
        let root = scratch("fallback");
        let backup = root.join("backup");
        let target = root.join("app");
        fs::create_dir_all(&backup).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(backup.join("app.exe"), "old").unwrap();
        let mut config = config(&target);
        config.recovery.launch = Some(RecoveryLaunch {
            execution: Execution {
                mode: ExecutionMode::Direct,
                path: root.join("missing.exe"),
                interpreter: Vec::new(),
            },
            context: Default::default(),
        });
        config.recovery.max_attempts = 2;

        let error = execute(&config, Some(&backup), &Progress::new(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("fallback executable"), "{error}");
        let _ = fs::remove_dir_all(root);
    }
}
