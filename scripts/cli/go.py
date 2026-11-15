#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
Go 工具链封装：build / lint / test / format
"""

import os
from collections.abc import Mapping, Sequence
from pathlib import Path

from cli.tool import Timeout, Tool
from common.constant.paths import PROJECT_BASE_DIR


class GoError(Exception):
    """go 命令操作失败"""


TOOL = Tool(
    "go",
    GoError,
    cwd=PROJECT_BASE_DIR,
    timeout=Timeout.NORMAL,
    hint="请安装 Go 并加入 PATH：https://golang.org/dl",
)


def _env(extra: Mapping[str, str]) -> dict[str, str]:
    env = dict(os.environ)
    env.update(extra)
    return env


def build(*, package: str, output: Path, ldflags: str, goos: str, goarch: str, cwd: Path) -> None:
    """交叉编译单个目标到 output"""
    output.parent.mkdir(parents=True, exist_ok=True)
    args = ["build", "-ldflags", ldflags, "-o", str(output), package]
    TOOL.run(
        args,
        cwd=cwd,
        env=_env({"GOOS": goos, "GOARCH": goarch, "CGO_ENABLED": "0"}),
    )


def lint(*, cwd: Path | None = None) -> None:
    """执行 go vet 进行静态分析"""
    args = ["vet"]
    TOOL.run(args, cwd=cwd)


def test(*, cwd: Path, packages: Sequence[str] = ("./...",), extra_args: Sequence[str] = ()) -> None:
    """go test，输出直通终端（测试失败时保留完整输出）。"""
    args = ["test", *extra_args, *packages]
    TOOL.run(args, cwd=cwd)


def format(*, check: bool = False, cwd: Path | None = None) -> None:
    """返回格式不符合 gofmt 的文件列表"""
    args = ["gofmt", *(["-w"] if not check else [])]
    if check:
        result = TOOL.text(args, cwd=cwd)
        files = [line for line in result.splitlines() if line.strip()]
        if len(files) > 0:
            raise GoError(f"以下文件不符合格式：{files}")
