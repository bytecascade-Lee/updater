#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
远端拓扑

updater 只有 GitHub 规范仓库一个远端；本模块负责把远端名、长期分支上游收敛到约定状态。
"""

from collections.abc import Mapping
from dataclasses import dataclass

from cli import git
from common.constant.repo import GITHUB_REPO, LONG_LIVED_BRANCHES, REMOTE
from common.logger import info, success, warning
from common.remote import is_canonical, is_github

from .errors import EnvError
from .expectation import Expectation

PUSH_DEFAULT = "remote.pushDefault"


@dataclass(frozen=True)
class Solution:
    """一份施工计划"""

    renames: tuple[tuple[str, str], ...] = ()
    additions: tuple[tuple[str, str], ...] = ()
    # (配置键, 期望值, 当前值, 远端改名后的值)：期望值为 None 表示这个键不该存在
    configs: tuple[tuple[str, str | None, str | None, str | None], ...] = ()
    blockers: tuple[str, ...] = ()
    notes: tuple[str, ...] = ()

    @property
    def pending(self) -> bool:
        return bool(self.renames or self.additions or self.configs)


@dataclass(frozen=True)
class Observed:
    """`_observe()` 采到的现状；`_solve()` 只吃这个，因此可以脱开 git 单测"""

    remotes: Mapping[str, str]
    # 已存在的长期分支，只对它们设置上游
    branches: tuple[str, ...]
    # 被管理的配置键及其当前值，键集合由 branches 与 PUSH_DEFAULT 决定
    config: Mapping[str, str | None]


def problems() -> list[str]:
    """远端、长期分支的上游与推送配置是否就位"""
    solution = _solve(_observe())
    if solution.blockers:
        return list(solution.blockers)
    for note in solution.notes:
        warning(note)
    if solution.pending:
        return [f"{item}；执行 `uv run ./scripts/setup.py`" for item in _describe(solution)]
    _report(solution)
    return []


def apply() -> None:
    """先算完整计划再动手：有 blocker 时一条都不执行，不留改一半的仓库"""
    solution = _solve(_observe())
    if solution.blockers:
        raise EnvError("远端拓扑需人工处理: " + "；".join(solution.blockers))

    for old, new in solution.renames:
        git.rename_remote(old, new)
        success(f"远端 {old} 已改名为 {new}")
    for name, url in solution.additions:
        git.add_remote(name, url)
        success(f"已新增远端 {name} → {url}")
    for key, value, *_ in solution.configs:
        if value is None:
            git.unset_config(key)
            info(f"git 配置 {key} 已删除")
        else:
            git.set_config(key, value)
            info(f"git 配置 {key}={value}")

    for note in solution.notes:
        warning(note)
    _report(solution)


def _observe() -> Observed:
    """采集远端、长期分支与相关配置；`git remote` 与 `remote get-url` 同源，取不到 URL 时记空串"""
    remotes = {name: git.remote_url(name) or "" for name in git.remotes()}
    branches = tuple(name for name in LONG_LIVED_BRANCHES if git.try_rev_parse(f"refs/heads/{name}") is not None)
    keys = [f"branch.{branch}.{field}" for branch in branches for field in ("remote", "merge")]
    config = {key: git.get_config(key) for key in (*keys, PUSH_DEFAULT)}
    return Observed(remotes=remotes, branches=branches, config=config)


def _solve(observed: Observed) -> Solution:
    """由现状推出目标拓扑；纯函数，不执行任何 git 命令"""
    if not observed.remotes:
        return Solution(notes=("仓库没有配置任何远端，跳过远端归一",))

    state = dict(observed.remotes)
    renames: list[tuple[str, str]] = []
    additions: list[tuple[str, str]] = []
    blockers: list[str] = []

    def rename(old: str, new: str) -> None:
        if new in state:
            blockers.append(f"无法把远端 {old} 改名为 {new}：该名字已被 {state[new]!r} 占用，请手工处理")
            return
        renames.append((old, new))
        state[new] = state.pop(old)

    if REMOTE in state:
        if not is_canonical(state[REMOTE]):
            blockers.append(f"远端 {REMOTE} 指向 {state[REMOTE]!r}，不是规范仓库 {GITHUB_REPO}；请手工改名后重试")
    else:
        canonical = [name for name, url in state.items() if is_canonical(url)]
        if canonical:
            rename(canonical[0], REMOTE)
        else:
            url = _canonical_url(observed.remotes)
            additions.append((REMOTE, url))
            state[REMOTE] = url

    return Solution(
        renames=tuple(renames),
        additions=tuple(additions),
        configs=tuple(_config_changes(observed, dict(renames))),
        blockers=tuple(blockers),
    )


def _config_changes(
    observed: Observed,
    renames: Mapping[str, str],
) -> list[tuple[str, str | None, str | None, str | None]]:
    """长期分支的上游一律指向 github；单远端下不应存在 remote.pushDefault"""
    changes: list[tuple[str, str | None, str | None, str | None]] = []
    for branch in observed.branches:
        upstream_key = f"branch.{branch}.remote"
        merge_key = f"branch.{branch}.merge"
        upstream = observed.config.get(upstream_key)
        # `git remote rename` 会顺手改写 branch.<b>.remote，按计划投影后再比较，避免重复报同一件事
        projected = renames.get(upstream or "", upstream)
        if projected != REMOTE:
            changes.append((upstream_key, REMOTE, upstream, projected))
        merge = observed.config.get(merge_key)
        if merge != f"refs/heads/{branch}":
            changes.append((merge_key, f"refs/heads/{branch}", merge, merge))

    push_default = observed.config.get(PUSH_DEFAULT)
    if push_default is not None:
        changes.append((PUSH_DEFAULT, None, push_default, push_default))
    return changes


def _canonical_url(remotes: Mapping[str, str]) -> str:
    """规范仓库 URL：沿用现有 GitHub 远端的协议风格"""
    for url in remotes.values():
        if not is_github(url):
            continue
        text = url.strip()
        if text.casefold().startswith("ssh://"):
            return f"ssh://git@github.com/{GITHUB_REPO}.git"
        if "://" not in text and "@" in text:
            return f"git@github.com:{GITHUB_REPO}.git"
        return f"https://github.com/{GITHUB_REPO}.git"
    return f"https://github.com/{GITHUB_REPO}.git"


def _describe(solution: Solution) -> list[str]:
    """把待施工项翻成一句话；建议由 `problems()` 统一追加，这里不带"""
    items = [f"远端 {old} 应改名为 {new}" for old, new in solution.renames]
    items += [f"远端 {name} 缺失，应新增 {name} → {url}" for name, url in solution.additions]
    for key, value, current, projected in solution.configs:
        expectation = Expectation(key, f"git 配置 {key}", value, advice="")
        problem = expectation.judge(current)
        if projected != current:
            # 远端改名会顺手改写这个键，所以要连"改完变成什么"一起说
            problem = f"{expectation.label} 期望 {value!r}，随远端改名将变成 {projected!r}"
        if problem is not None:
            items.append(problem)
    return items


def _report(solution: Solution) -> None:
    """体检通过或施工完成后的结论行"""
    info(f"远端 {REMOTE} → {GITHUB_REPO}")
