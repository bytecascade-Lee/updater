#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
发布入口

LOCAL:
    推导 full 版本 -> 定位本地构建目录 -> 读产物记录 -> 生成 latest-develop.json

CI:
    校验版本 -> 鉴权 -> 读产物记录 -> 生成 latest-github.json / latest-cnb.json ->
    GitHub Release 发布 -> CNB Release 发布

用法:
    uv run ./scripts/release.py -v 0.4.0 -m local
    uv run ./scripts/release.py -v 0.4.0 -m ci [--draft]
"""

import argparse
import sys
from datetime import UTC, datetime
from pathlib import Path

from build import metadata
from cli import cnb as cnb_cli
from cli import gh, git
from common.constant.paths import ASSETS_DIR, LOCAL_RELEASE_DIR
from common.constant.repo import CNB_REPO, GITHUB_REPO
from common.entity.asset import Asset
from common.entity.latest_manifest import Manifest, ManifestError
from common.entity.version import Version, VersionError
from common.enums.mode import Mode
from common.enums.source import RELEASE_SOURCES, Source
from common.logger import error, info
from release import assets as release_assets
from release import cnb as cnb_release
from release import github as github_release
from release import latest_manifest
from release.assets import AssetManifestError
from release.cnb import CnbReleaseError
from release.github import GithubReleaseError
from release.latest_manifest import LatestManifestError
from util.sigint import graceful_sigint


class ReleaseError(Exception):
    pass


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="发布入口")

    _ = parser.add_argument("-v", "--version", required=True, metavar="VERSION", help="语义化版本号")
    _ = parser.add_argument("-m", "--mode", required=True, choices=Mode.values(), help="发布模式")
    _ = parser.add_argument("--draft", action="store_true", help="是否草稿模式发布（仅 CI）")

    return parser.parse_args()


def release_body_text(version: Version, assets: list[Asset]) -> str:
    """生成发布页正文（不抽取 RELEASE_NOTES）"""
    lines = [f"# Updater v{version}", "", "| 文件 | 平台 | 架构 |", "| --- | --- | --- |"]
    for asset in assets:
        lines.append(f"| {asset.path.name} | {asset.target.os.label} | {asset.target.arch.label} |")
    return "\n".join(lines) + "\n"


def release_local(version: Version) -> None:
    """LOCAL：生成 latest-develop.json"""
    directory = LOCAL_RELEASE_DIR / str(version)
    if not directory.exists():
        raise ReleaseError(
            f"未找到本地构建目录 {str(directory)!r}，如果构建后切换过分支或产生过新提交，版本会发生变化，请重新构建"
        )
    info(f"本地构建目录: {str(directory)!r}")

    discovered = release_assets.load(directory, version, Mode.LOCAL)
    manifest = latest_manifest.build(version, discovered, Source.DEVELOP)
    manifest_path = latest_manifest.write(manifest, directory / Manifest.name(Source.DEVELOP))
    info(f"已写入清单 {str(manifest_path)!r}")


def release_ci(version: Version, draft: bool) -> None:
    """CI：生成双清单 -> GitHub -> CNB 串行发布"""
    try:
        gh.auth()
        cnb_cli.auth()
    except (gh.GhError, cnb_cli.CnbError) as err:
        raise ReleaseError(f"发布鉴权失败: {err}") from err

    discovered = release_assets.load(ASSETS_DIR, version, Mode.CI)
    published_at = datetime.now(UTC)

    manifests = {
        source: latest_manifest.write(
            latest_manifest.build(version, discovered, source, published_at=published_at),
            ASSETS_DIR / Manifest.name(source),
        )
        for source in RELEASE_SOURCES
    }

    body_paths: dict[Source, Path] = {}
    for source in RELEASE_SOURCES:
        path = ASSETS_DIR / f"release-body-{source.value}.md"
        _ = path.write_text(release_body_text(version, discovered), encoding="UTF-8", newline="\n")
        body_paths[source] = path
    info(f"已写入清单 {[str(path) for path in manifests.values()]!r}")

    binaries = [asset.path for asset in discovered]
    sha = git.head_hash()
    tag = version.to_tag()

    github_release.ensure_tag(GITHUB_REPO, tag, sha)
    github_release.publish(
        GITHUB_REPO,
        version,
        tag,
        body_paths[Source.GITHUB],
        [*binaries, manifests[Source.GITHUB]],
        draft=draft,
    )

    cnb_release.ensure_tag(CNB_REPO, tag, sha)
    cnb_release.publish(
        CNB_REPO,
        version,
        tag,
        body_paths[Source.CNB],
        [*binaries, manifests[Source.CNB]],
        draft=draft,
    )

    info(f"发布完成: {tag}")


def main() -> int:
    args = parse_args()
    mode = Mode(args.mode)

    if mode == Mode.LOCAL:
        if args.draft:
            info("--draft 仅用于 CI，LOCAL 忽略")
        version = Version.parse(args.version, erase_build_metadata=False)
        if version.build is None:
            version = Version.parse(f"{version}+{metadata.build_metadata()}")
            info(f"本地发布传递的版本号不完整，已自动追加构建信息: {version}")
        release_local(version)
        return 0

    version = Version.parse(args.version, erase_build_metadata=True)
    release_ci(version, args.draft)
    return 0


if __name__ == "__main__":
    with graceful_sigint() as is_interrupted:
        try:
            sys.exit(main())
        except (
            ReleaseError,
            VersionError,
            AssetManifestError,
            ManifestError,
            LatestManifestError,
            GithubReleaseError,
            CnbReleaseError,
            gh.GhError,
            cnb_cli.CnbError,
            git.GitError,
        ) as e:
            if not is_interrupted():
                error(f"发布失败: {e}")
                sys.exit(1)
