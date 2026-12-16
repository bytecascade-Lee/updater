use serde::{Deserialize, Serialize};
use std::fmt;

#[cfg(target_os = "windows")]
pub const CURRENT_OS: OS = OS::Windows;
#[cfg(not(target_os = "windows"))]
compile_error!("updater 仅支持 Windows");

#[cfg(target_arch = "x86_64")]
pub const CURRENT_ARCH: Arch = Arch::X86_64;
#[cfg(target_arch = "aarch64")]
pub const CURRENT_ARCH: Arch = Arch::Arm64;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
compile_error!("updater 仅支持 x86_64 与 aarch64");

// `MacOS` 是平台名固定拼法，不因为以枚举名 `OS` 结尾就改名
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OS {
    Windows,
    MacOS,
    Linux,
}

impl fmt::Display for OS {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            OS::Windows => "Windows",
            OS::MacOS => "MacOS",
            OS::Linux => "Linux",
        };
        write!(f, "{s}")
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    X86_64,
    Arm64,
}

impl fmt::Display for Arch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Arch::X86_64 => "X86_64",
            Arch::Arm64 => "Arm64",
        };
        write!(f, "{s}")
    }
}
