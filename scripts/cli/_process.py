"""外部命令的统一执行入口。

所有 CLI 封装（git / gh / cnb / go / uv）都经此执行，保证三件事一致：

- 编码：固定 utf-8 + errors="replace"，Windows 控制台输出中文时不会因 GBK 解码失败；
- 错误：非零退出码统一翻译为 [`ProcessError`]，调用方只处理一种异常；
- 缺失：找不到可执行文件时给出可操作的提示，而不是裸 FileNotFoundError。

本模块不做业务判断，也不解析输出内容。
"""

from __future__ import annotations

import shutil
import subprocess
from collections.abc import Mapping, Sequence
from pathlib import Path

# 外部命令可能输出非 UTF-8 字节；统一 replace，避免解码异常掩盖真实退出码
_ENCODING = "utf-8"
_ERRORS = "replace"


class ProcessError(RuntimeError):
    """外部命令执行失败（非零退出码、找不到可执行文件，或输出不符合预期）。"""

    def __init__(self, argv: Sequence[str], returncode: int, detail: str = "") -> None:
        self.argv = list(argv)
        self.returncode = returncode
        self.detail = detail.strip()
        message = f"{' '.join(self.argv)} 失败（退出码 {returncode}）"
        if self.detail:
            message = f"{message}: {self.detail}"
        super().__init__(message)


def which(tool: str, hint: str = "") -> str:
    """在 PATH 中查找可执行文件；找不到时抛出 ProcessError（退出码 127，与 shell 一致）。"""
    found = shutil.which(tool)
    if found is None:
        message = f"未找到 {tool} 命令"
        if hint:
            message = f"{message}：{hint}"
        raise ProcessError([tool], 127, message)
    return found


def _env(env: Mapping[str, str] | None) -> dict[str, str] | None:
    return dict(env) if env is not None else None


def run(
    argv: Sequence[str],
    *,
    cwd: Path | None = None,
    env: Mapping[str, str] | None = None,
    check: bool = True,
) -> subprocess.CompletedProcess[str]:
    """执行命令并捕获文本输出。check=True 时非零退出码抛出 ProcessError。"""
    try:
        proc = subprocess.run(
            list(argv),
            cwd=cwd,
            env=_env(env),
            capture_output=True,
            text=True,
            encoding=_ENCODING,
            errors=_ERRORS,
            check=False,
        )
    except FileNotFoundError as exc:
        raise ProcessError(argv, 127, str(exc)) from exc
    if check and proc.returncode != 0:
        raise ProcessError(argv, proc.returncode, proc.stderr or proc.stdout)
    return proc


def run_bytes(argv: Sequence[str], *, cwd: Path | None = None) -> bytes:
    """执行命令并捕获原始字节输出（下载二进制时使用）。"""
    try:
        proc = subprocess.run(list(argv), cwd=cwd, capture_output=True, check=False)
    except FileNotFoundError as exc:
        raise ProcessError(argv, 127, str(exc)) from exc
    if proc.returncode != 0:
        raise ProcessError(argv, proc.returncode, proc.stderr.decode(_ENCODING, errors=_ERRORS))
    return proc.stdout


def output(argv: Sequence[str], *, cwd: Path | None = None, env: Mapping[str, str] | None = None) -> str:
    """执行命令并返回去除首尾空白的 stdout。"""
    return run(argv, cwd=cwd, env=env).stdout.strip()


def stream(argv: Sequence[str], *, cwd: Path | None = None, env: Mapping[str, str] | None = None) -> None:
    """执行命令并把输出直通当前终端（编译、测试等长输出场景），非零退出码抛 ProcessError。"""
    try:
        proc = subprocess.run(list(argv), cwd=cwd, env=_env(env), check=False)
    except FileNotFoundError as exc:
        raise ProcessError(argv, 127, str(exc)) from exc
    if proc.returncode != 0:
        raise ProcessError(argv, proc.returncode, "失败详情见上方命令输出")
