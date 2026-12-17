//! rollback 阶段：还原备份并启动旧进程

use crate::config::Config;
use crate::process;
use crate::progress::Progress;
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

/// 还原备份并启动旧进程（始终分离，忽略生命周期配置，重试 `max_attempts` 次）
pub(crate) fn execute(config: &Config, backup: Option<&Path>, progress: &Progress) -> Result<()> {
    let backup = match backup {
        Some(backup) => backup,
        None => bail!("backup location is empty; nothing to restore"),
    };
    tracing::info!(
        "rollback stage started: restore={} fallback={:?} max_attempts={}",
        backup.display(),
        config.rollback.fallback_executable,
        config.rollback.max_attempts
    );
    fs::metadata(backup).with_context(|| format!("backup location {}", backup.display()))?;

    // 1. 还原：备份为完整复制，回滚亦为完整复制
    progress.update(format!(
        "[rollback] restoring {} -> {}",
        backup.display(),
        config.update.target.display()
    ));
    super::update::copy_dir_skipping_dst(backup, &config.update.target, &config.update.preserve)
        .with_context(|| format!("restore {} -> {}", backup.display(), config.update.target.display()))?;
    tracing::info!("restored {} -> {}", backup.display(), config.update.target.display());
    progress.update("[rollback] backup restored");

    // 2. 启动旧进程（fallback 为空时仅还原，不启动任何进程）
    let Some(fallback) = &config.rollback.fallback_executable else {
        tracing::warn!("fallback_executable is empty; backup restored, no process launched");
        return Ok(());
    };
    fs::metadata(fallback).with_context(|| format!("fallback executable {}", fallback.display()))?;

    let attempts = config.rollback.max_attempts;
    let mut last_error = None;
    for attempt in 0..attempts {
        progress.update(format!(
            "[rollback] launching fallback (attempt {}/{})",
            attempt + 1,
            attempts
        ));
        let mut command = Command::new(fallback);
        if let Some(parent) = fallback.parent() {
            command.current_dir(parent);
        }
        process::configure_detached(&mut command);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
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
    Err(anyhow::anyhow!(
        "fallback executable {} failed after {attempts} attempts: {}",
        fallback.display(),
        last_error.map(|error| error.to_string()).unwrap_or_default()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::paths::TEST_DATA_PATH;
    use crate::config::{Backup, Config, Execution, Launch, Rollback, Runtime, Update, Wait};
    use crate::progress::Progress;
    use std::path::PathBuf;

    fn scratch(tag: &str) -> PathBuf {
        let root = PathBuf::from(TEST_DATA_PATH).join(format!("updater-rollback-{tag}-{}", std::process::id()));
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
                preserve: Vec::new(),
                clean_before_copy: true,
                backup: Backup::default(),
            },
            launch: Launch {
                execution: Execution {
                    mode: Default::default(),
                    path: target.join("app.exe"),
                    interpreter: Vec::new(),
                },
                context: Default::default(),
                lifecycle: Default::default(),
            },
            rollback: Rollback::default(),
        }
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

        let config = config(&target);
        execute(&config, Some(&backup), &Progress::new(false)).unwrap();
        assert_eq!(fs::read_to_string(target.join("app.exe")).unwrap(), "old");
        assert_eq!(fs::read_to_string(target.join("nested/data.txt")).unwrap(), "old data");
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

        let mut config = config(&target);
        config.update.preserve = vec![target.join("temp")];
        execute(&config, Some(&backup), &Progress::new(false)).unwrap();
        assert_eq!(fs::read_to_string(target.join("app.exe")).unwrap(), "old");
        assert_eq!(fs::read_to_string(target.join("temp/state.txt")).unwrap(), "live state");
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
        config.rollback.fallback_executable = Some(root.join("missing.exe"));
        config.rollback.max_attempts = 2;

        let error = execute(&config, Some(&backup), &Progress::new(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("fallback executable"), "{error}");
        let _ = fs::remove_dir_all(root);
    }
}
