"""Go 工具链封装：build / vet / test / gofmt。

构建固定 ``CGO_ENABLED=0``：产物是纯 Go 静态二进制，且交叉编译依赖这一点。
"""

from __future__ import annotations

import os
from collections.abc import Mapping, Sequence
from pathlib import Path

from cli import _process


def _env(extra: Mapping[str, str]) -> dict[str, str]:
    env = dict(os.environ)
    env.update(extra)
    return env


def build(*, package: str, output: Path, ldflags: str, goos: str, goarch: str, cwd: Path) -> None:
    """交叉编译单个目标到 output。"""
    output.parent.mkdir(parents=True, exist_ok=True)
    _process.run(
        ["go", "build", "-ldflags", ldflags, "-o", str(output), package],
        cwd=cwd,
        env=_env({"GOOS": goos, "GOARCH": goarch, "CGO_ENABLED": "0"}),
    )


def vet(*, cwd: Path, packages: Sequence[str] = ("./...",)) -> None:
    """go vet，输出直通终端。"""
    _process.stream(["go", "vet", *packages], cwd=cwd)


def test(*, cwd: Path, packages: Sequence[str] = ("./...",), extra_args: Sequence[str] = ()) -> None:
    """go test，输出直通终端（测试失败时保留完整输出）。"""
    _process.stream(["go", "test", *extra_args, *packages], cwd=cwd)


def gofmt_list(paths: Sequence[str], *, cwd: Path) -> list[str]:
    """返回格式不符合 gofmt 的文件列表（相对或绝对，取决于传入的 paths）。"""
    raw = _process.run(["gofmt", "-l", *paths], cwd=cwd).stdout
    return [line for line in raw.splitlines() if line.strip()]


def gofmt_write(paths: Sequence[str], *, cwd: Path) -> None:
    """就地格式化给定文件。"""
    _process.run(["gofmt", "-w", *paths], cwd=cwd)
