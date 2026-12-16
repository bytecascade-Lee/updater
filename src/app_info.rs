//! 应用信息：版本、目标平台与构建元数据

#[cfg(mode = "dev")]
use crate::common::paths::BUILD_INFO_PATH;
use crate::common::sys::{Arch, CURRENT_ARCH, CURRENT_OS, OS};
use crate::util::serde::timestamp_iso8601;
use jiff::Timestamp;
use semver::Version;
use serde::{Deserialize, Serialize};
#[cfg(mode = "dev")]
use std::path::PathBuf;
use std::sync::LazyLock;

/// 构建元数据
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct BuildInfo {
    pub ref_name: String,
    pub commit_count: i32,
    pub commit_hash: String,
    pub abbreviated_hash: String,

    #[serde(with = "timestamp_iso8601")]
    pub commit_time: Timestamp,

    #[serde(with = "timestamp_iso8601")]
    pub build_time: Timestamp,
}

/// 应用信息：版本、目标平台与构建元数据
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
pub struct AppInfo {
    pub version: Version,
    pub target: String,
    pub os: OS,
    pub arch: Arch,
    #[serde(flatten)]
    pub build_info: BuildInfo,
}

/// 开发态读取生成文件，构建态把它编进二进制
#[cfg(mode = "dev")]
fn raw() -> String {
    let path = PathBuf::from(BUILD_INFO_PATH);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("读取 {} 失败：{e}；请先运行 codegen 脚本", path.display()))
}

#[cfg(mode = "prod")]
fn raw() -> &'static str {
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/resources/gen/build/build_info.json"))
}

fn load() -> AppInfo {
    let build_info: BuildInfo = serde_json::from_str(&raw()).unwrap_or_else(|e| {
        panic!("解析构建元数据失败：{e}；build_info.json 与 BuildInfo 不一致，请重新运行 codegen 脚本")
    });

    AppInfo {
        version: Version::parse(env!("CARGO_PKG_VERSION")).unwrap(),
        target: env!("UPDATER_TARGET").to_owned(),
        os: CURRENT_OS,
        arch: CURRENT_ARCH,
        build_info,
    }
}

static APP_INFO: LazyLock<AppInfo> = LazyLock::new(load);

/// 获取 AppInfo 的引用
pub fn app_info() -> &'static AppInfo {
    &APP_INFO
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_info_file_matches_contract() {
        let build = &app_info().build_info;
        assert!(!build.ref_name.is_empty());
        assert!(!build.commit_hash.is_empty());
        assert!(build.commit_hash.starts_with(&build.abbreviated_hash));
        assert!(build.build_time >= build.commit_time);
    }

    #[test]
    fn app_info_reports_cargo_version_and_platform() {
        let info = app_info();
        assert_eq!(info.version, Version::parse(env!("CARGO_PKG_VERSION")).unwrap());
        assert_eq!(info.os, OS::Windows);
        assert!(info.target.contains("windows"), "target 应包含 windows：{}", info.target);
    }

    /// `--build-info --json` 的输出必须是一层扁平对象
    #[test]
    fn app_info_serializes_to_flat_object() {
        let value = serde_json::to_value(app_info()).unwrap();
        let object = value.as_object().expect("应为 JSON 对象");

        for key in [
            "version",
            "target",
            "os",
            "arch",
            "ref_name",
            "commit_count",
            "commit_hash",
            "abbreviated_hash",
            "commit_time",
            "build_time",
        ] {
            assert!(object.contains_key(key), "JSON 缺少 {key}：{value}");
        }

        assert_eq!(object["os"], "windows");
        assert!(
            matches!(object["arch"].as_str(), Some("x86_64" | "arm64")),
            "arch 应为小写枚举值：{value}"
        );
        for key in ["commit_time", "build_time"] {
            let text = object[key].as_str().expect("时间应为字符串");
            assert_eq!(text.len(), 24, "{key} 应为定长 ISO 8601：{text}");
            assert!(text.ends_with('Z'), "{key} 应为 UTC：{text}");
        }
    }
}
