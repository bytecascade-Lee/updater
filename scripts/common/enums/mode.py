#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
构建 / 发布模式
"""

from enum import StrEnum


class Mode(StrEnum):
    LOCAL = "local"
    CI = "ci"

    @classmethod
    def values(cls) -> tuple[str, ...]:
        return tuple(mode.value for mode in cls)
