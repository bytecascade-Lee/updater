//! 自定义 serde 适配器

use serde::{Deserialize, Deserializer, Serializer};
use std::str::FromStr;

/// `Timestamp` <-> 规范 ISO 8601
pub mod timestamp_iso8601 {
    use super::*;
    use crate::util::time::ISO8601;
    use jiff::Timestamp;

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
