"""GitHub Release 发布。

先发 GitHub 再同步 CNB：CNB 建 Release 时需要 GitHub 给出的 targetCommitish 作为打 tag 目标。
"""

from __future__ import annotations

from collections.abc import Sequence
from pathlib import Path

from cli import gh
from common import ci
from common.entity.artifact import Artifact
from common.logger import log


def url_for(artifact: Artifact, *, version: str, repo: str) -> str:
    """产物在 GitHub Release 下的直链（清单里每一项都用它）。"""
    return f"https://github.com/{repo}/releases/download/v{version}/{artifact.name}"


def publish(*, tag: str, version: str, notes_path: Path, files: Sequence[Path], draft: bool) -> None:
    """创建 GitHub Release 并上传附件。"""
    repo = ci.repository()
    if not repo:
        raise RuntimeError("缺少 GITHUB_REPOSITORY 环境变量")

    args = [
        "release",
        "create",
        tag,
        "--repo",
        repo,
        "--title",
        version,
        "--notes-file",
        str(notes_path),
    ]
    if draft:
        args.append("--draft")
    # 手动触发时 tag 可能尚不存在，指向本次运行的提交
    if ci.is_dispatch():
        args += ["--target", ci.sha()]
    args += [str(path) for path in files]

    gh.run(args)
    log("INFO", f"已发布 GitHub Release: {tag}")


def target_commitish(tag: str, repo: str | None = None) -> str:
    """取 Release 对应的 targetCommitish（CNB 创建 Release 时的打 tag 目标）。"""
    target = repo or ci.repository()
    if not target:
        raise RuntimeError("缺少 GITHUB_REPOSITORY 环境变量")
    commitish = gh.run(
        ["release", "view", tag, "--repo", target, "--json", "targetCommitish", "--jq", ".targetCommitish"]
    ).strip()
    if not commitish:
        raise RuntimeError(f"gh release view {tag} 未返回 targetCommitish")
    return commitish
