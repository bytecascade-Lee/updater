//! 二进制级 CLI 冒烟测试：命令入口的退出码与输出契约

use std::process::{Command, Output};
use updater::common::PUBKEY;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_updater"))
        .args(args)
        .output()
        .expect("启动 updater 失败")
}

fn stdout_text(output: &Output) -> String {
    String::from_utf8(output.stdout.clone())
        .expect("stdout 不是有效 UTF-8")
        .trim()
        .to_string()
}

#[test]
fn help_exits_zero_and_prints_usage() {
    let output = run(&["--help"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr：{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());

    let stdout = stdout_text(&output);
    assert!(stdout.contains("updater — 便携应用自动更新器"));
    assert!(stdout.contains("用法："));
    for flag in ["--help", "--version", "--build-info", "--json"] {
        assert!(stdout.contains(flag), "帮助缺少 {flag}");
    }
}

#[test]
fn version_exits_zero_and_is_equal() {
    let output = run(&["--version"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    assert_eq!(stdout_text(&output), env!("CARGO_PKG_VERSION"));
}

#[test]
fn version_json_exits_zero_and_is_parseable() {
    let output = run(&["--version", "--json"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());

    let value: serde_json::Value = serde_json::from_str(&stdout_text(&output)).expect("应输出合法 JSON");
    let object = value.as_object().expect("应输出 JSON 对象");
    assert_eq!(object.len(), 1, "只应包含一个 version 字段：{value}");
    assert_eq!(value["version"].as_str(), Some(env!("CARGO_PKG_VERSION")));
}

#[test]
fn pubkey_exits_zero_and_is_equal() {
    let output = run(&["--pubkey"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    assert_eq!(stdout_text(&output), PUBKEY);
}

#[test]
fn pubkey_json_exits_zero_and_is_parseable() {
    let output = run(&["--pubkey", "--json"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());

    let value: serde_json::Value = serde_json::from_str(&stdout_text(&output)).expect("应输出合法 JSON");
    let object = value.as_object().expect("应输出 JSON 对象");
    assert_eq!(object.len(), 1, "只应包含一个 pubkey 字段：{value}");
    assert_eq!(value["pubkey"].as_str(), Some(PUBKEY));
}
