"""版本号处理：规范化、校验、预发布等级判定。

纯函数，无副作用、无环境嗅探；从 CI 环境读版本号在 :mod:`common.ci`。
"""

from __future__ import annotations

import re

# 语义化版本：主版本.次版本.补丁版本(-预发布标识)?(+构建元数据)?
VERSION_PATTERN = re.compile(
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
    r"(?:-([0-9A-Za-z.-]+))?"
    r"(?:\+([0-9A-Za-z.-]+))?$"
)

# 预发布等级：值越大越接近正式版；draft 专供 Actions 上的快速测试
PRERELEASE_LEVELS = {"alpha": 0, "beta": 1, "rc": 2, "stable": 3, "draft": 99}


class VersionError(Exception):
    """版本号相关错误的基类。"""


class InvalidVersionError(VersionError):
    """版本号格式非法。"""


class PrereleaseDisallowedError(VersionError):
    """预发布等级低于允许的下限。"""


class VersionNotFoundError(VersionError):
    """无法获取版本号（多见于 CI 环境变量缺失）。"""


def normalize(raw: str) -> str:
    """去掉前导 ``v``，其余原样保留。

    >>> normalize("v0.1.0")
    '0.1.0'
    """
    version = raw.strip()
    return version[1:] if version.startswith("v") else version


def parse(version: str) -> tuple[int, int, int, str | None, str | None]:
    """解析为 ``(major, minor, patch, prerelease, build)``，后两项可能为 None。"""
    match = VERSION_PATTERN.fullmatch(normalize(version))
    if match is None:
        raise InvalidVersionError(f"无法解析版本号: {version!r}")
    major, minor, patch, prerelease, build = match.groups()
    return int(major), int(minor), int(patch), prerelease, build


def prerelease_level(version: str) -> int:
    """预发布等级：alpha=0, beta=1, rc=2, stable=3, draft=99。

    预发布标识取点分隔的第一段，按前缀匹配（不区分大小写）；未知标识保守视为 alpha。
    """
    _, _, _, prerelease, _ = parse(version)
    if prerelease is None:
        return PRERELEASE_LEVELS["stable"]
    first = prerelease.split(".")[0].lower()
    for key in ("alpha", "beta", "rc"):
        if first.startswith(key):
            return PRERELEASE_LEVELS[key]
    return PRERELEASE_LEVELS["alpha"]


def validate(version: str, min_level: str | None = None) -> str:
    """校验版本号格式，返回规范化后的版本号。

    Args:
        version: 待校验的版本号，可带前导 ``v``。
        min_level: 允许的最低预发布等级 ``alpha`` / ``beta`` / ``rc`` / ``stable``；
            None 表示不限制（本地开发）。CI 发布传 ``rc``，即禁止 alpha/beta。
    """
    cleaned = normalize(version)
    if VERSION_PATTERN.fullmatch(cleaned) is None:
        raise InvalidVersionError(f"非法版本号: {version!r}，应符合语义化版本规范，例如 0.1.0 或 0.1.0-rc.1")

    if min_level is not None:
        if min_level not in PRERELEASE_LEVELS:
            raise ValueError(f"min_level 必须是 {sorted(PRERELEASE_LEVELS)} 之一，得到 {min_level!r}")
        if prerelease_level(cleaned) < PRERELEASE_LEVELS[min_level]:
            raise PrereleaseDisallowedError(
                f"版本号 {version!r} 低于允许的预发布等级 {min_level!r}（等级序: alpha < beta < rc < stable < draft）"
            )
    return cleaned


def is_prerelease(version: str) -> bool:
    """是否为预发布版本（带 alpha / beta / rc 等标识）。"""
    _, _, _, prerelease, _ = parse(version)
    return prerelease is not None
