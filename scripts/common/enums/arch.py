#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
目标 CPU 架构枚举
"""

from __future__ import annotations

import platform
from enum import StrEnum

_ALIASES = {
    "x64": "x86_64",
    "x86-64": "x86_64",
    "x86_64": "x86_64",
    "amd64": "x86_64",
    "arm64": "arm64",
    "aarch64": "arm64",
}


class ArchTypeError(Exception):
    """arch 无法解析：未识别的CPU 架构类型"""


class Arch(StrEnum):
    """产物目标架构。"""

    X86_64 = "x86_64"
    ARM64 = "arm64"

    @property
    def goarch(self) -> str:
        """对应的 GOARCH 取值。"""
        return "amd64" if self is Arch.X86_64 else "arm64"

    @classmethod
    def parse(cls, raw: str) -> "Arch | None":
        token = raw.strip().lower()
        if token in {"x86_64", "x64", "amd64"}:
            return cls.X86_64
        if token in {"arm64", "aarch64"}:
            return cls.ARM64
        return None

    @classmethod
    def current(cls) -> "Arch":
        """本机 CPU 架构"""
        machine = platform.machine()
        arch = cls.parse(machine)
        if arch is None:
            raise ArchTypeError(f"无法识别的 CPU 架构: platform.machine()={machine!r}")
        return arch
