//! 控制台判定与附着的平台实现

#[cfg(target_os = "windows")]
mod windows;

#[cfg(not(target_os = "windows"))]
compile_error!("updater 仅支持 Windows");

use super::Caps;

/// 判定并附着控制台
#[cfg(target_os = "windows")]
pub(super) fn detect() -> Caps {
    windows::detect()
}

/// 新建控制台窗口
#[cfg(target_os = "windows")]
pub(super) fn allocate() -> Caps {
    windows::allocate()
}
