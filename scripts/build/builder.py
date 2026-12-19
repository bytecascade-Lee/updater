#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
cargo release 构建
"""

from cli import cargo
from common.entity.target import Target
from common.logger import info


class BuildError(Exception):
    """构建失败"""


def build(target: Target) -> None:
    """执行 cargo release 构建指定目标"""
    info(f"cargo build --release --locked --target {target.triple}")
    cargo.build(target)
