#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
操作系统类型

更新器仅支持 Windows（Rust 侧对非 Windows 直接 compile_error）。
"""

from enum import StrEnum


class OSTypeError(Exception):
    """os 无法解析：未识别的操作系统类型"""


class OS(StrEnum):
    """操作系统"""

    WINDOWS = "windows"

    @classmethod
    def parse(cls, raw: str) -> "OS | None":
        if raw.strip().lower() == "windows":
            return cls.WINDOWS
        return None

    @property
    def exe_suffix(self) -> str:
        return ".exe"

    @property
    def label(self) -> str:
        return "Windows"
