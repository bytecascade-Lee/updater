//! 进程辅助：存在性探测、强杀与分离启动

mod platform;

pub use platform::{exists, kill, suppress_console_window};
