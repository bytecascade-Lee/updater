#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
cargo 命令封装
"""

from cli.tool import Timeout, Tool
from common.constant.paths import PROJECT_BASE_DIR
from common.entity.target import Target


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
