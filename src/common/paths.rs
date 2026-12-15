//! 路径常量

/// 开发模式根目录
#[cfg(debug_assertions)]
pub const ROOT_PATH: &str = env!("CARGO_MANIFEST_DIR");

/// 开发模式数据目录
#[cfg(debug_assertions)]
pub const DATA_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/data/");

/// 开发模式测试数据目录
#[cfg(debug_assertions)]
pub const TEST_DATA_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/data/tests/");