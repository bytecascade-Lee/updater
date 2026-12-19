#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
cargo 命令封装
"""

from cli.tool import Timeout, Tool
from common.constant.paths import PROJECT_BASE_DIR
from common.entity.target import Target

CLIPPY_ALL_TARGETS = "--all-targets"
CLIPPY_DENY = "clippy::all"


class CargoError(Exception):
    """cargo 调用失败"""


# 默认不捕获，输出直接进控制台
TOOL = Tool(
    "cargo",
    CargoError,
    cwd=PROJECT_BASE_DIR,
    timeout=Timeout.NORMAL,
    capture=False,
    hint="请安装 Rust 工具链并加入 PATH：https://rustup.rs/",
)


def lock() -> None:
    """刷新工作区成员在 Cargo.lock 里的版本：`cargo update --workspace --offline`"""
    args = ["update", "--workspace", "--offline"]
    _ = TOOL.run(args)


def fetch() -> None:
    """下载 Cargo 依赖：`cargo fetch --locked`"""
    args = ["fetch", "--locked"]
    _ = TOOL.run(args, timeout=Timeout.NETWORK)


def build(target: Target) -> None:
    """构建 release 二进制：`cargo build --release --locked --target <triple>`"""
    args = ["build", "--release", "--locked", "--target", target.triple]
    _ = TOOL.run(args, timeout=Timeout.EXTENDED)


def test(target: Target) -> int:
    """运行测试：`cargo test --locked --target <triple>`，返回退出码"""
    args = ["test", "--locked", "--target", target.triple]
    return TOOL.run(args, timeout=Timeout.EXTENDED).returncode


def lint(target: Target) -> None:
    """
    执行 lint：`cargo clippy --locked --target <triple> --all-targets -- -D clippy::all`

    :raise CargoError: clippy 组件缺失时给出安装提示
    """
    args = ["clippy", "--locked", "--target", target.triple, CLIPPY_ALL_TARGETS, "--", "-D", CLIPPY_DENY]
    try:
        _ = TOOL.run(args, timeout=Timeout.EXTENDED)
    except CargoError as error:
        if "no such command" in str(error) or "not installed" in str(error):
            raise CargoError("未找到 'cargo-clippy'，请执行 'rustup component add clippy' 安装") from error
        raise


def format(*, check: bool = False) -> None:
    """格式化：`cargo fmt [--check]`；check=True 时只检查不写文件"""
    args = ["fmt", *(["--check"] if check else [])]
    _ = TOOL.run(args)
