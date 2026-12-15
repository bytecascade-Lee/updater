//! 配置数据结构与默认值

use crate::logger::LogLevel;
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// 更新器唯一接受的配置结构版本
pub const SUPPORTED_VERSION: u32 = 4;

/// 等待旧进程退出的默认超时（毫秒）
pub const DEFAULT_WAIT_TIMEOUT: u64 = 5000;
/// 等待旧进程退出的默认轮询间隔（毫秒）
pub const DEFAULT_WAIT_INTERVAL: u64 = 250;
/// 回滚时启动 fallback_executable 的默认尝试次数
pub const DEFAULT_MAX_ATTEMPTS: u32 = 1;

/// 顶层配置
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// 编辑器 JSON 架构关联指令
    #[serde(rename = "$schema", default)]
    pub schema: String,
    pub version: u32,
    #[serde(default)]
    pub runtime: Runtime,
    #[serde(default)]
    pub wait: Wait,
    pub update: Update,
    pub launch: Launch,
    #[serde(default)]
    pub rollback: Rollback,
}

/// 更新器进程自身的 UI 与日志行为
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Runtime {
    /// 无界面模式：true 时不显示进度 UI
    pub headless: bool,
    pub log: Log,
}

/// 日志的落盘与分级
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Log {
    /// 日志文件路径；`None`（省略 / 空串 / null）表示不写日志文件
    #[serde(deserialize_with = "optional_path")]
    pub file: Option<PathBuf>,
    pub level: LogLevels,
}

/// 控制台与日志文件各自的最低级别
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct LogLevels {
    pub console: LogLevel,
    pub file: LogLevel,
}

/// 等待旧进程退出的策略
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Wait {
    /// 等待退出的旧进程 PID 列表；空数组表示跳过等待阶段
    pub pids: Vec<u32>,
    pub timeout: u64,
    pub force_kill: bool,
    pub interval: u64,
}

impl Default for Wait {
    fn default() -> Self {
        Self {
            pids: Vec::new(),
            timeout: DEFAULT_WAIT_TIMEOUT,
            force_kill: false,
            interval: DEFAULT_WAIT_INTERVAL,
        }
    }
}

/// 文件替换核心操作
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub source: PathBuf,
    pub target: PathBuf,
    #[serde(default)]
    pub preserve: Vec<PathBuf>,
    #[serde(default = "default_true")]
    pub clean_before_copy: bool,
    #[serde(default)]
    pub backup: Backup,
}

/// 备份配置
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Backup {
    pub enabled: bool,
    /// 备份目录；`None` 时自动生成
    #[serde(deserialize_with = "optional_path")]
    pub location: Option<PathBuf>,
    pub exclude: Vec<PathBuf>,
    pub cleanup_on_success: bool,
}

/// 新进程启动配置
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    pub execution: Execution,
    #[serde(default)]
    pub context: Context,
    #[serde(default)]
    pub lifecycle: Lifecycle,
}

/// 执行机制
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Execution {
    #[serde(default)]
    pub mode: ExecutionMode,
    pub path: PathBuf,
    #[serde(default)]
    pub interpreter: Vec<String>,
}

/// 启动方式
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExecutionMode {
    #[default]
    Direct,
    Interpreted,
}

/// 运行时环境
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Context {
    /// 子进程工作目录；`None` 时取 path 所在目录
    #[serde(deserialize_with = "optional_path")]
    pub workspace: Option<PathBuf>,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
}

/// 更新器驻留行为
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Lifecycle {
    /// 0 = 启动后分离退出；-1 = 无限等待；>0 = 守护毫秒数
    pub stay_alive: i64,
    pub capture_output: bool,
    pub capture_format: CaptureFormat,
    pub capture_to_file: bool,
}

impl Default for Lifecycle {
    fn default() -> Self {
        Self {
            stay_alive: 0,
            capture_output: false,
            capture_format: CaptureFormat::Log,
            capture_to_file: true,
        }
    }
}

/// 捕获输出的落地形态
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CaptureFormat {
    /// 带时间戳与级别，与更新器自身日志同形
    #[default]
    Log,
    /// 原样透传子进程字节
    Raw,
}

/// 失败恢复策略
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Rollback {
    pub enabled: bool,
    /// 回滚时启动的备用可执行文件；`None` 表示不使用
    #[serde(deserialize_with = "optional_path")]
    pub fallback_executable: Option<PathBuf>,
    pub max_attempts: u32,
}

impl Default for Rollback {
    fn default() -> Self {
        Self {
            enabled: false,
            fallback_executable: None,
            max_attempts: DEFAULT_MAX_ATTEMPTS,
        }
    }
}

/// 空串 / null / 省略均归一化为 `None`，非空串按路径解析
fn optional_path<'de, D>(deserializer: D) -> Result<Option<PathBuf>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(deserializer)?;
    Ok(raw.filter(|text| !text.is_empty()).map(PathBuf::from))
}

fn default_true() -> bool {
    true
}
