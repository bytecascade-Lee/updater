//! Windows 进程辅助实现

use std::io;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, GetLastError};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    TerminateProcess,
};

/// 进程仍在运行时的退出码（`GetExitCodeProcess` 返回 0x103）
const STILL_ACTIVE: u32 = 259;

/// 判断 `pid` 对应的进程是否仍在运行
///
/// `OpenProcess` 在进程被终止后仍可能成功（对象残留），必须再用退出码判断。
pub fn exists(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: 只查询进程句柄，句柄非空时在返回前关闭
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            // ERROR_INVALID_PARAMETER 表示进程不存在；其余错误（如拒绝访问）视为存在
            return GetLastError() != ERROR_INVALID_PARAMETER;
        }
        let mut exit_code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut exit_code);
        CloseHandle(handle);
        ok != 0 && exit_code == STILL_ACTIVE
    }
}

/// 强制终止 `pid` 对应的进程
pub fn kill(pid: u32) -> io::Result<()> {
    // SAFETY: 只终止目标进程，句柄非空时在返回前关闭
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let ok = TerminateProcess(handle, 1);
        let error = (ok == 0).then(io::Error::last_os_error);
        CloseHandle(handle);
        match error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

/// 禁止为子进程分配新的控制台窗口（对 GUI 程序无影响）
///
/// 不能与 `DETACHED_PROCESS` 同用：两者并用时 `CREATE_NO_WINDOW` 会被系统忽略，
/// 控制台子进程仍会弹出一个新窗口。单独 `CREATE_NO_WINDOW` 即可让控制台子进程
/// 不继承父控制台且不创建窗口。
pub fn suppress_console_window(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_process_exists() {
        assert!(exists(std::process::id()));
    }

    #[test]
    fn zero_pid_does_not_exist() {
        assert!(!exists(0));
    }

    #[test]
    fn killing_missing_process_reports_error() {
        // 0 号进程永远不可能是可终止目标
        assert!(kill(0).is_err());
    }
}
