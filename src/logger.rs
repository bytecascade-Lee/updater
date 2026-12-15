//! 应用日志：控制台与文件双路输出，级别各自独立；初始化后不可变更。
//!
//! 初始化入口 [`init`] 指定控制台级别、文件级别与文件日志位置：
//! - 位置不存在：视为文件路径创建（含父目录）；若以路径分隔符结尾则视为目录，先创建目录再生成文件
//! - 位置是目录：在该目录下按当前时间自动生成 `updater-YYYYMMDD-HHMMSS-mmm.log`
//! - 位置是文件：直接追加写入

pub mod capture;
pub mod format;
pub mod level;

pub use capture::{Options as CaptureOptions, Writer as CaptureWriter};
pub use level::LogLevel;

/// 控制台日志写出前调用的清行回调（用来清除进度状态行）
pub type ClearLine = Arc<dyn Fn() + Send + Sync>;

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::console;
use tracing_subscriber::Layer;
use tracing_subscriber::fmt::{MakeWriter, layer};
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

/// 捕获子进程输出时的控制台目标
#[derive(Clone)]
pub(crate) struct ConsoleSink {
    pub(crate) out: Arc<Mutex<Box<dyn Write + Send>>>,
    pub(crate) level: LogLevel,
    pub(crate) ansi: bool,
    pub(crate) clear_line: Option<ClearLine>,
}

/// 捕获子进程输出时的投递目标（初始化后固定）
#[derive(Clone, Default)]
pub(crate) struct CaptureTarget {
    pub(crate) console: Option<ConsoleSink>,
    pub(crate) file: Option<Arc<Mutex<File>>>,
}

/// 日志初始化后的运行期状态（供捕获写入器与 runner 使用）
struct Runtime {
    capture: CaptureTarget,
    file_path: Option<PathBuf>,
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();

/// 串行写入共享日志文件（tracing 层与捕获写入器共用同一句柄）
#[derive(Clone)]
struct FileSink(Arc<Mutex<File>>);

impl Write for FileSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.lock().unwrap().flush()
    }
}

impl<'a> MakeWriter<'a> for FileSink {
    type Writer = FileSink;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// 控制台一层的写出工厂：每条控制台日志写出前先调用清行回调
#[derive(Clone)]
struct ConsoleOutput {
    clear_line: Option<ClearLine>,
}

impl<'a> MakeWriter<'a> for ConsoleOutput {
    type Writer = io::Stdout;

    fn make_writer(&'a self) -> Self::Writer {
        if let Some(clear) = &self.clear_line {
            clear();
        }
        io::stdout()
    }
}

/// 初始化全局日志订阅器。
///
/// 控制台一路在 `console::caps()` 没有可用输出通道时自动关闭；
/// 文件一路在 `file_level` 为 `Off` 或 `file_location` 为 `None` 时自动关闭（不创建文件）。
pub fn init(config: &Config) -> Result<(), InitError> {
    init_with_clear(config, None)
}

/// 初始化全局日志订阅器，并在每条控制台日志写出前调用 `clear_line`
/// （用于清除进度状态行，避免日志与进度交错；文件一路不挂该回调）。
pub fn init_with_clear(
    config: &Config,
    clear_line: Option<ClearLine>,
) -> Result<(), InitError> {
    let (subscriber, runtime) = build(config, console::caps(), clear_line)?;
    tracing::subscriber::set_global_default(subscriber).map_err(InitError::Install)?;
    let _ = RUNTIME.set(runtime);
    Ok(())
}

/// 实际打开的日志文件路径；未启用文件一路时为 `None`
pub fn file_path() -> Option<&'static Path> {
    RUNTIME
        .get()
        .and_then(|runtime| runtime.file_path.as_deref())
}

/// 创建子进程输出捕获写入器
///
/// 未初始化日志时所有输出直接丢弃（与未初始化日志的普通日志函数一致）。
pub fn capture_writer(options: CaptureOptions) -> CaptureWriter {
    let target = RUNTIME
        .get()
        .map(|runtime| runtime.capture.clone())
        .unwrap_or_default();
    capture::Writer::new(options, target)
}

/// 构建订阅器与运行期状态；与 [`init`] 分离以便测试。
fn build(
    config: &Config,
    caps: console::Caps,
    clear_line: Option<ClearLine>,
) -> Result<(impl tracing::Subscriber + use<>, Runtime), InitError> {
    let console_enabled = caps.output && config.console_level != LogLevel::Off;
    let console_layer = console_enabled.then(|| {
        layer()
            .event_format(format::LogFormat)
            .with_ansi(caps.ansi)
            .with_writer(ConsoleOutput {
                clear_line: clear_line.clone(),
            })
            .with_filter(config.console_level.filter())
    });

    let mut file_path = None;
    let mut file_handle = None;
    let file_layer = match (config.file_location.as_deref(), config.file_level) {
        (Some(location), level) if level != LogLevel::Off => {
            let (path, file) = prepare_file(location)?;
            let handle = Arc::new(Mutex::new(file));
            file_path = Some(path);
            file_handle = Some(handle.clone());
            Some(
                layer()
                    .event_format(format::LogFormat)
                    .with_ansi(false)
                    .with_writer(FileSink(handle))
                    .with_filter(level.filter()),
            )
        }
        _ => None,
    };

    let capture = CaptureTarget {
        console: console_enabled.then(|| ConsoleSink {
            out: Arc::new(Mutex::new(Box::new(io::stdout()))),
            level: config.console_level,
            ansi: caps.ansi,
            clear_line,
        }),
        file: file_handle,
    };

    let subscriber = tracing_subscriber::registry()
        .with(file_layer)
        .with(console_layer);
    Ok((
        subscriber,
        Runtime {
            capture,
            file_path,
        },
    ))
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
        let (subscriber, _runtime) = build(&config, console::Caps::SILENT, None).unwrap();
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
        let _built = build(&config, console::Caps::SILENT, None).unwrap();

        assert!(!location.exists(), "关闭的文件级别不应创建日志文件");
        let _ = fs::remove_dir_all(dir);
    }

    /// 控制台一条日志写出前先执行清行回调
    #[test]
    fn console_make_writer_runs_clear_hook() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let output = ConsoleOutput {
            clear_line: Some(Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            })),
        };
        let _writer = output.make_writer();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
