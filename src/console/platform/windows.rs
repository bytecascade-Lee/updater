//! Windows 控制台判定与附着

use crate::console::Caps;
use std::sync::LazyLock;
use windows_sys::Win32::Foundation::HANDLE;

/// 标准输出的现状。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stdio {
    /// 已持有控制台
    Console,
    /// 指向文件或管道，有输出通道，但没有终端语义
    Redirected,
    /// 无效句柄：双击 / 自启动 / 服务
    Absent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    /// 已有控制台
    Keep,
    /// 附着父控制台并重绑标准句柄
    Rebind,
    /// 静默
    Skip,
}

/// 判定并附着控制台。
pub(super) fn detect() -> Caps {
    let stdio = probe();
    apply(stdio, plan(stdio))
}

/// 新建一个控制台窗口并绑定标准输出；失败时保持静默。
pub(super) fn allocate() -> Caps {
    use windows_sys::Win32::System::Console::AllocConsole;

    // SAFETY: 仅在尚无控制台时调用，不涉及其他进程
    if unsafe { AllocConsole() } == 0 {
        return Caps::SILENT;
    }
    enable_vt_stdout();
    Caps {
        output: true,
        ansi: true,
    }
}

/// 判定顺序：已持有控制台优先，重定向不可被附着覆盖，其余一律尝试附着父控制台。
fn plan(stdio: Stdio) -> Action {
    match stdio {
        Stdio::Console => Action::Keep,
        Stdio::Redirected => Action::Skip,
        Stdio::Absent => Action::Rebind,
    }
}

fn apply(stdio: Stdio, action: Action) -> Caps {
    let console = match action {
        Action::Keep => {
            enable_vt_stdout();
            true
        }
        Action::Rebind => rebind_stdout(),
        Action::Skip => false,
    };
    Caps {
        output: console || stdio == Stdio::Redirected,
        ansi: console,
    }
}

fn probe() -> Stdio {
    use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType};
    use windows_sys::Win32::System::Console::{GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE};

    unsafe {
        let stdout = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(stdout, &mut mode) != 0 {
            return Stdio::Console;
        }
        if matches!(GetFileType(stdout), FILE_TYPE_DISK | FILE_TYPE_PIPE) {
            return Stdio::Redirected;
        }
        Stdio::Absent
    }
}

/// `CONOUT$` 的 `File` 必须活到进程结束，如被 drop，绑上去的句柄立即失效。
static CONOUT: LazyLock<Option<std::fs::File>> =
    LazyLock::new(|| std::fs::OpenOptions::new().read(true).write(true).open("CONOUT$").ok());

fn conout() -> Option<&'static std::fs::File> {
    CONOUT.as_ref()
}

/// 把新打开的控制台句柄接到 `stdout` / `stderr` 上。
///
/// GUI 子系统进程创建时不会自动挂载父控制台，必须先 `AttachConsole`；未附着时
/// `CONOUT$` 打不开，重绑与随后的所有 `println!` 就一起失效。
///
/// Rust 的 `std::io::stdout()` 每次写入都重新 `GetStdHandle`，所以 `SetStdHandle` 对
/// `println!`、`eprintln!` 与 `tracing` 同时生效，无需重开 CRT 的 `stdout`。
fn rebind_stdout() -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
    };

    // 只有 `(Stdio::Absent, Action::Rebind)` 才走到这里，故不存在重复附着
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
        return false;
    }
    let Some(file) = conout() else {
        return false;
    };
    let handle = file.as_raw_handle() as HANDLE;
    if unsafe { SetStdHandle(STD_OUTPUT_HANDLE, handle) } == 0 {
        return false;
    }
    unsafe { SetStdHandle(STD_ERROR_HANDLE, handle) };
    enable_vt(handle);
    true
}

fn enable_vt_stdout() {
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
    enable_vt(unsafe { GetStdHandle(STD_OUTPUT_HANDLE) });
}

/// 打开虚拟终端序列处理；旧 conhost 不支持时静默降级。
fn enable_vt(handle: HANDLE) {
    use windows_sys::Win32::System::Console::{ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, SetConsoleMode};

    let mut mode = 0;
    if unsafe { GetConsoleMode(handle, &mut mode) } != 0 {
        unsafe { SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 已持有控制台时永不重新附着。
    #[test]
    fn existing_console_is_kept() {
        assert_eq!(plan(Stdio::Console), Action::Keep);
    }

    /// 重定向优先于附着：否则 `updater -v > a.txt` 会被抢回屏幕。
    #[test]
    fn redirect_is_never_overridden() {
        assert_eq!(plan(Stdio::Redirected), Action::Skip);
    }

    /// 没有控制台时总是尝试附着父控制台（终端启动则附着成功，双击则静默）。
    #[test]
    fn absent_always_tries_attach() {
        assert_eq!(plan(Stdio::Absent), Action::Rebind);
    }
}
