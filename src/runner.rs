//! 更新流程编排：wait → update → launch →（可选恢复）
//!
//! 退出码：0 成功；2 wait 失败；3 update 失败；4 launch 失败（含恢复成功）；
//! 5 recovery 失败。
//!
//! 备份清理（`backup.cleanup_on_success`）绑定在 launch 阶段成功返回之后：
//! 只要 launch 仍可能失败触发恢复，备份就必须保留。

mod launch;
mod rollback;
mod update;
mod wait;

use crate::config::Config;
use crate::logger;
use crate::progress::Progress;
use std::path::PathBuf;

pub const EXIT_OK: u8 = 0;
pub const EXIT_WAIT_FAILED: u8 = 2;
pub const EXIT_UPDATE_FAILED: u8 = 3;
pub const EXIT_LAUNCH_FAILED: u8 = 4;
pub const EXIT_ROLLBACK_FAILED: u8 = 5;

/// 按序执行更新流程并返回进程退出码
///
/// 无论成功或失败，返回前都会终止进度状态行。
pub fn run(config: &Config, progress: &Progress) -> u8 {
    let code = run_inner(config, progress);
    progress.finish();
    code
}

fn run_inner(config: &Config, progress: &Progress) -> u8 {
    // 日志实际落盘文件优先（目录写法会被 logger 解析成具体文件名），退回配置值
    let log_file = logger::file_path()
        .map(PathBuf::from)
        .or_else(|| config.runtime.log.file.clone());

    if let Err(error) = wait::wait_for_exit(&config.wait, progress) {
        tracing::error!("wait stage failed: {error:#}");
        return EXIT_WAIT_FAILED;
    }

    let backup = match update::execute(&config.update, &config.backup, log_file.as_deref(), progress) {
        Ok(backup) => backup,
        Err(failure) => {
            tracing::error!("update stage failed: {:#}", failure.error);
            if recovery_enabled(config) {
                tracing::warn!("update failed; attempting recovery");
                if let Err(error) = rollback::execute(config, failure.backup.as_deref(), progress) {
                    tracing::error!("recovery stage failed: {error:#}");
                    return EXIT_ROLLBACK_FAILED;
                }
                tracing::warn!("recovery completed after update failure");
            }
            return EXIT_UPDATE_FAILED;
        }
    };

    if let Err(error) = launch::execute(&config.launch, progress) {
        tracing::error!("launch stage failed: {error:#}");
        if recovery_enabled(config) {
            tracing::warn!("launch failed; attempting recovery");
            if let Err(error) = rollback::execute(config, backup.as_deref(), progress) {
                tracing::error!("recovery stage failed: {error:#}");
                return EXIT_ROLLBACK_FAILED;
            }
            tracing::warn!("recovery completed; new process was not started");
            return EXIT_LAUNCH_FAILED;
        }
        return EXIT_LAUNCH_FAILED;
    }

    if config.backup.enabled && config.backup.cleanup_on_success {
        update::cleanup_backup(&config.update, backup.as_deref(), progress);
    }

    tracing::info!("updater finished successfully");
    EXIT_OK
}

fn recovery_enabled(config: &Config) -> bool {
    config.recovery.restore || config.recovery.launch.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::paths::TEST_DATA_PATH;
    use crate::config::{
        Backup, Config, Context, DEFAULT_WAIT_TIMEOUT, Execution, ExecutionMode, Launch, Lifecycle, Recovery,
        RecoveryLaunch, Runtime, Update, UpdateMode, Wait,
    };
    use std::fs;
    use std::path::{Path, PathBuf};

    fn scratch(tag: &str) -> PathBuf {
        let dir = PathBuf::from(TEST_DATA_PATH).join(format!("updater-runner-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn cmd_exe() -> PathBuf {
        std::env::var_os("ComSpec")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"))
    }

    /// 用 `cmd.ex` 作为可执行目标
    fn cmd_execution() -> Execution {
        Execution {
            mode: ExecutionMode::Direct,
            path: cmd_exe(),
            interpreter: Vec::new(),
        }
    }

    fn launch(execution: Execution, args: Vec<String>, stay_alive: i64) -> Launch {
        Launch {
            execution,
            context: Context {
                workspace: None,
                args,
                env: Default::default(),
            },
            lifecycle: Lifecycle {
                stay_alive,
                ..Lifecycle::default()
            },
        }
    }

    fn base_config(root: &Path) -> Config {
        let source = root.join("src");
        let target = root.join("app");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(source.join("app.txt"), "new").unwrap();
        fs::write(target.join("app.txt"), "old").unwrap();
        Config {
            schema: String::new(),
            version: 4,
            runtime: Runtime::default(),
            wait: Wait {
                pids: Vec::new(),
                timeout: DEFAULT_WAIT_TIMEOUT,
                force_kill: false,
                interval: 250,
            },
            update: Update {
                source,
                target,
                mode: UpdateMode::Replace,
                preserve: Vec::new(),
            },
            backup: Backup {
                enabled: true,
                location: Some(root.join("backup")),
                cleanup_on_success: true,
            },
            launch: launch(cmd_execution(), vec!["/c".into(), "exit 0".into()], 0),
            recovery: Recovery::default(),
        }
    }

    /// 成功路径：更新 → 启动 → 备份清理
    #[test]
    fn successful_run_cleans_backup() {
        let root = scratch("ok");
        let config = base_config(&root);

        assert_eq!(run(&config, &Progress::new(false)), EXIT_OK);
        assert_eq!(fs::read_to_string(config.update.target.join("app.txt")).unwrap(), "new");
        assert!(!root.join("backup").exists(), "成功后应清理备份");
        let _ = fs::remove_dir_all(root);
    }

    /// wait 失败返回 2，且不进入 update
    #[test]
    fn wait_failure_returns_2() {
        let root = scratch("waitfail");
        let mut config = base_config(&root);
        config.wait.pids = vec![std::process::id()];
        config.wait.timeout = 0;
        config.wait.force_kill = false;

        assert_eq!(run(&config, &Progress::new(false)), EXIT_WAIT_FAILED);
        assert_eq!(fs::read_to_string(config.update.target.join("app.txt")).unwrap(), "old");
        let _ = fs::remove_dir_all(root);
    }

    /// update 失败返回 3
    #[test]
    fn update_failure_returns_3() {
        let root = scratch("updatefail");
        let mut config = base_config(&root);
        config.update.source = root.join("missing");

        assert_eq!(run(&config, &Progress::new(false)), EXIT_UPDATE_FAILED);
        let _ = fs::remove_dir_all(root);
    }

    /// update 失败且启用恢复：还原已完成备份后返回 3，preserve 目录保持现状
    #[test]
    fn update_failure_with_recovery_restores_backup_returns_3() {
        let root = scratch("updatefail-recover");
        let mut config = base_config(&root);
        fs::create_dir_all(config.update.target.join("data")).unwrap();
        fs::write(config.update.target.join("data/keep"), "file").unwrap();
        fs::create_dir_all(config.update.source.join("data/keep")).unwrap();
        fs::write(config.update.source.join("data/keep/child.txt"), "child").unwrap();
        config.update.preserve = vec![PathBuf::from("data")];
        config.recovery = Recovery {
            restore: true,
            launch: None,
            max_attempts: 1,
        };

        assert_eq!(run(&config, &Progress::new(false)), EXIT_UPDATE_FAILED);
        assert_eq!(
            fs::read_to_string(config.update.target.join("app.txt")).unwrap(),
            "old",
            "update 失败后应还原备份"
        );
        assert_eq!(fs::read_to_string(config.update.target.join("data/keep")).unwrap(), "file");
        let _ = fs::remove_dir_all(root);
    }

    /// launch 失败且未启用回滚返回 4，备份保留
    #[test]
    fn launch_failure_without_rollback_returns_4() {
        let root = scratch("launchfail");
        let mut config = base_config(&root);
        config.launch = launch(cmd_execution(), vec!["/c".into(), "exit 1".into()], -1);

        assert_eq!(run(&config, &Progress::new(false)), EXIT_LAUNCH_FAILED);
        assert_eq!(fs::read_to_string(config.update.target.join("app.txt")).unwrap(), "new");
        assert!(root.join("backup").exists(), "launch 失败不应清理备份");
        let _ = fs::remove_dir_all(root);
    }

    /// launch 失败且启用回滚：还原备份后返回 4
    #[test]
    fn launch_failure_with_rollback_returns_4() {
        let root = scratch("rollbackok");
        let mut config = base_config(&root);
        config.launch = launch(cmd_execution(), vec!["/c".into(), "exit 1".into()], -1);
        config.recovery = Recovery {
            restore: true,
            launch: None,
            max_attempts: 1,
        };

        assert_eq!(run(&config, &Progress::new(false)), EXIT_LAUNCH_FAILED);
        assert_eq!(fs::read_to_string(config.update.target.join("app.txt")).unwrap(), "old");
        assert!(root.join("backup").exists());
        let _ = fs::remove_dir_all(root);
    }

    /// 恢复阶段自身失败返回 5
    #[test]
    fn rollback_failure_returns_5() {
        let root = scratch("rollbackfail");
        let mut config = base_config(&root);
        config.launch = launch(cmd_execution(), vec!["/c".into(), "exit 1".into()], -1);
        config.recovery = Recovery {
            restore: true,
            launch: Some(RecoveryLaunch {
                execution: Execution {
                    mode: ExecutionMode::Direct,
                    path: root.join("does-not-exist.exe"),
                    interpreter: Vec::new(),
                },
                context: Default::default(),
            }),
            max_attempts: 1,
        };

        assert_eq!(run(&config, &Progress::new(false)), EXIT_ROLLBACK_FAILED);
        let _ = fs::remove_dir_all(root);
    }
}
