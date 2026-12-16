#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
git 远端 URL 归一与规范仓库判定

`git clone` 只是把 URL 原样写进 `.git/config`，所以远端 URL 是「你从哪儿克隆」这个事实，
不是权限；判断是不是本仓库时只看 owner/repo，不解析 host/port。
"""

import re

from common.constant.repo import GITHUB_REPO

_SEGMENT_SEPARATORS = re.compile(r"[/:]")


def normalize(url: str) -> str:
    """去空白、末尾斜杠与 `.git` 后缀；不改大小写（GitHub 侧大小写不敏感，比较处各自 casefold）"""
    text = url.strip().rstrip("/")
    if text.casefold().endswith(".git"):
        text = text[: -len(".git")]
    return text


def owner_repo(url: str) -> str | None:
    """从 URL 里取 `owner/repo`（纯词法切分，只对 GitHub 地址有意义）；段数不足两个返回 None"""
    parts = [part for part in _SEGMENT_SEPARATORS.split(normalize(url)) if part]
    if len(parts) < 2:
        return None
    return f"{parts[-2]}/{parts[-1]}"


def is_github(url: str) -> bool:
    """URL 是否落在 github.com 上（`www.github.com`、带端口、ssh/scp 形式都算）"""
    return "github.com" in normalize(url).casefold()


def is_canonical(url: str) -> bool:
    """URL 是否指向本仓库的 GitHub 规范仓库"""
    return is_github(url) and (owner_repo(url) or "").casefold() == GITHUB_REPO.casefold()
