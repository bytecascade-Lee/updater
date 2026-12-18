//! 命令行前端：把解析结果落成输出与退出码

mod args;

pub use args::{Command, Format, Invocation, UsageError};

use crate::app_info;
use crate::common::PUBKEY;
use crate::common::time::ISO8601;
use serde::Serialize;
use serde_json::json;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::exit;

/// 用法错误的指路行，只给一行，不重复整份帮助
const USAGE_HINT: &str = "用法：updater <config.json>；全部选项见 updater --help";

/// 帮助左侧列的宽度，命令名与选项共用同一列
const LABEL_WIDTH: usize = 16;

const EXIT_OK: i32 = 0;
const EXIT_FAILURE: i32 = 1;
/// 更新流程占用 2..=5（wait/update/launch/recovery），用法错误用 1 以免与阶段失败混淆
const EXIT_USAGE: i32 = 1;

/// 解析 argv；命中命令则打印后退出，否则返回配置文件路径
pub fn parse_or_exit() -> PathBuf {
    match args::parse(std::env::args_os().skip(1)) {
        Ok(Invocation::Run { config }) => config,
        Ok(Invocation::Command { command, format }) => exit(print(command, format)),
        Err(error) => {
            eprintln!("updater: {error}");
            eprintln!("{USAGE_HINT}");
            exit(EXIT_USAGE);
        }
    }
}

fn print(command: Command, format: Format) -> i32 {
    match run(command, format) {
        Ok(()) => EXIT_OK,
        Err(error) => {
            eprintln!("updater: {error}");
            EXIT_FAILURE
        }
    }
}

fn run(command: Command, format: Format) -> Result<(), String> {
    match command {
        Command::Help => {
            println!("{}", help_text().trim_end());
            Ok(())
        }
        Command::Version => print_version(format),
        Command::Pubkey => print_pubkey(format),
        Command::BuildInfo => print_build_info(format),
    }
}

fn print_version(format: Format) -> Result<(), String> {
    let version = app_info::app_info().version.to_string();
    if format == Format::Json {
        print_json(&json!({ "version": version }))?;
    } else {
        println!("{version}");
    }
    Ok(())
}

fn print_pubkey(format: Format) -> Result<(), String> {
    if format == Format::Json {
        print_json(&json!({ "pubkey": PUBKEY }))?;
    } else {
        println!("{PUBKEY}");
    }
    Ok(())
}

fn print_build_info(format: Format) -> Result<(), String> {
    if format == Format::Json {
        print_json(app_info::app_info())?;
    } else {
        print_rows(&build_info_rows());
    }
    Ok(())
}

/// 打印对齐的 `key: value`
fn print_rows(rows: &[(&str, String)]) {
    let width = rows.iter().map(|(key, _)| key.chars().count()).max().unwrap_or(0);
    for (key, value) in rows {
        println!("{key:<width$}: {value}", width = width + 1);
    }
}

/// 打印单个 JSON 对象（`--json` 的唯一输出）
fn print_json<T: Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| format!("序列化失败：{e}"))?;
    println!("{text}");
    Ok(())
}

/// 构建信息可读视图（键与 `AppInfo` 的 JSON 输出一致）
fn build_info_rows() -> Vec<(&'static str, String)> {
    let info = app_info::app_info();
    let build = &info.build_info;
    vec![
        ("version", info.version.to_string()),
        ("ref_name", build.ref_name.clone()),
        ("commit_count", build.commit_count.to_string()),
        ("commit_hash", build.commit_hash.clone()),
        ("abbreviated_hash", build.abbreviated_hash.clone()),
        ("commit_time", ISO8601(&build.commit_time).to_string()),
        ("build_time", ISO8601(&build.build_time).to_string()),
        ("target", info.target.clone()),
        ("os", info.os.to_string()),
        ("arch", info.arch.to_string()),
    ]
}

/// 帮助文本
///
/// 命令段由 [`args::SPECS`] 生成，命令顺序即用户的理解顺序。
fn help_text() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "updater — 便携应用自动更新器");
    let _ = writeln!(out);
    let _ = writeln!(out, "用法：");
    let _ = writeln!(out, "  updater <config.json>");
    let _ = writeln!(out, "  updater <命令> [--json]");
    let _ = writeln!(out);
    let _ = writeln!(out, "带配置文件路径时执行更新流程；带命令时输出结果，并按退出码表示成败。");
    let _ = writeln!(out);
    let _ = writeln!(out, "命令：");
    for spec in args::SPECS {
        let flags = match spec.short {
            Some(short) => format!("{short}, {}", spec.long),
            None => spec.long.to_string(),
        };
        let _ = writeln!(out, "  {flags:<LABEL_WIDTH$}{}", spec.summary);
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "选项：");
    let _ = writeln!(out, "  {:<LABEL_WIDTH$}输出单个 JSON 对象；对 --help 无效果", "--json");
    let _ = writeln!(out);
    let _ = writeln!(out, "退出码：");
    let _ = writeln!(out, "  0  更新成功，或命令执行成功");
    let _ = writeln!(out, "  1  用法错误、配置错误或运行失败");
    let _ = writeln!(out, "  2  wait 阶段失败");
    let _ = writeln!(out, "  3  update 阶段失败");
    let _ = writeln!(out, "  4  launch 阶段失败（含恢复成功）");
    let _ = writeln!(out, "  5  recovery 阶段失败");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted_keys(value: &serde_json::Value) -> Vec<String> {
        let mut keys: Vec<String> = value.as_object().expect("应为 JSON 对象").keys().cloned().collect();
        keys.sort_unstable();
        keys
    }

    fn sorted_row_keys(rows: &[(&'static str, String)]) -> Vec<String> {
        let mut keys: Vec<String> = rows.iter().map(|(key, _)| key.to_string()).collect();
        keys.sort_unstable();
        keys
    }

    /// 人类视图的键集合与 JSON 完全一致
    #[test]
    fn human_view_matches_app_info_keys() {
        let info = serde_json::to_value(app_info::app_info()).unwrap();
        assert_eq!(sorted_row_keys(&build_info_rows()), sorted_keys(&info));
    }

    /// 帮助里必须列出每条命令，且不出现已删除的命令
    #[test]
    fn help_lists_every_command() {
        let help = help_text();
        for spec in args::SPECS {
            assert!(help.contains(spec.long), "帮助缺少 {}", spec.long);
        }
        assert!(help.contains("--json"), "帮助缺少 --json");
        assert!(!help.contains("--app-paths"), "不应出现已删除的 --app-paths");
        assert!(!help.contains("--doctor"), "不应出现已删除的 --doctor");
    }

    /// 构建信息行里的时间戳保持定长 ISO 8601
    #[test]
    fn build_info_rows_use_canonical_timestamps() {
        let rows = build_info_rows();
        let value = |key: &str| {
            rows.iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.clone())
                .unwrap()
        };
        for key in ["commit_time", "build_time"] {
            let text = value(key);
            assert_eq!(text.len(), 24, "{key} 应为定长 ISO 8601：{text}");
            assert!(text.ends_with('Z'), "{key} 应为 UTC：{text}");
        }
    }
}
