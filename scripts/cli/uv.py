"""开发工具（ruff / basedpyright）的执行入口。

优先用 PATH 上已安装的可执行文件——``uv run python scripts/xxx.py`` 会把项目 venv 的
Scripts 目录加进 PATH；只有在干净环境（例如直接 ``python scripts/check.py``）里找不到时，
才回退到 ``uv run <tool>``，由 uv 按 pyproject 的 dev 依赖临时装好再跑。
"""

from __future__ import annotations

import shutil
import subprocess
from collections.abc import Sequence
from pathlib import Path

from cli import _process


def tool_argv(tool: str, args: Sequence[str]) -> list[str]:
    """返回调用工具命令的 argv：PATH 上有就直接用，否则走 uv run。"""
    if shutil.which(tool):
        return [tool, *args]
    return ["uv", "run", tool, *args]


def run_tool(tool: str, args: Sequence[str], *, cwd: Path | None = None) -> subprocess.CompletedProcess[str]:
    """执行工具并捕获输出。"""
    return _process.run(tool_argv(tool, args), cwd=cwd)


def stream_tool(tool: str, args: Sequence[str], *, cwd: Path | None = None) -> None:
    """执行工具并把输出直通终端。"""
    _process.stream(tool_argv(tool, args), cwd=cwd)
