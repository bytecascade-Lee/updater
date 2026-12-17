//! 配置读取、版本门与严格解析

use super::{Config, Error, check_version};
use serde::Deserialize;
use std::fs;
use std::path::Path;

/// 读取配置文件，执行版本门、严格解析与校验
pub fn load(path: &Path) -> Result<Config, Error> {
    let text = fs::read_to_string(path).map_err(|source| Error::Read {
        path: path.to_path_buf(),
        source,
    })?;
    parse(&text, path)
}

/// 只在版本门用到的头结构；不拒绝未知字段，避免掩盖"配置过旧"
#[derive(Deserialize)]
struct VersionHead {
    #[serde(default)]
    version: i64,
}

fn parse(text: &str, path: &Path) -> Result<Config, Error> {
    let head: VersionHead = serde_json::from_str(text).map_err(|source| Error::Parse {
        path: path.to_path_buf(),
        source,
    })?;
    check_version(head.version)?;

    let config: Config = serde_json::from_str(text).map_err(|source| Error::Parse {
        path: path.to_path_buf(),
        source,
    })?;
    config.validate()?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::model::{CaptureFormat, ExecutionMode};
    use crate::logger::LogLevel;
    use std::path::PathBuf;

    const BASE: &str = r#"
  "update": { "source": "C:/src", "target": "C:/app" },
  "launch": { "execution": { "path": "C:/app/app.exe" } }
"#;

    fn parse_body(body: &str) -> Result<Config, Error> {
        parse(body, Path::new("config.json"))
    }

    fn expect_err(result: Result<Config, Error>, needle: &str) {
        let error = result.expect_err("应加载失败");
        let text = error.to_string();
        assert!(text.contains(needle), "错误信息应包含 {needle:?}，实际：{text}");
    }

    fn load_update(update: &str) -> Result<Config, Error> {
        parse_body(&format!(
            "{{\n\"version\": 4,\n\"update\": {update},\n\"launch\": {{ \"execution\": {{ \"path\": \"C:/app/app.exe\" }} }}\n}}"
        ))
    }

    fn load_runtime(runtime: &str) -> Result<Config, Error> {
        parse_body(&format!(
            "{{\n\"version\": 4,\n\"runtime\": {runtime},\n\"update\": {{ \"source\": \"C:/src\", \"target\": \"C:/app\" }},\n\"launch\": {{ \"execution\": {{ \"path\": \"C:/app/app.exe\" }} }}\n}}"
        ))
    }

    fn load_lifecycle(lifecycle: &str) -> Result<Config, Error> {
        parse_body(&format!(
            "{{\n\"version\": 4,\n\"update\": {{ \"source\": \"C:/src\", \"target\": \"C:/app\" }},\n\"launch\": {{ \"execution\": {{ \"path\": \"C:/app/app.exe\" }}, \"lifecycle\": {lifecycle} }}\n}}"
        ))
    }

    /// 版本门：只接受 4，过旧 / 过新给出方向相反的提示
    #[test]
    fn version_gate() {
        let ok = parse_body(&format!("{{\n\"version\": 4,\n{BASE}\n}}")).unwrap();
        assert_eq!(ok.version, 4);

        expect_err(parse_body(&format!("{{\n\"version\": 3,\n{BASE}\n}}")), "配置已过旧");
        expect_err(parse_body(&format!("{{\n\"version\": 5,\n{BASE}\n}}")), "请升级更新器");
        expect_err(parse_body(&format!("{{\n\"version\": 0,\n{BASE}\n}}")), "配置已过旧");
        expect_err(parse_body(&format!("{{\n\"version\": \"4\",\n{BASE}\n}}")), "解析配置失败");
    }

    /// 版本门先于严格解析：旧版配置应报"过旧"，而不是被未知字段误导
    #[test]
    fn version_gate_precedes_strict_parsing() {
        let old = format!("{{\n\"version\": 3,\n{BASE},\n\"runtime\": {{ \"logFile\": \"C:/logs/a.log\" }}\n}}");
        expect_err(parse_body(&old), "配置已过旧");
    }

    /// wait.pids：省略/空数组跳过等待，正整数放行，0 与非正整数报错
    #[test]
    fn wait_pids() {
        let omitted = parse_body(&format!("{{\n\"version\": 4,\n{BASE}\n}}")).unwrap();
        assert!(omitted.wait.pids.is_empty());

        let empty = parse_body(&format!("{{\n\"version\": 4,\n\"wait\": {{}},\n{BASE}\n}}")).unwrap();
        assert!(empty.wait.pids.is_empty());

        let pids = parse_body(&format!(
            "{{\n\"version\": 4,\n\"wait\": {{ \"pids\": [100, 200] }},\n{BASE}\n}}"
        ))
        .unwrap();
        assert_eq!(pids.wait.pids, vec![100, 200]);

        expect_err(
            parse_body(&format!(
                "{{\n\"version\": 4,\n\"wait\": {{ \"pids\": [100, 0] }},\n{BASE}\n}}"
            )),
            "wait.pids[1] = 0",
        );
        expect_err(
            parse_body(&format!("{{\n\"version\": 4,\n\"wait\": {{ \"pids\": [-5] }},\n{BASE}\n}}")),
            "解析配置失败",
        );
    }

    /// backup.location 落点规则：target 之外放行；target 之内必须同时命中 exclude 与 preserve
    #[test]
    fn backup_location_placement() {
        let cases: &[(&str, &str)] = &[
            (
                r#"{ "source": "C:/src", "target": "C:/app", "preserve": [], "backup": { "enabled": true, "location": "C:/bak/app_bak", "exclude": [] } }"#,
                "",
            ),
            (
                r#"{ "source": "C:/src", "target": "C:/app", "preserve": ["C:/app/temp"], "backup": { "enabled": true, "location": "C:/app/temp/upd/backup/portable-backup-1", "exclude": ["C:/app/temp"] } }"#,
                "",
            ),
            (
                r#"{ "source": "C:/src", "target": "C:/app", "preserve": ["C:/app/temp"], "backup": { "enabled": true, "location": "C:/app/temp/upd/backup", "exclude": [] } }"#,
                "未落在任何 update.backup.exclude 条目之下",
            ),
            (
                r#"{ "source": "C:/src", "target": "C:/app", "preserve": [], "backup": { "enabled": true, "location": "C:/app/temp/upd/backup", "exclude": ["C:/app/temp"] } }"#,
                "未落在任何 update.preserve 条目之下",
            ),
            (
                r#"{ "source": "C:/src", "target": "C:/app", "preserve": [], "backup": { "enabled": true, "location": "C:/app/backup", "exclude": [] } }"#,
                "未落在任何 update.backup.exclude 条目之下",
            ),
            (
                r#"{ "source": "C:/src", "target": "C:/app", "preserve": ["C:/app/temp"], "backup": { "enabled": true, "location": "C:/app/other/backup", "exclude": ["C:/app/temp"] } }"#,
                "未落在任何 update.backup.exclude 条目之下",
            ),
            (
                r#"{ "source": "C:/src", "target": "C:/app", "backup": { "enabled": true, "location": "app_bak" } }"#,
                "update.backup.location 必须是绝对路径",
            ),
        ];

        for (update, expected) in cases {
            let result = load_update(update);
            if expected.is_empty() {
                let config = result.unwrap();
                assert!(!config.update.backup.cleanup_on_success);
            } else {
                expect_err(result, expected);
            }
        }
    }

    /// 日志级别：默认 info、大小写不敏感、空串走默认、非法值报错
    #[test]
    fn log_levels() {
        let cfg = load_runtime(r#"{ "headless": false }"#).unwrap();
        assert_eq!(cfg.runtime.log.level.console, LogLevel::Info);
        assert_eq!(cfg.runtime.log.level.file, LogLevel::Info);

        let cfg = load_runtime(r#"{ "log": {} }"#).unwrap();
        assert_eq!(cfg.runtime.log.level.console, LogLevel::Info);

        let cfg = load_runtime(r#"{ "log": { "level": { "console": "DEBUG", "file": "Warn" } } }"#).unwrap();
        assert_eq!(cfg.runtime.log.level.console, LogLevel::Debug);
        assert_eq!(cfg.runtime.log.level.file, LogLevel::Warn);

        let cfg = load_runtime(r#"{ "log": { "level": { "console": "warning" } } }"#).unwrap();
        assert_eq!(cfg.runtime.log.level.console, LogLevel::Warn);
        assert_eq!(cfg.runtime.log.level.file, LogLevel::Info);

        let cfg = load_runtime(r#"{ "log": { "level": { "console": "", "file": "" } } }"#).unwrap();
        assert_eq!(cfg.runtime.log.level.console, LogLevel::Info);
        assert_eq!(cfg.runtime.log.level.file, LogLevel::Info);

        expect_err(
            load_runtime(r#"{ "log": { "level": { "console": "verbose" } } }"#),
            "无法识别的日志级别",
        );
        expect_err(
            load_runtime(r#"{ "log": { "level": { "file": "loud" } } }"#),
            "无法识别的日志级别",
        );
    }

    /// runtime.log.file：空串 / null → None；非空必须是绝对路径
    #[test]
    fn runtime_log_file_path() {
        expect_err(
            load_runtime(r#"{ "log": { "file": "logs/n.log" } }"#),
            "runtime.log.file 必须是绝对路径",
        );

        let cfg = load_runtime(r#"{ "log": { "file": "C:/logs/n.log" } }"#).unwrap();
        assert_eq!(cfg.runtime.log.file, Some(PathBuf::from("C:/logs/n.log")));

        let cfg = load_runtime(r#"{ "log": { "file": "" } }"#).unwrap();
        assert_eq!(cfg.runtime.log.file, None);

        let cfg = load_runtime(r#"{ "log": { "file": null } }"#).unwrap();
        assert_eq!(cfg.runtime.log.file, None);
    }

    /// launch.lifecycle 捕获输出的默认值、显式值与非法枚举
    #[test]
    fn capture_fields() {
        let cfg = load_lifecycle(r#"{ "stay_alive": -1, "capture_output": true }"#).unwrap();
        assert_eq!(cfg.launch.lifecycle.capture_format, CaptureFormat::Log);
        assert!(cfg.launch.lifecycle.capture_to_file);

        let cfg = load_lifecycle(
            r#"{ "stay_alive": -1, "capture_output": true, "capture_format": "raw", "capture_to_file": false }"#,
        )
        .unwrap();
        assert_eq!(cfg.launch.lifecycle.capture_format, CaptureFormat::Raw);
        assert!(!cfg.launch.lifecycle.capture_to_file);

        expect_err(load_lifecycle(r#"{ "capture_format": "nested" }"#), "解析配置失败");
    }

    /// 省略即默认值；显式零值必须保留
    #[test]
    fn defaults_resolution() {
        let cfg = parse_body(&format!("{{\n\"version\": 4,\n{BASE}\n}}")).unwrap();
        assert_eq!(cfg.wait.timeout, 5000);
        assert_eq!(cfg.wait.interval, 250);
        assert!(!cfg.wait.force_kill);
        assert!(cfg.update.clean_before_copy);
        assert!(cfg.launch.lifecycle.capture_to_file);
        assert_eq!(cfg.launch.lifecycle.capture_format, CaptureFormat::Log);
        assert_eq!(cfg.launch.execution.mode, ExecutionMode::Direct);
        assert_eq!(cfg.rollback.max_attempts, 1);
        assert_eq!(cfg.launch.lifecycle.stay_alive, 0);
        assert!(!cfg.runtime.headless);

        let body = r#"{
"version": 4,
"wait": { "timeout": 0, "interval": 0 },
"update": { "source": "C:/src", "target": "C:/app", "clean_before_copy": false },
"launch": { "execution": { "path": "C:/app/app.exe" }, "lifecycle": { "capture_to_file": false } },
"rollback": { "max_attempts": 3 }
}"#;
        let cfg = parse_body(body).unwrap();
        assert_eq!(cfg.wait.timeout, 0);
        assert_eq!(cfg.wait.interval, 0);
        assert!(!cfg.update.clean_before_copy);
        assert!(!cfg.launch.lifecycle.capture_to_file);
        assert_eq!(cfg.rollback.max_attempts, 3);

        let body = r#"{
"version": 4,
"update": { "source": "C:/src", "target": "C:/app" },
"launch": { "execution": { "path": "C:/app/app.exe" } },
"rollback": { "max_attempts": 0 }
}"#;
        expect_err(parse_body(body), "rollback.max_attempts");
    }

    /// 严格解析：未知字段直接报错；`$schema` 必须放行
    #[test]
    fn reject_unknown_fields() {
        expect_err(
            parse_body(&format!("{{\n\"version\": 4,\n{BASE},\n\"unknown\": 1\n}}")),
            "unknown field `unknown`",
        );
        expect_err(
            parse_body(&format!("{{\n\"version\": 4,\n\"wait\": {{ \"timeoutt\": 1 }},\n{BASE}\n}}")),
            "unknown field `timeoutt`",
        );
        expect_err(
            parse_body(&format!(
                "{{\n\"version\": 4,\n\"runtime\": {{ \"logFile\": \"C:/logs/a.log\" }},\n{BASE}\n}}"
            )),
            "unknown field `logFile`",
        );

        let ok = parse_body(&format!(
            "{{\n\"$schema\": \"./config.schema.json\",\n\"version\": 4,\n{BASE}\n}}"
        ))
        .unwrap();
        assert_eq!(ok.schema, "./config.schema.json");
    }

    /// interpreted 模式必须提供非空 interpreter
    #[test]
    fn interpreter_requires_non_empty_for_interpreted() {
        let body = |execution: &str| {
            format!(
                "{{\n\"version\": 4,\n\"update\": {{ \"source\": \"C:/src\", \"target\": \"C:/app\" }},\n\"launch\": {{ \"execution\": {execution} }}\n}}"
            )
        };

        expect_err(
            parse_body(&body(r#"{ "mode": "interpreted", "path": "C:/app/app.py" }"#)),
            "interpreter 不能为空",
        );
        parse_body(&body(
            r#"{ "mode": "interpreted", "path": "C:/app/app.py", "interpreter": ["python", "-u"] }"#,
        ))
        .unwrap();
        parse_body(&body(r#"{ "path": "C:/app/app.exe" }"#)).unwrap();
        expect_err(
            parse_body(&body(r#"{ "mode": "shell", "path": "C:/app/app.exe" }"#)),
            "解析配置失败",
        );
    }

    /// 必填字段与绝对路径校验
    #[test]
    fn required_fields_and_absolute_paths() {
        expect_err(
            parse_body(r#"{ "version": 4, "launch": { "execution": { "path": "C:/app/app.exe" } } }"#),
            "missing field `update`",
        );
        expect_err(
            parse_body(r#"{ "version": 4, "update": { "source": "C:/src", "target": "C:/app" } }"#),
            "missing field `launch`",
        );
        expect_err(
            parse_body(
                r#"{ "version": 4, "update": { "source": "C:/src", "target": "C:/app" }, "launch": { "execution": {} } }"#,
            ),
            "missing field `path`",
        );

        expect_err(
            load_update(r#"{ "source": "src", "target": "C:/app" }"#),
            "update.source 必须是绝对路径",
        );
        expect_err(
            load_update(r#"{ "source": "C:/src", "target": "app" }"#),
            "update.target 必须是绝对路径",
        );
        expect_err(
            load_update(r#"{ "source": "C:/src", "target": "C:/app", "preserve": ["temp"] }"#),
            "update.preserve",
        );
        expect_err(
            parse_body(
                r#"{ "version": 4, "update": { "source": "C:/src", "target": "C:/app" }, "launch": { "execution": { "path": "app.exe" } } }"#,
            ),
            "launch.execution.path 必须是绝对路径",
        );
        expect_err(
            parse_body(
                r#"{ "version": 4, "update": { "source": "C:/src", "target": "C:/app" }, "launch": { "execution": { "path": "C:/app/app.exe" }, "context": { "workspace": "work" } } }"#,
            ),
            "launch.context.workspace 必须是绝对路径",
        );
        expect_err(
            parse_body(
                r#"{ "version": 4, "update": { "source": "C:/src", "target": "C:/app" }, "launch": { "execution": { "path": "C:/app/app.exe" } }, "rollback": { "fallback_executable": "app.exe" } }"#,
            ),
            "rollback.fallback_executable 必须是绝对路径",
        );
    }

    /// 危险路径布局：卷根 target、source/target 重叠、备份落点是 target 自身或祖先
    #[test]
    fn dangerous_path_layouts_are_rejected() {
        expect_err(load_update(r#"{ "source": "C:/src", "target": "C:/" }"#), "不能是卷根目录");
        expect_err(load_update(r#"{ "source": "C:/app", "target": "C:/app" }"#), "不能相同");
        expect_err(
            load_update(r#"{ "source": "C:/app/dist", "target": "C:/app" }"#),
            "未落在任何 update.preserve 条目之下",
        );
        expect_err(
            load_update(r#"{ "source": "C:/app", "target": "C:/app/dist" }"#),
            "不能位于 update.source",
        );
        expect_err(
            load_update(
                r#"{ "source": "C:/src", "target": "C:/app", "backup": { "enabled": true, "location": "C:/app" } }"#,
            ),
            "不能是 update.target",
        );
        expect_err(
            load_update(r#"{ "source": "C:/src", "target": "C:/app", "backup": { "enabled": true, "location": "C:/" } }"#),
            "不能是 update.target",
        );
    }

    /// 便携布局：source 位于 target 的 preserve 目录内，备份排除该目录后放行
    #[test]
    fn nested_source_inside_preserved_target_is_allowed() {
        let ok = r#"{
"source": "C:/app/data/temp/update/staging/portable-source-0.9.0",
"target": "C:/app",
"preserve": ["C:/app/data"],
"backup": { "enabled": true, "location": "C:/app/data/temp/update/backup/bak", "exclude": ["C:/app/data"] }
}"#;
        let cfg = load_update(ok).unwrap();
        assert_eq!(
            cfg.update.source,
            PathBuf::from("C:/app/data/temp/update/staging/portable-source-0.9.0")
        );

        // 备份禁用时不要求 source 落在 exclude 中
        load_update(r#"{ "source": "C:/app/data/staging/src", "target": "C:/app", "preserve": ["C:/app/data"] }"#).unwrap();

        // 备份启用但未排除 source：拒绝
        expect_err(
            load_update(
                r#"{ "source": "C:/app/data/staging/src", "target": "C:/app", "preserve": ["C:/app/data"], "backup": { "enabled": true, "location": "C:/bak", "exclude": [] } }"#,
            ),
            "未落在任何 update.backup.exclude 条目之下",
        );

        // 备份落点与 source 重叠：拒绝
        expect_err(
            load_update(
                r#"{ "source": "C:/app/data/staging/src", "target": "C:/app", "preserve": ["C:/app/data"], "backup": { "enabled": true, "location": "C:/app/data/staging", "exclude": ["C:/app/data"] } }"#,
            ),
            "update.backup.location",
        );
    }

    /// 可省略路径字段：省略 / 空串 / null 都归一化为 None
    #[test]
    fn optional_paths_normalize_to_none() {
        let body = r#"{
"version": 4,
"runtime": { "log": { "file": "" } },
"update": { "source": "C:/src", "target": "C:/app", "backup": { "location": "" } },
"launch": { "execution": { "path": "C:/app/app.exe" }, "context": { "workspace": null } },
"rollback": { "fallback_executable": "" }
}"#;
        let cfg = parse_body(body).unwrap();
        assert_eq!(cfg.runtime.log.file, None);
        assert_eq!(cfg.update.backup.location, None);
        assert_eq!(cfg.launch.context.workspace, None);
        assert_eq!(cfg.rollback.fallback_executable, None);
    }

    /// 真正从文件读取
    #[test]
    fn load_reads_file_and_reports_missing() {
        let path = std::env::temp_dir().join(format!("updater-config-{}.json", std::process::id()));
        fs::write(&path, format!("{{\n\"version\": 4,\n{BASE}\n}}")).unwrap();
        let config = load(&path).unwrap();
        assert_eq!(config.version, 4);
        fs::remove_file(&path).unwrap();

        let error = load(&path).unwrap_err();
        assert!(matches!(error, Error::Read { .. }), "应为 Read 错误：{error}");
    }
}
