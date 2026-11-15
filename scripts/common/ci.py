"""GitHub Actions 环境变量的读取与发布版本号解析。

只在 CI 里成立的环境变量集中在此，避免散落到各入口。本地运行时不涉及这些路径。
"""

from __future__ import annotations

import os

from common import constant, version


def is_ci() -> bool:
    """是否运行在 GitHub Actions 中。"""
    return os.environ.get("GITHUB_ACTIONS") == "true"


def is_dispatch() -> bool:
    """是否由 workflow_dispatch 手动触发（此时 version 走 inputs.version）。"""
    return os.environ.get("GITHUB_EVENT_NAME") == "workflow_dispatch"


def repository() -> str:
    """GitHub 仓库（``owner/repo``）；非 CI 环境可为空。"""
    return os.environ.get("GITHUB_REPOSITORY", "")


def sha() -> str:
    """触发本次运行的提交 SHA（手动触发时作为 Release 的 target）。"""
    return os.environ.get("GITHUB_SHA", "")


def draft() -> bool:
    """是否发布为草稿。"""
    return os.environ.get("DRAFT_RELEASE") == "true"


def cnb_repo() -> str:
    """CNB 仓库路径，未配置时用默认值。"""
    return os.environ.get("CNB_REPO", constant.CNB_REPO_DEFAULT)


def release_version(min_level: str = "rc") -> str:
    """从 CI 环境取发布版本号并按 ``min_level`` 校验（发布默认放行 rc 及以上）。

    手动触发读 ``INPUT_VERSION``；tag 触发读 ``GITHUB_REF_NAME``（形如 ``v0.3.0``）。
    """
    raw = os.environ.get("INPUT_VERSION") if is_dispatch() else os.environ.get("GITHUB_REF_NAME")
    if not raw:
        raise version.VersionNotFoundError(
            "无法从 CI 环境获取版本号：请检查 INPUT_VERSION（手动触发）或 GITHUB_REF_NAME（tag 触发）"
        )
    return version.validate(raw, min_level=min_level)
