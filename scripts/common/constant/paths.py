#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
项目内路径常量

命名：`*_DIR` 目录、`*_PATH` 单个文件、`*_FILES` 一组文件。
"""

from pathlib import Path

CURRENT = Path(__file__).resolve()

# 根目录标记文件
_ROOT_MARKER = "pyproject.toml"


class PathNotRightError(Exception):
    """项目根目录定位失败"""


def _find_project_base_dir(start: Path) -> Path:
    for parent in start.parents:
        if (parent / _ROOT_MARKER).is_file():
            return parent
    raise PathNotRightError(f"未能从 {str(start)!r} 向上找到含 {_ROOT_MARKER!r} "
                            f"的项目根目录，脚本必须位于仓库内运行")


PROJECT_BASE_DIR = _find_project_base_dir(CURRENT)

# 顶层目录
SCRIPTS_DIR = PROJECT_BASE_DIR / "scripts"
RESOURCES_DIR = PROJECT_BASE_DIR / "resources"
DOCS_DIR = PROJECT_BASE_DIR / "docs"
WORKFLOW_DIR = PROJECT_BASE_DIR / ".github/workflows"
RELEASE_DIR = PROJECT_BASE_DIR / "release"
ASSETS_DIR = PROJECT_BASE_DIR / "assets"
DEVELOP_DATA_DIR = PROJECT_BASE_DIR / "data"

# 仓库根的四篇文档
README_PATH = PROJECT_BASE_DIR / "README.md"
LICENSE_PATH = PROJECT_BASE_DIR / "LICENSE"
CHANGELOG_PATH = PROJECT_BASE_DIR / "CHANGELOG.md"
RELEASE_NOTES_PATH = PROJECT_BASE_DIR / "RELEASE_NOTES.md"

# 构建生成
BUILD_INFO_PATH = RESOURCES_DIR / "gen" / "build_info.json"
