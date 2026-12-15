//! 控制台通道：进程内判定一次，之后只提供只读能力。
//!
//! Windows 的 release 以 GUI 子系统构建，系统不会为进程连接控制台。即使从终端启动，
//! `stdout` 也是无效句柄，写入被静默丢弃。所以能否输出、能否上色必须在进程最早期判定。
//!
//! 判定顺序是契约：已持有控制台 -> 重定向 -> `AttachConsole`；重定向必须先于附着，
//! 否则 `updater -v > a.txt` 无效。

mod platform;

use std::sync::OnceLock;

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

static CAPS: OnceLock<Caps> = OnceLock::new();

/// 判定输出通道，必要时附着父控制台，必须早于任何输出
pub fn init() -> Caps {
    *CAPS.get_or_init(platform::detect)
}

/// 已判定的能力，尚未 [`init`] 时按「无输出通道」处理
pub fn caps() -> Caps {
    CAPS.get().copied().unwrap_or(Caps::SILENT)
}
