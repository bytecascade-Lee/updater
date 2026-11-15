"""入口脚本共用：统一错误出口与退出码。

入口只把"可预期错误"（用户输入、环境缺失、外部命令失败）翻译成一行 ERROR；
真正未预期的异常保留 traceback，方便定位。
"""

from __future__ import annotations

from collections.abc import Callable
from typing import NoReturn

from cli._process import ProcessError
from common.logger import log
from common.version import VersionError


class EntryError(RuntimeError):
    """可预期的失败：消息直接面向用户。"""


def fail(message: str) -> NoReturn:
    """以可预期错误结束当前流程（由 :func:`main_guard` 统一转成退出码 1）。"""
    raise EntryError(message)


def main_guard(func: Callable[[], int | None]) -> NoReturn:
    """执行入口主体，把可预期错误翻译成 ERROR 日志 + 退出码 1。"""
    try:
        code = func() or 0
    except (EntryError, ProcessError, VersionError, ValueError, FileNotFoundError) as exc:
        log("ERROR", str(exc))
        raise SystemExit(1) from exc
    raise SystemExit(code)
