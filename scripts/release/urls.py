#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
更新源链接构造：源 + 版本 -> URL
"""

from common.constant.repo import CNB_REPO, GITHUB_REPO
from common.constant.updater import DEVELOP_BASE
from common.entity.version import Version
from common.enums.source import Source


def base(source: Source) -> str:
    """源的仓库基址（资产直链的公共前缀）"""
    match source:
        case Source.GITHUB:
            return f"https://github.com/{GITHUB_REPO}"
        case Source.CNB:
            return f"https://cnb.cool/{CNB_REPO}/-"
        case Source.DEVELOP:
            return DEVELOP_BASE


def asset_url(source: Source, version: Version, file_name: str) -> str:
    """产物直链：<base>/releases/download/v<ver>/<name>"""
    return f"{base(source)}/releases/download/v{version}/{file_name}"
