"""目标操作系统枚举。"""

from __future__ import annotations

import sys
from enum import StrEnum

# 常见写法 → 规范值（值同时用于产物名与更新清单里的平台段，不能随意改）
_ALIASES = {
    "win": "windows",
    "win32": "windows",
    "windows": "windows",
    "mac": "darwin",
    "macos": "darwin",
    "osx": "darwin",
    "darwin": "darwin",
    "linux": "linux",
}


class OS(StrEnum):
    """产物目标操作系统。"""

    WINDOWS = "windows"
    MACOS = "darwin"
    LINUX = "linux"

    @classmethod
    def current(cls) -> OS:
        """当前宿主操作系统；无法识别时抛 ValueError。"""
        if sys.platform == "win32":
            return cls.WINDOWS
        if sys.platform == "darwin":
            return cls.MACOS
        if sys.platform.startswith("linux"):
            return cls.LINUX
        raise ValueError(f"无法识别的宿主操作系统: {sys.platform}")

    @classmethod
    def parse(cls, raw: str) -> OS:
        """解析用户输入的操作系统名（大小写不敏感，支持 win / macos / osx 等常见写法）。"""
        key = raw.strip().lower()
        if key not in _ALIASES:
            raise ValueError(f"未知的操作系统: {raw!r}，可选: {', '.join(sorted(set(_ALIASES.values())))}")
        return cls(_ALIASES[key])
