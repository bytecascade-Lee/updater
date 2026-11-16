#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
代码生成包的统一入口
"""

from types import ModuleType

from common.logger import info

from . import build_info


class CodegenError(Exception):
    """代码生成阶段失败"""


# 顺序即执行顺序
GENERATORS: tuple[ModuleType, ...] = (build_info,)


def generate_all() -> None:
    """串行执行全部生成器，任一失败立即中止"""
    for module in GENERATORS:
        name = module.__name__.removeprefix("codegen.")
        info(f"代码生成: {name}")
        try:
            module.generate()
        except Exception as error:
            raise CodegenError(f"生成 {name} 失败: {error}") from error
    info("代码生成完成")

