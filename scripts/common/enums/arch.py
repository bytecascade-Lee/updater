"""目标架构枚举。"""

from __future__ import annotations

import platform
from enum import StrEnum

# 常见写法 → 规范值。规范值是产物名里的架构段（updater-<ver>-windows-x86_64.exe），
# 与 Go 的 GOARCH 不是一回事，映射见 Arch.goarch。
_ALIASES = {
    "x64": "x86_64",
    "x86-64": "x86_64",
    "x86_64": "x86_64",
    "amd64": "x86_64",
    "arm64": "arm64",
    "aarch64": "arm64",
}


class Arch(StrEnum):
    """产物目标架构。"""

    X86_64 = "x86_64"
    ARM64 = "arm64"

    @property
    def goarch(self) -> str:
        """对应的 GOARCH 取值。"""
        return "amd64" if self is Arch.X86_64 else "arm64"

    @classmethod
    def current(cls) -> Arch:
        """当前宿主架构；无法识别时按 x86_64 处理。"""
        machine = platform.machine().lower()
        if machine in {"aarch64", "arm64"}:
            return cls.ARM64
        return cls.X86_64

    @classmethod
    def parse(cls, raw: str) -> Arch:
        """解析用户输入的架构名（x64 / amd64 / aarch64 等别名一并接受）。"""
        key = raw.strip().lower()
        if key not in _ALIASES:
            raise ValueError(f"未知的架构: {raw!r}，可选: {', '.join(sorted(set(_ALIASES.values())))} 及其常见别名")
        return cls(_ALIASES[key])
