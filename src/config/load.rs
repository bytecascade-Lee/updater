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
    use crate::config::model::{CaptureFormat, ExecutionMode, UpdateMode};
    use crate::logger::LogLevel;
    use std::collections::BTreeMap;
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

    fn load_update_backup(update: &str, backup: &str) -> Result<Config, Error> {
        parse_body(&format!(
            "{{\n\"version\": 4,\n\"update\": {update},\n\"backup\": {backup},\n\"launch\": {{ \"execution\": {{ \"path\": \"C:/app/app.exe\" }} }}\n}}"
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

    /// backup.location 落点规则：target 之外放行；target 之内必须命中 preserve
    #[test]
    fn backup_location_placement() {
        let cases: &[(&str, &str, &str, &str)] = &[
            (
                r#"{ "source": "C:/src", "target": "C:/app", "preserve": [] }"#,
                r#"{ "enabled": true, "location": "C:/bak/app_bak" }"#,
                "",
                "",
            ),
            (
                r#"{ "source": "C:/src", "target": "C:/app", "preserve": ["temp"] }"#,
                r#"{ "enabled": true, "location": "C:/app/temp/upd/backup/portable-backup-1" }"#,
                "",
                "",
            ),
            (
                r#"{ "source": "C:/src", "target": "C:/app", "preserve": [] }"#,
                r#"{ "enabled": true, "location": "C:/app/temp/upd/backup" }"#,
                "",
                "未落在任何 update.preserve 条目之下",
            ),
            (
                r#"{ "source": "C:/src", "target": "C:/app", "preserve": ["temp"] }"#,
                r#"{ "enabled": true, "location": "C:/app/other/backup" }"#,
                "",
                "未落在任何 update.preserve 条目之下",
            ),
            (
                r#"{ "source": "C:/src", "target": "C:/app" }"#,
                r#"{ "enabled": true, "location": "app_bak" }"#,
                "",
                "backup.location 必须是绝对路径",
            ),
        ];

        for (update, backup, _, expected) in cases {
            let result = load_update_backup(update, backup);
            if expected.is_empty() {
                let config = result.unwrap();
                assert!(!config.backup.cleanup_on_success);
            } else {
                expect_err(result, expected);
            }
        }
    }

    /// update.mode 与相对 preserve：preserve 解析到 target 下，非法枚举与绝对/越界条目被拒绝
    #[test]
    fn update_mode_and_preserve() {
        let cfg = load_update(
            r#"{ "source": "C:/src", "target": "C:/app", "mode": "overlay", "preserve": ["data", "data/cache"] }"#,
        )
        .unwrap();
        assert_eq!(cfg.update.mode, UpdateMode::Overlay);
        assert_eq!(
            cfg.update.preserve_paths(),
            vec![PathBuf::from("C:/app/data"), PathBuf::from("C:/app/data/cache"),]
        );

        expect_err(
            load_update(r#"{ "source": "C:/src", "target": "C:/app", "mode": "clean" }"#),
            "解析配置失败",
        );
        expect_err(
            load_update(r#"{ "source": "C:/src", "target": "C:/app", "preserve": ["C:/temp"] }"#),
            "必须是相对 update.target",
        );
        expect_err(
            load_update(r#"{ "source": "C:/src", "target": "C:/app", "preserve": ["../temp"] }"#),
            "只能包含普通路径段",
        );
        expect_err(
            load_update(r#"{ "source": "C:/src", "target": "C:/app", "preserve": [""] }"#),
            "update.preserve 条目不能为空",
        );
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

    /// launch.lifecycle.capture 的默认值、显式值与非法枚举
    #[test]
    fn capture_fields() {
        let cfg = load_lifecycle(r#"{ "stay_alive": -1, "capture": { "enabled": true } }"#).unwrap();
        assert!(cfg.launch.lifecycle.capture.enabled);
        assert_eq!(cfg.launch.lifecycle.capture.format, CaptureFormat::Log);
        assert!(cfg.launch.lifecycle.capture.to_file);

        let cfg =
            load_lifecycle(r#"{ "stay_alive": -1, "capture": { "enabled": true, "format": "raw", "to_file": false } }"#)
                .unwrap();
        assert_eq!(cfg.launch.lifecycle.capture.format, CaptureFormat::Raw);
        assert!(!cfg.launch.lifecycle.capture.to_file);

        expect_err(load_lifecycle(r#"{ "capture": { "format": "nested" } }"#), "解析配置失败");
        expect_err(load_lifecycle(r#"{ "capture_output": true }"#), "unknown field");
    }

    /// 省略即默认值；显式零值必须保留
    #[test]
    fn defaults_resolution() {
        let cfg = parse_body(&format!("{{\n\"version\": 4,\n{BASE}\n}}")).unwrap();
        assert_eq!(cfg.wait.timeout, 5000);
        assert_eq!(cfg.wait.interval, 250);
        assert!(!cfg.wait.force_kill);
        assert_eq!(cfg.update.mode, UpdateMode::Replace);
        assert!(cfg.update.preserve.is_empty());
        assert!(!cfg.backup.enabled);
        assert!(!cfg.backup.cleanup_on_success);
        assert_eq!(cfg.backup.location, None);
        assert!(cfg.launch.lifecycle.capture.to_file);
        assert!(!cfg.launch.lifecycle.capture.enabled);
        assert_eq!(cfg.launch.lifecycle.capture.format, CaptureFormat::Log);
        assert_eq!(cfg.launch.execution.mode, ExecutionMode::Direct);
        assert!(!cfg.recovery.restore);
        assert!(cfg.recovery.launch.is_none());
        assert_eq!(cfg.recovery.max_attempts, 1);
        assert_eq!(cfg.launch.lifecycle.stay_alive, 0);
        assert!(!cfg.runtime.headless);

        let body = r#"{
"version": 4,
"wait": { "timeout": 0, "interval": 0 },
"update": { "source": "C:/src", "target": "C:/app", "mode": "overlay", "preserve": ["data"] },
"backup": { "enabled": true, "cleanup_on_success": true },
"launch": { "execution": { "path": "C:/app/app.exe" }, "lifecycle": { "capture": { "to_file": false } } },
"recovery": { "restore": true, "max_attempts": 3 }
}"#;
        let cfg = parse_body(body).unwrap();
        assert_eq!(cfg.wait.timeout, 0);
        assert_eq!(cfg.wait.interval, 0);
        assert_eq!(cfg.update.mode, UpdateMode::Overlay);
        assert!(cfg.backup.enabled);
        assert!(cfg.backup.cleanup_on_success);
        assert!(!cfg.launch.lifecycle.capture.to_file);
        assert_eq!(cfg.recovery.max_attempts, 3);
        assert!(cfg.recovery.restore);

        let body = r#"{
"version": 4,
"update": { "source": "C:/src", "target": "C:/app" },
"launch": { "execution": { "path": "C:/app/app.exe" } },
"recovery": { "max_attempts": 0 }
}"#;
        expect_err(parse_body(body), "recovery.max_attempts");
    }

    /// recovery：restore 依赖 backup；launch 独立 execution，context 逐字段覆盖/继承
    #[test]
    fn recovery_rules_and_context_inheritance() {
        expect_err(
            parse_body(
                r#"{ "version": 4, "update": { "source": "C:/src", "target": "C:/app" }, "launch": { "execution": { "path": "C:/app/app.exe" } }, "recovery": { "restore": true } }"#,
            ),
            "backup.enabled",
        );

        let cfg = parse_body(
            r#"{
"version": 4,
"update": { "source": "C:/src", "target": "C:/app" },
"backup": { "enabled": true },
"launch": {
  "execution": { "path": "C:/app/app.exe" },
  "context": { "workspace": "C:/app", "args": ["--new"], "env": { "A": "1", "B": "2" } }
},
"recovery": {
  "restore": true,
  "launch": {
    "execution": { "path": "C:/app/old.exe" },
    "context": { "args": ["--recovery"] }
  },
  "max_attempts": 2
}
}"#,
        )
        .unwrap();
        let base = &cfg.launch.context;
        let recovery_launch = cfg.recovery.launch.as_ref().unwrap();
        assert_eq!(recovery_launch.execution.path, PathBuf::from("C:/app/old.exe"));
        assert_eq!(recovery_launch.context.workspace, None);
        assert_eq!(recovery_launch.context.args, Some(vec!["--recovery".to_owned()]));
        assert_eq!(recovery_launch.context.env, None);

        let resolved = recovery_launch.resolve_context(base);
        assert_eq!(resolved.workspace, Some(PathBuf::from("C:/app")));
        assert_eq!(resolved.args, Some(vec!["--recovery".to_owned()]));
        assert_eq!(
            resolved.env,
            Some(BTreeMap::from([
                ("A".to_owned(), "1".to_owned()),
                ("B".to_owned(), "2".to_owned()),
            ]))
        );

        // 显式空 args / env 覆盖继承值而非回退
        let cfg = parse_body(
            r#"{
"version": 4,
"update": { "source": "C:/src", "target": "C:/app" },
"launch": {
  "execution": { "path": "C:/app/app.exe" },
  "context": { "args": ["--new"], "env": { "A": "1" } }
},
"recovery": {
  "launch": {
    "execution": { "path": "C:/app/old.exe" },
    "context": { "args": [], "env": {} }
  }
}
}"#,
        )
        .unwrap();
        let resolved = cfg.recovery.launch.as_ref().unwrap().resolve_context(&cfg.launch.context);
        assert_eq!(resolved.args, Some(Vec::new()));
        assert_eq!(resolved.env, Some(BTreeMap::new()));
        assert_eq!(resolved.workspace, None);

        // 恢复启动的路径与 context 仍需满足绝对路径与解释器约束
        expect_err(
            parse_body(
                r#"{ "version": 4, "update": { "source": "C:/src", "target": "C:/app" }, "launch": { "execution": { "path": "C:/app/app.exe" } }, "recovery": { "launch": { "execution": { "path": "old.exe" } } } }"#,
            ),
            "recovery.launch.execution.path 必须是绝对路径",
        );
        expect_err(
            parse_body(
                r#"{ "version": 4, "update": { "source": "C:/src", "target": "C:/app" }, "launch": { "execution": { "path": "C:/app/app.exe" } }, "recovery": { "launch": { "execution": { "mode": "interpreted", "path": "C:/app/old.py" } } } }"#,
            ),
            "recovery.launch.execution.interpreter 不能为空",
        );
        expect_err(
            parse_body(
                r#"{ "version": 4, "update": { "source": "C:/src", "target": "C:/app" }, "launch": { "execution": { "path": "C:/app/app.exe" } }, "recovery": { "launch": { "execution": { "path": "C:/app/old.exe" }, "context": { "workspace": "work" } } } }"#,
            ),
            "recovery.launch.context.workspace 必须是绝对路径",
        );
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
        expect_err(
            parse_body(
                "{\n\"version\": 4,\n\"update\": { \"source\": \"C:/src\", \"target\": \"C:/app\", \"clean_before_copy\": true },\n\"launch\": { \"execution\": { \"path\": \"C:/app/app.exe\" } }\n}",
            ),
            "unknown field `clean_before_copy`",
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
            load_update_backup(
                r#"{ "source": "C:/src", "target": "C:/app" }"#,
                r#"{ "enabled": true, "location": "bak" }"#,
            ),
            "backup.location 必须是绝对路径",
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
            load_update_backup(
                r#"{ "source": "C:/src", "target": "C:/app" }"#,
                r#"{ "enabled": true, "location": "C:/app" }"#,
            ),
            "不能是 update.target",
        );
        expect_err(
            load_update_backup(
                r#"{ "source": "C:/src", "target": "C:/app" }"#,
                r#"{ "enabled": true, "location": "C:/" }"#,
            ),
            "不能是 update.target",
        );
    }

    /// 便携布局：source 位于 target 的 preserve 目录内；备份自动排除 preserve
    #[test]
    fn nested_source_inside_preserved_target_is_allowed() {
        let ok = r#"{
"source": "C:/app/data/temp/update/staging/portable-source-0.9.0",
"target": "C:/app",
"preserve": ["data"]
}"#;
        let cfg =
            load_update_backup(ok, r#"{ "enabled": true, "location": "C:/app/data/temp/update/backup/bak" }"#).unwrap();
        assert_eq!(
            cfg.update.source,
            PathBuf::from("C:/app/data/temp/update/staging/portable-source-0.9.0")
        );
        assert_eq!(cfg.update.preserve_paths(), vec![PathBuf::from("C:/app/data")]);

        // 备份禁用时同样放行
        load_update(ok).unwrap();

        // source 在 target 内但 preserve 未覆盖：拒绝
        expect_err(
            load_update(r#"{ "source": "C:/app/data/staging/src", "target": "C:/app", "preserve": ["other"] }"#),
            "未落在任何 update.preserve 条目之下",
        );

        // 备份落点与 source 重叠：拒绝
        expect_err(
            load_update_backup(
                r#"{ "source": "C:/app/data/staging/src", "target": "C:/app", "preserve": ["data"] }"#,
                r#"{ "enabled": true, "location": "C:/app/data/staging" }"#,
            ),
            "backup.location（C:/app/data/staging）与 update.source",
        );
    }

    /// 可省略路径字段：省略 / 空串 / null 都归一化为 None
    #[test]
    fn optional_paths_normalize_to_none() {
        let body = r#"{
"version": 4,
"runtime": { "log": { "file": "" } },
"update": { "source": "C:/src", "target": "C:/app" },
"backup": { "location": "" },
"launch": { "execution": { "path": "C:/app/app.exe" }, "context": { "workspace": null } },
"recovery": { "launch": { "execution": { "path": "C:/app/old.exe" }, "context": { "workspace": "" } } }
}"#;
        let cfg = parse_body(body).unwrap();
        assert_eq!(cfg.runtime.log.file, None);
        assert_eq!(cfg.backup.location, None);
        assert_eq!(cfg.launch.context.workspace, None);
        let recovery_launch = cfg.recovery.launch.as_ref().unwrap();
        assert_eq!(recovery_launch.context.workspace, None);
        assert_eq!(recovery_launch.context.args, None);
        assert_eq!(recovery_launch.context.env, None);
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
