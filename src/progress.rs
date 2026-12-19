//! 更新进度状态行：固定在输出最下方，通过 `\r` 原地覆盖更新。
//!
//! 是否启用由调用方决定（`runtime.headless` 或无可用控制台时传 `false`）；
//! 禁用时所有操作均为空操作。
//!
//! 内部用互斥锁保护状态，方法只取 `&self`，因此可安全地跨线程共享
//! （例如同时作为日志控制台输出的清行回调）。

use std::io::{self, Write};
use std::sync::Mutex;

/// 清除状态行时，在已渲染字符数之外多留的空白字符数（防止残留）
const CLEAR_MARGIN: usize = 16;

/// 固定在输出最下方、原地覆盖的进度状态行
pub struct Progress {
    enabled: bool,
    state: Mutex<State>,
}

struct State {
    done: bool,
    text: String,
    out: Box<dyn Write + Send>,
}

impl Progress {
    /// 创建进度状态行；`enabled=false` 时所有操作均为空操作
    pub fn new(enabled: bool) -> Self {
        Self::with_writer(enabled, io::stdout())
    }

    /// 供测试注入自定义 writer 的构造函数
    fn with_writer<W>(enabled: bool, out: W) -> Self
    where
        W: Write + Send + 'static,
    {
        Self {
            enabled,
            state: Mutex::new(State {
                done: false,
                text: String::new(),
                out: Box::new(out),
            }),
        }
    }

    /// 更新状态行文本（不换行，覆盖当前行）
    pub fn update(&self, text: impl AsRef<str>) {
        if !self.enabled {
            return;
        }
        let mut state = lock(&self.state);
        if state.done {
            return;
        }
        let text = text.as_ref();
        state.text.clear();
        state.text.push_str(text);
        let _ = write!(state.out, "\r{text}");
        let _ = state.out.flush();
    }

    /// 清除状态行所在行（日志输出前调用，避免日志与状态行交错）
    pub fn clear(&self) {
        if !self.enabled {
            return;
        }
        let mut state = lock(&self.state);
        if state.done {
            return;
        }
        clear_locked(&mut state);
    }

    /// 终止状态行：清除所在行并换行；之后 [`update`](Self::update) / [`clear`](Self::clear)
    /// 均不再输出，重复调用 [`finish`](Self::finish) 也不再生效
    pub fn finish(&self) {
        if !self.enabled {
            return;
        }
        let mut state = lock(&self.state);
        if state.done {
            return;
        }
        clear_locked(&mut state);
        state.done = true;
        let _ = state.out.write_all(b"\n");
        let _ = state.out.flush();
    }
}

/// 清除当前状态行：按字符数填充空白以覆盖整行，末尾多留余量防止残留
fn clear_locked(state: &mut State) {
    if state.text.is_empty() {
        return;
    }
    let width = state.text.chars().count() + CLEAR_MARGIN;
    let _ = write!(state.out, "\r{}\r", " ".repeat(width));
    let _ = state.out.flush();
    state.text.clear();
}

/// 获取锁；即使此前有线程在持锁时 panic，也继续使用内部状态（空操作容错）
fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Clone)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);

    impl Buffer {
        fn new() -> Self {
            Self(Arc::new(Mutex::new(Vec::new())))
        }

        fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    impl Write for Buffer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn progress(enabled: bool) -> (Progress, Buffer) {
        let buffer = Buffer::new();
        let progress = Progress::with_writer(enabled, buffer.clone());
        (progress, buffer)
    }

    #[test]
    fn disabled_is_noop() {
        let (progress, buffer) = progress(false);
        progress.update("step");
        progress.clear();
        progress.finish();
        assert!(buffer.text().is_empty());
    }

    #[test]
    fn update_overwrites_in_place() {
        let (progress, buffer) = progress(true);
        progress.update("step 1");
        progress.update("step 22");
        assert_eq!(buffer.text(), "\rstep 1\rstep 22");
    }

    #[test]
    fn clear_erases_rendered_width_and_handles_unicode() {
        let (progress, buffer) = progress(true);
        progress.update("更新");
        progress.clear();

        let expected_clear = format!("\r{}\r", " ".repeat(2 + CLEAR_MARGIN));
        assert_eq!(buffer.text(), format!("\r更新{expected_clear}"));

        // 已清除后再次 clear 不再输出
        progress.clear();
        assert_eq!(buffer.text(), format!("\r更新{expected_clear}"));
    }

    #[test]
    fn finish_clears_and_newlines_then_stops() {
        let (progress, buffer) = progress(true);
        progress.update("abc");
        progress.finish();

        let expected = format!("\rabc\r{}\r\n", " ".repeat(3 + CLEAR_MARGIN));
        assert_eq!(buffer.text(), expected);

        progress.update("after");
        progress.clear();
        progress.finish();
        assert_eq!(buffer.text(), expected);
    }

    #[test]
    fn finish_without_update_writes_only_newline() {
        let (progress, buffer) = progress(true);
        progress.finish();
        assert_eq!(buffer.text(), "\n");
    }

    #[test]
    fn clear_before_update_is_noop() {
        let (progress, buffer) = progress(true);
        progress.clear();
        assert!(buffer.text().is_empty());
    }
}
