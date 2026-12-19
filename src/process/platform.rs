//! 进程辅助的平台实现

#[cfg(target_os = "windows")]
mod windows;

#[cfg(not(target_os = "windows"))]
compile_error!("updater 仅支持 Windows");

#[cfg(target_os = "windows")]
pub use windows::{exists, kill, suppress_console_window};
