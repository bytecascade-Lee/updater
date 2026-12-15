//! 进程辅助：存在性探测、强杀与分离启动

mod platform;

pub use platform::{configure_detached, exists, kill};
