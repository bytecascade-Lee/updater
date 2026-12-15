//! 更新器配置（当前仅支持 version 4）
//!
//! 单版本门 + 严格解析：未知字段、错误版本、非法取值都在加载期报错。
//! 省略项由 serde 的 `Default` 填充，运行期只面对取值明确的结构。

mod load;
mod model;
mod validate;

pub use load::load;
pub use model::*;

use std::fmt;
use std::path::PathBuf;

/// 配置加载与校验错误
#[derive(Debug)]
pub enum Error {
    /// 读取配置文件失败
    Read { path: PathBuf, source: std::io::Error },
    /// JSON 解析失败（含未知字段、字段类型错误、必填字段缺失等）
    Parse { path: PathBuf, source: serde_json::Error },
    /// 版本门不通过；`found > supported` 表示更新器过旧，否则表示配置过旧
    Version { found: i64, supported: u32 },
    /// 字段取值或跨字段约束不满足
    Invalid(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => {
                write!(f, "读取配置失败（{}）：{source}", path.display())
            }
            Self::Parse { path, source } => {
                write!(f, "解析配置失败（{}）：{source}", path.display())
            }
            Self::Version { found, supported } => {
                let supported_value = i64::from(*supported);
                if *found > supported_value {
                    write!(
                        f,
                        "配置结构版本 {found} 过新：此更新器仅支持版本 {supported}，请升级更新器"
                    )
                } else {
                    write!(
                        f,
                        "配置结构版本 {found} 不受支持：此更新器只接受版本 {supported}，配置已过旧，请升级生成配置的程序"
                    )
                }
            }
            Self::Invalid(message) => write!(f, "配置无效：{message}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
            Self::Version { .. } | Self::Invalid(_) => None,
        }
    }
}

/// 版本门：只认 [`SUPPORTED_VERSION`]
pub(crate) fn check_version(found: i64) -> Result<(), Error> {
    if found == i64::from(SUPPORTED_VERSION) {
        Ok(())
    } else {
        Err(Error::Version {
            found,
            supported: SUPPORTED_VERSION,
        })
    }
}
