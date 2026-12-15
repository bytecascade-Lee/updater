//! 命令行参数解析
//!
//! 1. 命令互斥。同时给出两个命令记作用法错误，不猜调用方的意图。
//! 2. `--json` 是修饰符。它只改变输出格式，不能单独成立。
//! 3. `--help` 优先。与其它命令同时出现时直接生效，不判冲突——用户要的是帮助。
//! 4. `--` 之后不再当作选项，后续项按配置文件路径处理。

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

/// CLI 命令
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    BuildInfo,
}

impl Command {
    /// 命令总数
    ///
    /// 新增变体时先加进 [`SPECS`]，此常量需与 `SPECS` 长度保持一致
    #[cfg(test)]
    const COUNT: usize = 3;

    /// 从命令行标志识别命令；不是命令返回 `None`
    fn from_flag(flag: &str) -> Option<Self> {
        SPECS
            .iter()
            .find(|spec| spec.long == flag || spec.short == Some(flag))
            .map(|spec| spec.command)
    }

    /// 命令在帮助与错误信息中的规范写法
    pub fn flag(self) -> &'static str {
        SPECS
            .iter()
            .find(|spec| spec.command == self)
            .map(|spec| spec.long)
            .expect("每个命令都必须在 SPECS 里")
    }
}

/// 命令的展示信息
///
/// [`SPECS`] 既是解析表，也是帮助文本的唯一来源：新增命令只需在这里加一条。
pub struct CommandSpec {
    pub command: Command,
    pub long: &'static str,
    pub short: Option<&'static str>,
    pub summary: &'static str,
}

/// 全部命令；顺序即帮助文本里的顺序
pub const SPECS: &[CommandSpec] = &[
    CommandSpec {
        command: Command::Help,
        long: "--help",
        short: Some("-h"),
        summary: "显示用法、命令与选项",
    },
    CommandSpec {
        command: Command::Version,
        long: "--version",
        short: Some("-v"),
        summary: "显示版本号",
    },
    CommandSpec {
        command: Command::BuildInfo,
        long: "--build-info",
        short: None,
        summary: "显示构建信息：版本、提交、构建时间与目标平台",
    },
];

/// 输出格式
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// 人类可读（单值命令输出裸值；多字段命令输出对齐的 `key: value`）
    Human,
    /// 单个 JSON 对象
    Json,
}

/// 一次解析的结果
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation {
    /// 命中 CLI 命令：打印后退出
    Command { command: Command, format: Format },
    /// 带配置文件路径：执行更新流程
    Run { config: PathBuf },
}

/// 用法错误（调用方负责 `exit(1)`）
#[derive(Debug, PartialEq, Eq)]
pub enum UsageError {
    /// 未知的 `-` 开头参数
    Unknown(String),
    /// 同时指定了两个命令
    Conflict(Command, Command),
    /// 只给了 `--json`，没有命令
    MissingCommand,
    /// 缺少 `<config.json>` 配置文件路径
    MissingConfig,
    /// 出现多个配置文件路径
    DuplicateConfig,
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(arg) => write!(f, "无法识别的参数 {arg}"),
            Self::Conflict(first, second) => {
                write!(f, "命令互斥：{} 与 {} 不能同时使用", first.flag(), second.flag())
            }
            Self::MissingCommand => write!(f, "--json 缺少要修饰的命令"),
            Self::MissingConfig => write!(f, "缺少 <config.json> 配置文件路径"),
            Self::DuplicateConfig => write!(f, "只能指定一个 <config.json> 配置文件路径"),
        }
    }
}

/// 解析参数
///
/// `std::env::args()` 遇到非 UTF-8 参数会触发 panic，因此使用 `OsString`
///
/// `args` 不含程序名，调用方需自行跳过。
pub fn parse<I>(args: I) -> Result<Invocation, UsageError>
where
    I: IntoIterator<Item = OsString>,
{
    let mut command: Option<Command> = None;
    let mut format = Format::Human;
    let mut config: Option<PathBuf> = None;
    let mut duplicate = false;
    let mut passthrough = false;

    for arg in args {
        if passthrough {
            take_positional(&mut config, &mut duplicate, arg);
            continue;
        }
        let Some(text) = arg.to_str() else {
            take_positional(&mut config, &mut duplicate, arg);
            continue;
        };
        if text == "--" {
            passthrough = true;
            continue;
        }
        if text == "--json" {
            format = Format::Json;
            continue;
        }
        if let Some(parsed) = Command::from_flag(text) {
            // 帮助优先
            if parsed == Command::Help {
                return Ok(Invocation::Command {
                    command: parsed,
                    format,
                });
            }
            if let Some(previous) = command {
                return Err(UsageError::Conflict(previous, parsed));
            }
            command = Some(parsed);
            continue;
        }
        if text.starts_with('-') {
            return Err(UsageError::Unknown(text.to_owned()));
        }
        take_positional(&mut config, &mut duplicate, arg);
    }

    match command {
        Some(command) => Ok(Invocation::Command { command, format }),
        None if format == Format::Json => Err(UsageError::MissingCommand),
        None if duplicate => Err(UsageError::DuplicateConfig),
        None => match config {
            Some(config) => Ok(Invocation::Run { config }),
            None => Err(UsageError::MissingConfig),
        },
    }
}

fn take_positional(config: &mut Option<PathBuf>, duplicate: &mut bool, arg: OsString) {
    if config.is_none() {
        *config = Some(PathBuf::from(arg));
    } else {
        *duplicate = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_str(args: &[&str]) -> Result<Invocation, UsageError> {
        parse(args.iter().map(OsString::from))
    }

    fn command(command: Command, format: Format) -> Invocation {
        Invocation::Command { command, format }
    }

    fn run(config: &str) -> Invocation {
        Invocation::Run {
            config: PathBuf::from(config),
        }
    }

    #[test]
    fn every_command_has_exactly_one_spec() {
        assert_eq!(SPECS.len(), Command::COUNT, "新增命令必须同时加进 SPECS 与 COUNT");
        for spec in SPECS {
            assert_eq!(
                SPECS.iter().filter(|other| other.command == spec.command).count(),
                1
            );
        }
    }

    #[test]
    fn no_args_is_missing_config() {
        assert_eq!(parse_str(&[]), Err(UsageError::MissingConfig));
    }

    #[test]
    fn positional_arg_is_config_path() {
        assert_eq!(parse_str(&["config.json"]), Ok(run("config.json")));
        assert_eq!(
            parse_str(&["C:\\logs\\config.json"]),
            Ok(run("C:\\logs\\config.json"))
        );
    }

    #[test]
    fn duplicate_config_paths_are_rejected() {
        assert_eq!(
            parse_str(&["a.json", "b.json"]),
            Err(UsageError::DuplicateConfig)
        );
    }

    #[test]
    fn recognizes_single_command() {
        assert_eq!(parse_str(&["-v"]), Ok(command(Command::Version, Format::Human)));
        assert_eq!(
            parse_str(&["--version"]),
            Ok(command(Command::Version, Format::Human))
        );
        assert_eq!(
            parse_str(&["--build-info"]),
            Ok(command(Command::BuildInfo, Format::Human))
        );
    }

    #[test]
    fn json_is_a_modifier_in_any_position() {
        assert_eq!(
            parse_str(&["--json", "--build-info"]),
            Ok(command(Command::BuildInfo, Format::Json))
        );
        assert_eq!(
            parse_str(&["--build-info", "--json"]),
            Ok(command(Command::BuildInfo, Format::Json))
        );
        assert_eq!(
            parse_str(&["--json", "--version", "--json"]),
            Ok(command(Command::Version, Format::Json))
        );
    }

    #[test]
    fn conflicting_commands_are_rejected() {
        assert_eq!(
            parse_str(&["--version", "--build-info"]),
            Err(UsageError::Conflict(Command::Version, Command::BuildInfo))
        );
    }

    #[test]
    fn unknown_flags_are_rejected() {
        assert_eq!(
            parse_str(&["--versionn"]),
            Err(UsageError::Unknown("--versionn".into()))
        );
        assert_eq!(parse_str(&["-x"]), Err(UsageError::Unknown("-x".into())));
    }

    #[test]
    fn json_alone_is_usage_error() {
        assert_eq!(parse_str(&["--json"]), Err(UsageError::MissingCommand));
        assert_eq!(
            parse_str(&["config.json", "--json"]),
            Err(UsageError::MissingCommand)
        );
    }

    #[test]
    fn help_wins_over_other_commands() {
        assert_eq!(
            parse_str(&["-v", "--help"]),
            Ok(command(Command::Help, Format::Human))
        );
        assert_eq!(
            parse_str(&["-h", "--nonsense"]),
            Ok(command(Command::Help, Format::Human))
        );
    }

    /// `--` 之后不再当作选项
    #[test]
    fn double_dash_switches_to_positional() {
        assert_eq!(parse_str(&["--", "-v"]), Ok(run("-v")));
        assert_eq!(parse_str(&["--", "--json"]), Ok(run("--json")));
        assert_eq!(
            parse_str(&["--", "a.json", "b.json"]),
            Err(UsageError::DuplicateConfig)
        );
    }

    /// 命令存在时位置参数不参与判定
    #[test]
    fn positional_args_are_ignored_with_command() {
        assert_eq!(
            parse_str(&["--build-info", "config.json"]),
            Ok(command(Command::BuildInfo, Format::Human))
        );
    }
}
