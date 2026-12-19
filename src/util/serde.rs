//! 自定义 serde 适配器

use serde::{Deserialize, Deserializer};
use std::path::PathBuf;

/// 可选路径：省略 / null / 空串均归一化为 `None`，非空串按路径解析
pub mod optional_path {
    use super::*;

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<PathBuf>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Option::<String>::deserialize(deserializer)?;
        Ok(raw.filter(|text| !text.is_empty()).map(PathBuf::from))
    }
}

/// 缺省时的布尔字段默认值：`true`（配合 `#[serde(default = "default_true")]`）
pub const fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Deserialize, PartialEq)]
    struct PathHolder {
        #[serde(default, deserialize_with = "optional_path::deserialize")]
        path: Option<PathBuf>,
    }

    #[test]
    fn optional_path_normalizes_missing_null_and_empty_to_none() {
        for json in ["{}", r#"{"path":null}"#, r#"{"path":""}"#] {
            let holder: PathHolder = serde_json::from_str(json).unwrap();
            assert_eq!(holder.path, None, "输入：{json}");
        }
    }

    #[test]
    fn optional_path_keeps_non_empty_path() {
        let holder: PathHolder = serde_json::from_str(r#"{"path":"C:/Data/app"}"#).unwrap();
        assert_eq!(holder.path, Some(PathBuf::from("C:/Data/app")));
    }

    #[derive(Debug, Deserialize, PartialEq)]
    struct BoolHolder {
        #[serde(default = "default_true")]
        flag: bool,
    }

    #[test]
    fn default_true_applies_only_when_field_is_missing() {
        assert!(serde_json::from_str::<BoolHolder>("{}").unwrap().flag);
        assert!(serde_json::from_str::<BoolHolder>(r#"{"flag":true}"#).unwrap().flag);
        assert!(!serde_json::from_str::<BoolHolder>(r#"{"flag":false}"#).unwrap().flag);
        assert!(default_true());
    }
}
