//! 子进程输出捕获
//!
//! 对应 `launch.lifecycle.capture_output` / `capture_format` / `capture_to_file`：
//! - `log` 形态：按行切分，经 [`format_capture_line`](crate::logger::format::format_capture_line) 投递；
//!   控制台按控制台级别过滤，文件一路绕过文件级别阈值强制落盘；
//! - `raw` 形态：字节原样透传，不受级别约束。

use super::{CaptureTarget, LogLevel};
use crate::logger::format;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};

/// 捕获选项
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// `true`：带时间戳与级别格式化；`false`：原样透传子进程字节
    pub log_format: bool,
    /// `true`：捕获内容写入日志文件
    pub to_file: bool,
}

/// 捕获写入器；克隆后可在多个线程中并发写入
#[derive(Clone)]
pub struct Writer {
    options: Options,
    target: CaptureTarget,
    buffer: Arc<Mutex<Vec<u8>>>,
}

impl Writer {
    pub(crate) fn new(options: Options, target: CaptureTarget) -> Self {
        Self {
            options,
            target,
            buffer: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// 刷出 `log` 形态下尚未成行的残留字节（`raw` 形态为空操作）
    pub fn flush_pending(&self) {
        if !self.options.log_format {
            return;
        }
        let line = {
            let mut pending = self.buffer.lock().unwrap();
            if pending.is_empty() {
                return;
            }
            let mut bytes = std::mem::take(&mut *pending);
            while bytes.last().is_some_and(|&byte| byte == b'\r' || byte == b'\n') {
                bytes.pop();
            }
            String::from_utf8_lossy(&bytes).into_owned()
        };
        self.emit_line(&line);
    }

    fn emit_line(&self, line: &str) {
        if let Some(console) = &self.target.console
            && console.level != LogLevel::Off
            && LogLevel::Info >= console.level
        {
            if let Some(clear) = &console.clear_line {
                clear();
            }
            let text = format::format_capture_line(LogLevel::Info, line, console.ansi);
            let mut out = console.out.lock().unwrap();
            let _ = out.write_all(text.as_bytes());
            let _ = out.flush();
        }
        if self.options.to_file
            && let Some(file) = &self.target.file
        {
            let text = format::format_capture_line(LogLevel::Info, line, false);
            let mut file = file.lock().unwrap();
            let _ = file.write_all(text.as_bytes());
            let _ = file.flush();
        }
    }

    fn write_raw(&self, bytes: &[u8]) {
        if let Some(console) = &self.target.console {
            let mut out = console.out.lock().unwrap();
            let _ = out.write_all(bytes);
            let _ = out.flush();
        }
        if self.options.to_file
            && let Some(file) = &self.target.file
        {
            let mut file = file.lock().unwrap();
            let _ = file.write_all(bytes);
            let _ = file.flush();
        }
    }
}

impl Write for Writer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if !self.options.log_format {
            self.write_raw(buf);
            return Ok(buf.len());
        }

        let lines = {
            let mut pending = self.buffer.lock().unwrap();
            pending.extend_from_slice(buf);
            let mut lines = Vec::new();
            while let Some(position) = pending.iter().position(|&byte| byte == b'\n') {
                let mut line: Vec<u8> = pending.drain(..=position).collect();
                while line
                    .last()
                    .is_some_and(|&byte| byte == b'\r' || byte == b'\n')
                {
                    line.pop();
                }
                lines.push(String::from_utf8_lossy(&line).into_owned());
            }
            lines
        };
        for line in lines {
            self.emit_line(&line);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::paths::TEST_DATA_PATH;
    use crate::logger::ConsoleSink;
    use std::fs::{self, File, OpenOptions};
    use std::path::PathBuf;

    #[derive(Clone)]
    struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

    impl Write for SharedBuffer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn scratch(tag: &str) -> (PathBuf, PathBuf) {
        let dir = PathBuf::from(TEST_DATA_PATH)
            .join(format!("updater-capture-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("run.log");
        (dir, file)
    }

    fn console(level: LogLevel, ansi: bool) -> (ConsoleSink, Arc<Mutex<Vec<u8>>>) {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let sink = ConsoleSink {
            out: Arc::new(Mutex::new(Box::new(SharedBuffer(buffer.clone())))),
            level,
            ansi,
            clear_line: None,
        };
        (sink, buffer)
    }

    fn open_file(path: &PathBuf) -> Arc<Mutex<File>> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        Arc::new(Mutex::new(file))
    }

    fn take(buffer: &Arc<Mutex<Vec<u8>>>) -> String {
        String::from_utf8(buffer.lock().unwrap().clone()).unwrap()
    }

    /// raw：原样透传，忽略级别；控制台与文件都按选项写入
    #[test]
    fn raw_passthrough_ignores_levels() {
        let (dir, path) = scratch("raw");
        let (sink, buffer) = console(LogLevel::Error, true);
        let target = CaptureTarget {
            console: Some(sink),
            file: Some(open_file(&path)),
        };
        let mut writer = Writer::new(
            Options {
                log_format: false,
                to_file: true,
            },
            target,
        );

        writer.write_all(b"raw line\nsecond").unwrap();

        assert_eq!(take(&buffer), "raw line\nsecond");
        assert_eq!(fs::read_to_string(&path).unwrap(), "raw line\nsecond");
        let _ = fs::remove_dir_all(dir);
    }

    /// log 形态：按行投递，控制台按级别过滤，文件强制落盘
    #[test]
    fn log_format_splits_lines_and_filters_console_only() {
        let (dir, path) = scratch("log");
        let (sink, buffer) = console(LogLevel::Warn, false);
        let target = CaptureTarget {
            console: Some(sink),
            file: Some(open_file(&path)),
        };
        let mut writer = Writer::new(
            Options {
                log_format: true,
                to_file: true,
            },
            target,
        );

        writer.write_all(b"first li").unwrap();
        writer.write_all(b"ne\r\nsecond").unwrap();
        writer.flush_pending();

        assert!(take(&buffer).is_empty(), "控制台级别 Warn 应过滤 INFO 捕获行");
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(lines[0].contains("[INFO]") && lines[0].ends_with("first line"), "{text}");
        assert!(lines[1].contains("[INFO]") && lines[1].ends_with("second"), "{text}");
        assert!(!text.contains('\x1b'), "文件不上色：{text:?}");
        let _ = fs::remove_dir_all(dir);
    }

    /// log 形态：控制台达到级别时也输出；to_file=false 时不写文件
    #[test]
    fn log_format_to_console_only() {
        let (dir, path) = scratch("console");
        let (sink, buffer) = console(LogLevel::Info, false);
        let target = CaptureTarget {
            console: Some(sink),
            file: Some(open_file(&path)),
        };
        let mut writer = Writer::new(
            Options {
                log_format: true,
                to_file: false,
            },
            target,
        );

        writer.write_all(b"hello\n").unwrap();

        let console_text = take(&buffer);
        assert!(console_text.contains("[INFO]") && console_text.ends_with("hello\n"), "{console_text:?}");
        assert!(fs::read_to_string(&path).unwrap().is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    /// 未初始化目标：写入静默丢弃，不 panic
    #[test]
    fn missing_target_discards_output() {
        let mut writer = Writer::new(
            Options {
                log_format: true,
                to_file: true,
            },
            CaptureTarget::default(),
        );
        writer.write_all(b"ignored\n").unwrap();
        writer.flush_pending();
    }
}
