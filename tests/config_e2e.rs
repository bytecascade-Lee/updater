//! 配置驱动的端到端测试：真实 updater 二进制 + `data/tests/` 下独立数据目录

mod common;

use common::TestRoot;
use std::fs;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const SOURCE: &str = "app/data/temp/update/staging/portable-source-0.9.0";
const BACKUP: &str = "app/data/temp/update/backup/portable-backup-0.8.6-to-0.9.0";

/// 示例配置与 JSON Schema 必须是合法 JSON，且示例能通过真实配置加载与校验
#[test]
fn example_config_and_schema_are_valid() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let schema = fs::read_to_string(root.join("resources/config.schema.json")).expect("读取 JSON Schema 失败");
    serde_json::from_str::<serde_json::Value>(&schema).expect("JSON Schema 必须是合法 JSON");

    let config = updater::config::load(&root.join("examples/config.json")).expect("示例配置应通过加载与校验");
    assert_eq!(config.version, 4);
}

fn old_recovery_script() -> &'static str {
    "@echo off\r\necho %1:%E2E_TOKEN% > recovery-marker.txt\r\nexit /b 0\r\n"
}

fn failure_context(root: &TestRoot, output: &std::process::Output) -> String {
    format!(
        "退出状态：{:?}\nstderr：{}\nupdater 日志：\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr),
        root.log_text()
    )
}

/// 便携布局成功更新：替换文件、保留 data、保留旧版备份、按 context 启动新应用
#[test]
fn update_success_replaces_target_and_keeps_preserve_backup() {
    let root = TestRoot::new("success");
    let config = root.config("update-success.json");

    let new_script = "@echo off\r\necho %1 > launch-marker.txt\r\nexit /b 0\r\n";
    root.write("app/app.cmd", "@echo off\r\necho old > old-marker.txt\r\n");
    root.write("app/old-only.txt", "old only");
    root.write("app/data/settings.json", r#"{"keep":true}"#);
    root.write(&format!("{SOURCE}/app.cmd"), new_script);
    root.write(&format!("{SOURCE}/new-only.txt"), "new only");

    let output = root.run(&config);
    assert_eq!(output.status.code(), Some(0), "{}", failure_context(&root, &output));

    assert_eq!(fs::read_to_string(root.path("app/app.cmd")).unwrap(), new_script);
    assert_eq!(fs::read_to_string(root.path("app/new-only.txt")).unwrap(), "new only");
    assert!(!root.path("app/old-only.txt").exists(), "replace 模式应清理旧文件");
    assert_eq!(
        fs::read_to_string(root.path("app/data/settings.json")).unwrap(),
        r#"{"keep":true}"#
    );

    let marker = fs::read_to_string(root.path("app/launch-marker.txt")).unwrap();
    assert_eq!(marker.trim(), "from-new-version");

    assert!(
        fs::read_to_string(root.path(&format!("{BACKUP}/app.cmd")))
            .unwrap()
            .contains("echo old"),
        "备份应包含旧版 app.cmd"
    );
    assert_eq!(
        fs::read_to_string(root.path(&format!("{BACKUP}/old-only.txt"))).unwrap(),
        "old only"
    );
    assert!(!root.path(&format!("{BACKUP}/data")).exists(), "备份应排除 preserve 目录");
    assert!(!root.path(&format!("{BACKUP}/new-only.txt")).exists());

    let log = root.log_text();
    assert!(log.contains("update stage started"), "日志缺少 update 阶段：{log}");
    assert!(log.contains("launch stage started"), "日志缺少 launch 阶段：{log}");
}

/// 新版本启动失败：还原备份并按 recovery context 的 args/env 拉起旧版本
#[test]
fn launch_failure_restores_backup_and_relaunches_with_recovery_context() {
    let root = TestRoot::new("launch-recovery");
    let config = root.config("launch-failure-recovery.json");

    let old_script = old_recovery_script();
    root.write("app/app.cmd", old_script);
    root.write("app/keep.txt", "old");
    root.write("app/data/settings.json", "keep");
    root.write(&format!("{SOURCE}/app.cmd"), "@echo off\r\nexit /b 1\r\n");
    root.write(&format!("{SOURCE}/new-only.txt"), "new only");

    let output = root.run(&config);
    assert_eq!(output.status.code(), Some(4), "{}", failure_context(&root, &output));

    assert_eq!(
        fs::read_to_string(root.path("app/app.cmd")).unwrap(),
        old_script,
        "恢复应还原旧版 app.cmd"
    );
    assert!(
        !root.path("app/new-only.txt").exists(),
        "还原前清理应移除失败更新复制的新文件"
    );
    let marker = root.wait_for_non_empty(&root.path("app/recovery-marker.txt"), WAIT);
    assert_eq!(marker.trim(), "recovered:recovery");
    assert_eq!(fs::read_to_string(root.path("app/data/settings.json")).unwrap(), "keep");

    let log = root.log_text();
    assert!(log.contains("launch stage failed"), "日志缺少 launch 失败：{log}");
    assert!(log.contains("recovery stage started"), "日志缺少 recovery 阶段：{log}");
}

/// update 中段失败（同步冲突）且备份已完成：还原旧文件、启动旧版本并返回 3
#[test]
fn update_failure_after_backup_restores_and_relaunches() {
    let root = TestRoot::new("update-recovery");
    let config = root.config("update-failure-recovery.json");

    let old_script = old_recovery_script();
    root.write("app/app.cmd", old_script);
    root.write("app/old-only.txt", "old only");
    // preserve 中的旧数据是文件，新包却在同名位置带了目录，复制阶段必然失败
    root.write("app/data/keep", "still-file");
    root.write(&format!("{SOURCE}/app.cmd"), "@echo off\r\nexit /b 0\r\n");
    root.write(&format!("{SOURCE}/data/keep/child.txt"), "conflict");

    let output = root.run(&config);
    assert_eq!(output.status.code(), Some(3), "{}", failure_context(&root, &output));

    assert_eq!(
        fs::read_to_string(root.path("app/app.cmd")).unwrap(),
        old_script,
        "更新失败后应还原旧版 app.cmd"
    );
    assert_eq!(fs::read_to_string(root.path("app/old-only.txt")).unwrap(), "old only");
    assert!(root.path("app/data/keep").is_file(), "preserve 中的旧文件必须保持不动");
    assert_eq!(fs::read_to_string(root.path("app/data/keep")).unwrap(), "still-file");

    let marker = root.wait_for_non_empty(&root.path("app/recovery-marker.txt"), WAIT);
    assert_eq!(marker.trim(), "recovered:recovery");

    let log = root.log_text();
    assert!(log.contains("update stage failed"), "日志缺少 update 失败：{log}");
    assert!(log.contains("recovery stage started"), "日志缺少 recovery 阶段：{log}");
}
