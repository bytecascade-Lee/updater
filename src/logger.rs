//! 应用日志：控制台与文件双路输出，级别各自独立；初始化后不可变更。
//!
//! 初始化入口 [`init`] 指定控制台级别、文件级别与文件日志位置：
//! - 位置不存在：视为文件路径创建（含父目录）；若以路径分隔符结尾则视为目录，先创建目录再生成文件
//! - 位置是目录：在该目录下按当前时间自动生成 `updater-YYYYMMDD-HHMMSS-mmm.log`
//! - 位置是文件：直接追加写入

pub mod format;
pub mod level;

pub use level::LogLevel;

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::console;
use tracing_subscriber::Layer;
use tracing_subscriber::fmt::layer;
use tracing_subscriber::layer::SubscriberExt;

/// 日志初始化配置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// 控制台一路的最低级别；`Off` 关闭控制台输出。
    pub console_level: LogLevel,
    /// 文件一路的最低级别；`Off` 关闭文件输出。
    pub file_level: LogLevel,
    /// 文件日志位置（文件或目录）；`None` 关闭文件输出。
    pub file_location: Option<PathBuf>,
}

/// 日志初始化错误。
#[derive(Debug)]
pub enum InitError {
    /// 准备或打开日志文件失败。
    File { path: PathBuf, source: io::Error },
    /// 全局日志订阅器安装失败（例如重复初始化）。
    Install(tracing::subscriber::SetGlobalDefaultError),
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { path, source } => {
                write!(f, "日志文件初始化失败（{}）：{source}", path.display())
            }
            Self::Install(error) => write!(f, "安装全局日志订阅器失败：{error}"),
        }
    }
}

impl std::error::Error for InitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File { source, .. } => Some(source),
            Self::Install(error) => Some(error),
        }
    }
}

/// 初始化全局日志订阅器。
///
/// 控制台一路在 `console::caps()` 没有可用输出通道时自动关闭；
/// 文件一路在 `file_level` 为 `Off` 或 `file_location` 为 `None` 时自动关闭（不创建文件）。
pub fn init(config: &Config) -> Result<(), InitError> {
    let subscriber = build(config, console::caps())?;
    tracing::subscriber::set_global_default(subscriber).map_err(InitError::Install)
}

/// 构建订阅器；与 [`init`] 分离以便测试。
fn build(
    config: &Config,
    caps: console::Caps,
) -> Result<impl tracing::Subscriber + use < >, InitError> {
    let console_layer = (caps.output && config.console_level != LogLevel::Off).then(|| {
        layer()
            .event_format(format::LogFormat)
            .with_ansi(caps.ansi)
            .with_writer(std::io::stdout)
            .with_filter(config.console_level.filter())
    });

    let file_layer = match (config.file_location.as_deref(), config.file_level) {
        (Some(location), level) if level != LogLevel::Off => {
            let (_path, file) = prepare_file(location)?;
            Some(
                layer()
                    .event_format(format::LogFormat)
                    .with_ansi(false)
                    .with_writer(Mutex::new(file))
                    .with_filter(level.filter()),
            )
        }
        _ => None,
    };

    Ok(tracing_subscriber::registry()
        .with(file_layer)
        .with(console_layer))
}

/// 解析位置并打开日志文件，返回实际写入的文件路径与句柄。
fn prepare_file(location: &Path) -> Result<(PathBuf, File), InitError> {
    let path = resolve_location(location)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| InitError::File {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|source| InitError::File {
            path: path.clone(),
            source,
        })?;
    Ok((path, file))
}

/// 解析文件日志位置，返回最终写入的路径。
fn resolve_location(location: &Path) -> Result<PathBuf, InitError> {
    match fs::metadata(location) {
        Ok(meta) if meta.is_dir() => Ok(generated_log_path(location)),
        Ok(_) => Ok(location.to_path_buf()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if has_trailing_separator(location) {
                fs::create_dir_all(location).map_err(|source| InitError::File {
                    path: location.to_path_buf(),
                    source,
                })?;
                Ok(generated_log_path(location))
            } else {
                Ok(location.to_path_buf())
            }
        }
        Err(source) => Err(InitError::File {
            path: location.to_path_buf(),
            source,
        }),
    }
}

/// 路径是否以分隔符结尾（尾部分隔符会被 `Path` 吞掉，只能看原始字符串）。
fn has_trailing_separator(path: &Path) -> bool {
    let text = path.as_os_str().to_string_lossy();
    text.ends_with('/') || text.ends_with('\\')
}

/// 在目录下生成一个带 UTC 时间戳的日志文件名。
fn generated_log_path(dir: &Path) -> PathBuf {
    let now = jiff::Timestamp::now();
    let stamp = now.strftime("%Y%m%d-%H%M%S");
    let millis = now.as_millisecond().rem_euclid(1000);
    dir.join(format!("updater-{stamp}-{millis:03}.log"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::paths::TEST_DATA_PATH;
    use std::io::Write;

    /// 每个用例独占的临时目录
    fn scratch(tag: &str) -> PathBuf {
        let dir = PathBuf::from(TEST_DATA_PATH).join(format!("updater-logger-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 已存在的目录：在目录内自动生成日志文件
    #[test]
    fn existing_directory_generates_log_file() {
        let dir = scratch("dir");
        let (path, file) = prepare_file(&dir).unwrap();
        drop(file);

        assert_eq!(path.parent(), Some(dir.as_path()));
        assert_eq!(path.extension().and_then(|ext| ext.to_str()), Some("log"));
        let name = path.file_name().unwrap().to_string_lossy();
        assert!(
            name.starts_with("updater-"),
            "自动生成的日志文件名应带 updater- 前缀：{name}"
        );
        assert!(path.is_file());
        let _ = fs::remove_dir_all(dir);
    }

    /// 不存在的路径：按文件创建（含父目录）
    #[test]
    fn missing_location_is_created_as_file() {
        let dir = scratch("missing");
        let location = dir.join("nested").join("run.log");
        let (path, mut file) = prepare_file(&location).unwrap();
        file.write_all(b"hello\n").unwrap();
        drop(file);

        assert_eq!(path, location);
        assert_eq!(fs::read_to_string(&path).unwrap(), "hello\n");
        let _ = fs::remove_dir_all(dir);
    }

    /// 已存在的文件：直接追加，不截断
    #[test]
    fn existing_file_is_appended() {
        let dir = scratch("append");
        let location = dir.join("run.log");
        fs::write(&location, b"old\n").unwrap();
        let (path, mut file) = prepare_file(&location).unwrap();
        file.write_all(b"new\n").unwrap();
        drop(file);

        assert_eq!(path, location);
        assert_eq!(fs::read_to_string(&path).unwrap(), "old\nnew\n");
        let _ = fs::remove_dir_all(dir);
    }

    /// 不存在的目录写法（路径以分隔符结尾）：创建目录并生成日志文件
    #[test]
    fn missing_directory_hint_generates_file_inside() {
        let dir = scratch("hint");
        let hint = PathBuf::from(format!("{}\\", dir.join("logs").display()));
        let (path, file) = prepare_file(&hint).unwrap();
        drop(file);

        let expected_dir = dir.join("logs");
        assert_eq!(path.parent(), Some(expected_dir.as_path()));
        assert!(path.is_file());
        let _ = fs::remove_dir_all(dir);
    }

    /// 文件一路按 `file_level` 过滤
    #[test]
    fn file_layer_respects_file_level() {
        let dir = scratch("filter");
        let location = dir.join("run.log");
        let config = Config {
            console_level: LogLevel::Info,
            file_level: LogLevel::Info,
            file_location: Some(location.clone()),
        };
        let subscriber = build(&config, console::Caps::SILENT).unwrap();
        let dispatch = tracing::Dispatch::new(subscriber);
        tracing::dispatcher::with_default(&dispatch, || {
            tracing::info!("visible-line");
            tracing::debug!("hidden-line");
        });

        let text = fs::read_to_string(&location).unwrap();
        assert!(text.contains("visible-line"), "INFO 应落盘：{text}");
        assert!(!text.contains("hidden-line"), "低于文件级别的 DEBUG 不应落盘：{text}");
        let _ = fs::remove_dir_all(dir);
    }

    /// 文件级别为 `Off` 时不创建文件
    #[test]
    fn off_file_level_does_not_create_file() {
        let dir = scratch("off");
        let location = dir.join("run.log");
        let config = Config {
            console_level: LogLevel::Off,
            file_level: LogLevel::Off,
            file_location: Some(location.clone()),
        };
        let _subscriber = build(&config, console::Caps::SILENT).unwrap();

        assert!(!location.exists(), "关闭的文件级别不应创建日志文件");
        let _ = fs::remove_dir_all(dir);
    }
}
