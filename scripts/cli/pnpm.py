#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
pnpm 命令封装
"""

from cli.tool import Timeout, Tool
from common.constant.paths import PROJECT_BASE_DIR


class PnpmError(Exception):
    """pnpm 命令无法启动或执行失败"""


TOOL = Tool(
    "pnpm",
    PnpmError,
    cwd=PROJECT_BASE_DIR,
    timeout=Timeout.NORMAL,
    hint="请安装 pnpm 并加入 PATH：https://pnpm.io/installation",
)


def install() -> None:
    """按 lockfile 安装项目工具依赖（tauri-cli）"""
    _ = TOOL.run(["install", "--frozen-lockfile"], timeout=Timeout.EXTENDED, capture=False)
