//! 控制台通道：进程内判定一次，之后按需新建或只读查询。
//!
//! Windows 的 release 以 GUI 子系统构建，系统不会为进程连接控制台。即使从终端启动，
//! `stdout` 也是无效句柄，写入被静默丢弃。所以能否输出、能否上色必须在进程最早期判定。
//!
//! 判定顺序是契约：已持有控制台 -> 重定向 -> `AttachConsole`；重定向必须先于附着，
//! 否则 `updater -v > a.txt` 无效。配置加载后若仍无输出通道，仅非 headless 运行新建控制台。

mod platform;

use std::sync::Mutex;

/// 判定结果
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    /// 是否存在可用输出通道
    pub output: bool,
    /// 是否启用 ANSI 颜色
    pub ansi: bool,
}

impl Caps {
    /// 没有任何输出通道
    pub const SILENT: Self = Self {
        output: false,
        ansi: false,
    };
}

static CAPS: Mutex<Caps> = Mutex::new(Caps::SILENT);

fn store(caps: Caps) -> Caps {
    *CAPS.lock().unwrap_or_else(|error| error.into_inner()) = caps;
    caps
}

/// 判定输出通道，必要时附着父控制台，必须早于任何输出
pub fn init() -> Caps {
    store(platform::detect())
}

/// 已判定的能力，尚未 [`init`] 时按「无输出通道」处理
pub fn caps() -> Caps {
    *CAPS.lock().unwrap_or_else(|error| error.into_inner())
}

/// 是否需要为当前更新流程新建控制台窗口
///
/// `headless=true` 时即使没有控制台也不新建；`headless=false` 且无输出通道时才新建。
pub fn needs_allocation(headless: bool, caps: Caps) -> bool {
    !headless && !caps.output
}

/// 新建控制台窗口并接上标准输出；失败时保持静默
pub fn allocate() -> Caps {
    store(platform::allocate())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocation_only_for_visible_run_without_output() {
        assert!(needs_allocation(false, Caps::SILENT));
        assert!(!needs_allocation(true, Caps::SILENT));
        assert!(!needs_allocation(
            false,
            Caps {
                output: true,
                ansi: false
            }
        ));
        assert!(!needs_allocation(
            true,
            Caps {
                output: true,
                ansi: true
            }
        ));
    }
}
