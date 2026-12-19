#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
仓库路径常量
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
    raise PathNotRightError(f"未能从 {str(start)!r} 向上找到含 {_ROOT_MARKER!r} 的项目根目录，脚本必须位于仓库内运行")


PROJECT_BASE_DIR = _find_project_base_dir(CURRENT)

# 顶层目录
SCRIPTS_DIR = PROJECT_BASE_DIR / "scripts"
RESOURCES_DIR = PROJECT_BASE_DIR / "resources"
DOCS_DIR = PROJECT_BASE_DIR / "docs"
WORKFLOW_DIR = PROJECT_BASE_DIR / ".github" / "workflows"
RELEASE_DIR = PROJECT_BASE_DIR / "release"
DEVELOP_DATA_DIR = PROJECT_BASE_DIR / "data"
ASSETS_DIR = PROJECT_BASE_DIR / "assets"

# 仓库根文档
README_PATH = PROJECT_BASE_DIR / "README.md"
LICENSE_PATH = PROJECT_BASE_DIR / "LICENSE"
CHANGELOG_PATH = PROJECT_BASE_DIR / "CHANGELOG.md"
RELEASE_NOTES_PATH = PROJECT_BASE_DIR / "RELEASE_NOTES.md"

# 打包时放进压缩包的文件（根层级，不嵌套目录）
RESOURCES_FILES = ("README.md", "LICENSE")

# 版本号所在文件
PYPROJECT_PATH = PROJECT_BASE_DIR / "pyproject.toml"
UV_LOCK_PATH = PROJECT_BASE_DIR / "uv.lock"
CARGO_TOML_PATH = PROJECT_BASE_DIR / "Cargo.toml"
CARGO_LOCK_PATH = PROJECT_BASE_DIR / "Cargo.lock"
PACKAGE_JSON_PATH = PROJECT_BASE_DIR / "package.json"
PNPM_LOCK_PATH = PROJECT_BASE_DIR / "pnpm-lock.yaml"

# 含版本号字段、由脚本按正则改写的文件
VERSION_FILES = (
    PYPROJECT_PATH,
    PACKAGE_JSON_PATH,
    CARGO_TOML_PATH,
)

# 不带独立版本号、但会随版本一并变动的锁文件，由对应工具同步
VERSION_LOCK_FILES = (
    CARGO_LOCK_PATH,
    UV_LOCK_PATH,
)

# 构建前后做「干净检查」与「还原」的全部文件 = 上述并集
VERSION_TRACKED_FILES = VERSION_FILES + VERSION_LOCK_FILES

# 仓库维护的版本索引
VERSIONS_INDEX_SOURCE_PATH = RESOURCES_DIR / "update" / "versions.json"

# 构建期生成物：供 app_info.rs 读取
BUILD_INFO_PATH = RESOURCES_DIR / "gen" / "build" / "build_info.json"

# 虚拟环境与脚本导入钩子
VENV_DIR = PROJECT_BASE_DIR / ".venv"
SITECUSTOMIZE_TEMPLATE_PATH = SCRIPTS_DIR / "setup" / "template" / "sitecustomize.py"

# Node / pnpm 工具依赖（tauri-cli）
NODE_MODULES_DIR = PROJECT_BASE_DIR / "node_modules"
TAURI_BIN_DIR = NODE_MODULES_DIR / ".bin"

# 构建与发布产物
TARGET_DIR = PROJECT_BASE_DIR / "target"
LOCAL_RELEASE_DIR = RELEASE_DIR / "Local"
CI_CD_RELEASE_DIR = RELEASE_DIR / "CI-CD"
