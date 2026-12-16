#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
rustc 命令封装
"""

from cli.tool import Timeout, Tool
from common.constant.paths import PROJECT_BASE_DIR


class RustcError(Exception):
    """rustc 调用失败"""


TOOL = Tool(
    "rustc",
    RustcError,
    cwd=PROJECT_BASE_DIR,
    timeout=Timeout.QUERY,
    hint="请安装 Rust 工具链并加入 PATH：https://rustup.rs/",
)
