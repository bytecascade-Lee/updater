#!/usr/bin/env python3
"""发布入口（CI 专用）：构建单个目标，或发布 GitHub + CNB Release。

构建由 workflow 的 matrix 逐个目标调用；发布串起"产物 → 两份清单 → GitHub → CNB"。

用法:
    uv run python scripts/release.py build --target x86_64
    uv run python scripts/release.py publish [--assets-dir assets]

环境变量（由 workflow 提供）:
    GITHUB_REPOSITORY / GITHUB_EVENT_NAME / GITHUB_REF_NAME / GITHUB_SHA / INPUT_VERSION
    GH_TOKEN          gh cli 鉴权
    CNB_TOKEN         cnb cli 鉴权（需 repo-code:rw + repo-release:rw）
    CNB_REPO          CNB 仓库路径，默认 ordinary-glory/updater
    DRAFT_RELEASE     为 "true" 时两个平台都发布为草稿
"""

from __future__ import annotations

import argparse
import os
import sys
import tempfile
from pathlib import Path

from build import builder, metadata
from common import ci, constant, support
from common.entity import manifest as manifest_entity
from common.entry import EntryError, fail, main_guard
from common.logger import log
from release import assets, cnb, github, manifest, notes


def cmd_validate() -> None:
    """只解析并校验发布版本号（CI 的 fail-fast 步骤：alpha/beta 直接拦下）。"""
    release_version = ci.release_version()
    log("INFO", f"发布版本号: {release_version}")


def cmd_build(target_spec: str) -> None:
    """构建单个目标，产物直接落在仓库根目录供 upload-artifact 收集。"""
    release_version = ci.release_version()
    try:
        target = support.parse_target(target_spec)
    except ValueError as exc:
        fail(str(exc))
    log("INFO", f"版本号: {release_version} | 目标: {target.slug}")
    info = metadata.BuildInfo.collect(release_version, cwd=constant.ROOT)
    builder.build(target, version=release_version, out_dir=constant.ROOT, build_info=info)


def cmd_publish(assets_dir: Path) -> None:
    """收集产物、生成清单，先发 GitHub 再同步 CNB。"""
    release_version = ci.release_version()
    tag = f"v{release_version}"
    draft = ci.draft()

    gh_repo = ci.repository()
    if not gh_repo:
        raise EntryError("缺少 GITHUB_REPOSITORY 环境变量")
    cnb_repo = ci.cnb_repo()

    release_notes = notes.extract(release_version, draft=draft)
    # 写系统临时目录：Windows 大小写不敏感，release_notes.md 会覆盖仓库根目录的 RELEASE_NOTES.md
    fd, notes_file = tempfile.mkstemp(suffix=".md", prefix="release-notes-")
    notes_path = Path(notes_file)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(release_notes)

        artifacts = assets.collect(assets_dir, release_version, support.resolve("all"))
        log("INFO", f"待发布产物: {', '.join(a.name for a in artifacts)}")

        gh_manifest = manifest_entity.build(
            release_version,
            artifacts,
            lambda artifact: github.url_for(artifact, version=release_version, repo=gh_repo),
        )
        cnb_manifest = manifest_entity.build(
            release_version,
            artifacts,
            lambda artifact: cnb.url_for(artifact, version=release_version, repo=cnb_repo),
        )
        gh_manifest_path = assets_dir / manifest.GITHUB_MANIFEST
        cnb_manifest_path = assets_dir / manifest.CNB_MANIFEST
        manifest.write(gh_manifest_path, gh_manifest)
        manifest.write(cnb_manifest_path, cnb_manifest)

        built_files = [artifact.path for artifact in artifacts]

        # 1. GitHub Release（先）：CNB 建 Release 需要它给出的 targetCommitish
        github.publish(
            tag=tag,
            version=release_version,
            notes_path=notes_path,
            files=[*built_files, gh_manifest_path],
            draft=draft,
        )

        # 2. CNB Release（后）：先等 sync-mirrors 把 tag 推过去
        cnb.wait_for_tag(cnb_repo, tag)
        cnb.publish(
            version=release_version,
            tag=tag,
            notes_path=notes_path,
            files=[*built_files, cnb_manifest_path],
            draft=draft,
            repo=cnb_repo,
        )
    finally:
        notes_path.unlink(missing_ok=True)


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser(description="发布：构建目标，或发布 GitHub + CNB Release")
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("validate", help="只解析并校验发布版本号")

    build_parser = sub.add_parser("build", help="构建单个目标并输出到仓库根目录")
    build_parser.add_argument("--target", required=True, help="目标：x86_64 / arm64")

    publish_parser = sub.add_parser("publish", help="发布 GitHub Release 并同步 CNB Release")
    publish_parser.add_argument("--assets-dir", default=str(constant.DEFAULT_ASSETS_DIR), help="产物目录")

    args = parser.parse_args(argv)
    if args.command == "validate":
        cmd_validate()
    elif args.command == "build":
        cmd_build(args.target)
    else:
        cmd_publish(Path(args.assets_dir))


if __name__ == "__main__":
    main_guard(lambda: main(sys.argv[1:]))
