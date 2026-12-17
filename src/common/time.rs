//! 时间格式化与 serde 适配

use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serializer};
use std::fmt;
use std::str::FromStr;

/// 规范 ISO 8601 时间字符串
///
/// - UTC
/// - 恒为三位小数
/// - 采用 `Z` 后缀
pub struct ISO8601<'a>(pub &'a Timestamp);

impl fmt::Display for ISO8601<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.3}", self.0)
    }
}

/// 当前 UTC 时间的规范 ISO 8601 字符串
pub fn now_iso8601() -> String {
    ISO8601(&Timestamp::now()).to_string()
}

/// `Timestamp` <-> 规范 ISO 8601
pub mod timestamp_iso8601 {
    use super::*;

    pub fn serialize<S>(value: &Timestamp, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.collect_str(&ISO8601(value))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Timestamp, D::Error>
    where
        D: Deserializer<'de>,
    {
        let text = String::deserialize(deserializer)?;
        Timestamp::from_str(&text).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;

    #[test]
    fn iso8601_is_fixed_width() {
        // 整秒：默认 Display 会输出 `…:00Z`，ISO8601 必须补足 `.000`
        let ts = Timestamp::from_str("2026-10-27T01:34:23Z").unwrap();
        assert_eq!(ISO8601(&ts).to_string(), "2026-10-27T01:34:23.000Z");

        let ts = Timestamp::from_str("2026-10-27T01:34:23.158Z").unwrap();
        assert_eq!(ISO8601(&ts).to_string(), "2026-10-27T01:34:23.158Z");
    }

    /// 非 UTC 输入会被归一化为 UTC —— 这正是定长串能直接比较的前提
    #[test]
    fn iso8601_normalizes_offset() {
        let ts = Timestamp::from_str("2026-10-27T09:34:23.158+08:00").unwrap();
        assert_eq!(ISO8601(&ts).to_string(), "2026-10-27T01:34:23.158Z");
    }

    #[test]
    fn iso8601_round_trips() {
        let ts = Timestamp::from_millisecond(1_700_000_000_123).unwrap();
        let text = ISO8601(&ts).to_string();
        assert_eq!(Timestamp::from_str(&text).unwrap(), ts);
    }

    /// 直接取当前时间的快捷方法必须产出可解析的定长 UTC 串
    #[test]
    fn now_iso8601_is_canonical() {
        let text = now_iso8601();
        assert_eq!(text.len(), 24, "应为定长 ISO 8601 串：{text:?}");
        assert_eq!(&text[19..20], ".", "小数位必须存在：{text}");
        assert!(text.ends_with('Z'), "必须是 UTC：{text}");
        Timestamp::from_str(&text).unwrap();
    }

    #[derive(Debug, Deserialize, PartialEq, Serialize)]
    struct Holder {
        #[serde(with = "timestamp_iso8601")]
        at: Timestamp,
    }

    #[test]
    fn timestamp_serde_round_trips() {
        let holder = Holder {
            at: Timestamp::from_str("2026-10-27T09:34:23.158+08:00").unwrap(),
        };
        let json = serde_json::to_string(&holder).unwrap();
        assert_eq!(json, r#"{"at":"2026-10-27T01:34:23.158Z"}"#);

        let parsed: Holder = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, holder);
    }

    #[test]
    fn timestamp_serde_rejects_invalid_input() {
        assert!(serde_json::from_str::<Holder>(r#"{"at":"not-a-time"}"#).is_err());
        assert!(serde_json::from_str::<Holder>(r#"{"at":1700000000}"#).is_err());
    }
}
