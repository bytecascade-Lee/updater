//! launch 阶段：构建并启动新进程，按 `lifecycle.stay_alive` 决定分离、守护或驻留

use crate::config::{CaptureFormat, Context as ConfigContext, Execution, ExecutionMode, Launch};
use crate::logger::{self, CaptureOptions, CaptureWriter};
use crate::process;
use crate::progress::Progress;
use anyhow::{Context, Result, bail};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// 启动新进程并按生命周期配置等待
pub(crate) fn execute(config: &Launch, progress: &Progress) -> Result<()> {
    tracing::info!(
        "launch stage started: mode={:?} path={} stay_alive={} capture_enabled={}",
        config.execution.mode,
        config.execution.path.display(),
        config.lifecycle.stay_alive,
        config.lifecycle.capture.enabled
    );
    let execution = &config.execution;

    // 启动前检查 path 存在
    fs::metadata(&execution.path).with_context(|| format!("launch path {}", execution.path.display()))?;

    let mut command = build_command(execution, &config.context)?;
    // 子进程不得因父进程无控制台而被系统分配新的控制台窗口
    process::suppress_console_window(&mut command);

    let stay_alive = config.lifecycle.stay_alive;
    let capture_enabled = stay_alive != 0 && config.lifecycle.capture.enabled;
    let capture = if capture_enabled {
        // 捕获模式下子进程输出会持续写控制台，进度状态行不再显示，避免与其交错
        progress.finish();
        tracing::info!(
            "capturing child output: format={:?} to_file={}",
            config.lifecycle.capture.format,
            config.lifecycle.capture.to_file
        );
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        Some(logger::capture_writer(CaptureOptions {
            log_format: config.lifecycle.capture.format == CaptureFormat::Log,
            to_file: config.lifecycle.capture.to_file,
        }))
    } else {
        command.stdout(Stdio::null()).stderr(Stdio::null());
        None
    };

    if stay_alive == 0 {
        // 分离模式：启动后立即返回，不等待
        let child = command.spawn().context("start detached process")?;
        tracing::info!("launched detached process (pid {}); updater exits", child.id());
        progress.update(format!("[launch] process {} launched (detached)", child.id()));
        return Ok(());
    }

    let mut child = command.spawn().context("start process")?;
    tracing::info!("launched process (pid {}) in stay-alive mode ({}ms)", child.id(), stay_alive);
    progress.update(format!(
        "[launch] process {} running (stay_alive={}ms)",
        child.id(),
        stay_alive
    ));
    let handles = spawn_capture_threads(&mut child, capture.as_ref());

    let result = if stay_alive < 0 {
        // 无限等待：等子进程退出，即应用关闭
        let status = child.wait().context("wait for process")?;
        join_capture(handles);
        if status.success() {
            Ok(())
        } else {
            Err(anyhow::anyhow!("process exited with error: {status}"))
        }
    } else {
        // stay_alive > 0：守护至多指定毫秒数；超时后更新器自行退出，不杀子进程
        let deadline = Instant::now() + Duration::from_millis(stay_alive as u64);
        let mut exited = false;
        let result = loop {
            match child.try_wait().context("wait for process")? {
                Some(status) => {
                    exited = true;
                    break if status.success() {
                        Ok(())
                    } else {
                        Err(anyhow::anyhow!("process exited with error before {stay_alive}ms: {status}"))
                    };
                }
                None => {
                    let now = Instant::now();
                    if now >= deadline {
                        break Ok(());
                    }
                    std::thread::sleep(deadline.saturating_duration_since(now).min(POLL_INTERVAL));
                }
            }
        };
        if exited {
            join_capture(handles);
        } else {
            tracing::info!(
                "stay_alive {stay_alive}ms elapsed; updater exits, process (pid {}) keeps running",
                child.id()
            );
            progress.update(format!("[launch] stay_alive {stay_alive}ms elapsed, updater exits"));
        }
        result
    };

    if let Some(writer) = &capture {
        writer.flush_pending();
    }
    result
}

/// 按 execution + context 构造子进程命令（launch 与 recovery 共用）
///
/// `context.env` 叠加在继承环境之上，同名键覆盖；`workspace` 省略时取 `path` 父目录。
pub(crate) fn build_command(execution: &Execution, context: &ConfigContext) -> Result<Command> {
    let context_args = context.args.as_deref().unwrap_or_default();
    let (program, args): (PathBuf, Vec<OsString>) = match execution.mode {
        ExecutionMode::Direct => (execution.path.clone(), context_args.iter().map(OsString::from).collect()),
        ExecutionMode::Interpreted => {
            if execution.interpreter.is_empty() {
                bail!("interpreter is empty in interpreted mode");
            }
            // 拼接顺序：[interpreter...] [path] [context.args...]
            let mut args: Vec<OsString> = execution.interpreter.iter().skip(1).map(OsString::from).collect();
            args.push(execution.path.as_os_str().to_os_string());
            args.extend(context_args.iter().map(OsString::from));
            (PathBuf::from(&execution.interpreter[0]), args)
        }
    };

    // workspace 默认为 path 的父目录
    let workspace = context
        .workspace
        .clone()
        .or_else(|| execution.path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let mut command = Command::new(native_program(program));
    command.args(&args);
    command.current_dir(&workspace);
    if let Some(env) = &context.env {
        for (key, value) in env {
            command.env(key, value);
        }
    }
    command.stdin(Stdio::null());
    Ok(command)
}

/// Windows 下子进程程序路径统一使用反斜杠：cmd.exe 作为解释器时，
/// 正斜杠形式的 argv[0] 会触发内部路径解析错误（即使工作目录有效）。
fn native_program(program: PathBuf) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let text = program.as_os_str().to_string_lossy();
        if text.contains('/') {
            return PathBuf::from(text.replace('/', "\\"));
        }
    }
    program
}

/// 捕获模式下为子进程 stdout/stderr 各起一个转发线程
fn spawn_capture_threads(child: &mut Child, capture: Option<&CaptureWriter>) -> Vec<JoinHandle<()>> {
    let Some(capture) = capture else {
        return Vec::new();
    };
    let mut handles = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        let mut writer = capture.clone();
        handles.push(std::thread::spawn(move || {
            let _ = std::io::copy(&mut stdout, &mut writer);
        }));
    }
    if let Some(mut stderr) = child.stderr.take() {
        let mut writer = capture.clone();
        handles.push(std::thread::spawn(move || {
            let _ = std::io::copy(&mut stderr, &mut writer);
        }));
    }
    handles
}

fn join_capture(handles: Vec<JoinHandle<()>>) {
    for handle in handles {
        let _ = handle.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::paths::TEST_DATA_PATH;
    use crate::config::{Context, Execution, Lifecycle};
    use crate::progress::Progress;

    fn scratch(tag: &str) -> PathBuf {
        let dir = PathBuf::from(TEST_DATA_PATH).join(format!("updater-launch-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn cmd_exe() -> PathBuf {
        std::env::var_os("ComSpec")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"))
    }

    fn launch(args: Vec<String>, stay_alive: i64) -> Launch {
        Launch {
            execution: Execution {
                mode: ExecutionMode::Direct,
                path: cmd_exe(),
                interpreter: Vec::new(),
            },
            context: Context {
                workspace: None,
                args: Some(args),
                env: None,
            },
            lifecycle: Lifecycle {
                stay_alive,
                ..Lifecycle::default()
            },
        }
    }

    fn shell(arg: &str) -> Vec<String> {
        vec!["/c".to_owned(), arg.to_owned()]
    }

    #[test]
    fn missing_launch_path_is_rejected() {
        let root = scratch("missing");
        let mut config = launch(Vec::new(), 0);
        config.execution.path = root.join("nope.exe");
        let error = execute(&config, &Progress::new(false)).unwrap_err().to_string();
        assert!(error.contains("launch path"), "{error}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn detached_launch_returns_immediately() {
        let config = launch(shell("exit 0"), 0);
        execute(&config, &Progress::new(false)).unwrap();
    }

    #[test]
    fn wait_mode_success_and_failure_follow_exit_status() {
        execute(&launch(shell("exit 0"), -1), &Progress::new(false)).unwrap();

        let error = execute(&launch(shell("exit 1"), -1), &Progress::new(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("process exited with error"), "{error}");
    }

    #[test]
    fn guarded_mode_exits_early_with_child_status() {
        execute(&launch(shell("exit 0"), 5000), &Progress::new(false)).unwrap();

        let error = execute(&launch(shell("exit 2"), 5000), &Progress::new(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("exited with error before"), "{error}");
    }

    #[test]
    fn interpreted_mode_runs_interpreter_with_path_and_args() {
        let root = scratch("interpreted");
        let script = root.join("script.txt");
        fs::write(&script, "hello").unwrap();

        let config = Launch {
            execution: Execution {
                mode: ExecutionMode::Interpreted,
                path: script,
                interpreter: vec![cmd_exe().to_string_lossy().into_owned(), "/c".to_owned(), "echo".to_owned()],
            },
            context: Context::default(),
            lifecycle: Lifecycle {
                stay_alive: -1,
                ..Lifecycle::default()
            },
        };
        execute(&config, &Progress::new(false)).unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn program_path_uses_native_separators() {
        let forward = cmd_exe().to_string_lossy().replace('\\', "/");
        let execution = Execution {
            mode: ExecutionMode::Direct,
            path: PathBuf::from(forward),
            interpreter: Vec::new(),
        };
        let command = build_command(&execution, &Context::default()).unwrap();
        assert_eq!(command.get_program().to_string_lossy(), cmd_exe().to_string_lossy());
    }

    #[test]
    fn capture_mode_runs_without_output_target() {
        let mut config = launch(shell("echo hello"), -1);
        config.lifecycle.capture.enabled = true;
        config.lifecycle.capture.format = CaptureFormat::Log;
        config.lifecycle.capture.to_file = false;
        execute(&config, &Progress::new(false)).unwrap();
    }
}
