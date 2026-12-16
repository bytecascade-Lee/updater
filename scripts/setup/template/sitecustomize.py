#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
将 <项目根>/scripts 注入 sys.path，使 scripts 下更深层子目录中的脚本也能
import 到 scripts/ 下的同级包/模块。

本文件是模板，必须复制到 Python 启动时能 import ``sitecustomize`` 的位置，
``uv run ./scripts/setup.py`` 会自动完成此任务。CI 中使用等价方式：
``PYTHONPATH=${{ github.workspace }}/scripts``。
"""

import sys
from pathlib import Path


def _find_scripts_dir():
    """从本文件所在位置向上查找最近的 pyproject.toml，其父目录视为项目根"""
    here = Path(__file__).resolve()

    for parent in here.parents:
        pyproject = parent / "pyproject.toml"

        if pyproject.is_file():
            candidate = parent / "scripts"

            if candidate.is_dir():
                return candidate

            return None

    return None


_SCRIPTS_DIR = _find_scripts_dir()

if _SCRIPTS_DIR is not None:
    _scripts_dir_str = str(_SCRIPTS_DIR)

    if _scripts_dir_str not in sys.path:
        sys.path.insert(0, _scripts_dir_str)
