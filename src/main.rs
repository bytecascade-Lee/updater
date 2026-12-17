//! 更新器二进制入口
//!
//! 启动顺序：控制台判定 → CLI 解析 → 配置加载 → 按 headless 决定是否新建控制台 → 进度行与日志初始化 → 执行更新流程。
//! 退出码：0 成功 / 命令成功；1 用法、配置或日志初始化错误；2..=5 更新各阶段失败。

#![windows_subsystem = "windows"]

use std::process::ExitCode;
use std::sync::Arc;
use updater::cli;
use updater::config;
use updater::console;
use updater::logger::{self, LogLevel};
use updater::progress::Progress;
use updater::runner;

fn main() -> ExitCode {
    // 必须在任何输出之前判定控制台（GUI 子系统下可能没有可用输出通道）
    let mut caps = console::init();
    let config_path = cli::parse_or_exit();

    let config = match config::load(&config_path) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("updater: {error}");
            return ExitCode::from(1);
        }
    };

    // 非 headless 且连父控制台也没有时新建控制台；headless 时保持静默
    if console::needs_allocation(config.runtime.headless, caps) {
        caps = console::allocate();
    }

    let progress = Arc::new(Progress::new(caps.output && !config.runtime.headless));
    let clear_line: logger::ClearLine = {
        let progress = Arc::clone(&progress);
        Arc::new(move || progress.clear())
    };

    // headless 时连同控制台日志一并关闭（进度行也已禁用）；文件一路保持按配置工作
    let console_level = if config.runtime.headless {
        LogLevel::Off
    } else {
        config.runtime.log.level.console
    };
    let logger_config = logger::Config {
        console_level,
        file_level: config.runtime.log.level.file,
        file_location: config.runtime.log.file.clone(),
    };
    if let Err(error) = logger::init_with_clear(&logger_config, Some(clear_line)) {
        eprintln!("updater: {error}");
        return ExitCode::from(1);
    }

    tracing::info!(
        "config loaded: version={} target={} console_level={} file_level={}",
        config.version,
        config.update.target.display(),
        config.runtime.log.level.console,
        config.runtime.log.level.file
    );

    ExitCode::from(runner::run(&config, &progress))
}
