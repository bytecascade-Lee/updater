//! 路径常量

/// 开发模式根目录
#[cfg(mode = "dev")]
pub const ROOT_PATH: &str = env!("CARGO_MANIFEST_DIR");

/// 开发模式数据目录
#[cfg(mode = "dev")]
pub const DATA_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/data/");

/// 开发模式测试数据目录
#[cfg(mode = "dev")]
pub const TEST_DATA_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/data/tests/");

/// 构建元数据
pub const BUILD_INFO_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/resources/gen/build/build_info.json");
