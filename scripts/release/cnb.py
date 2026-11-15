"""CNB Release 发布与附件同步。

流程：等 tag 同步 → 有 Release 就 patch、没有就 post → 逐个附件上传（申请预签名 URL →
PUT → 确认）。附件上传是三步协议，任何一步失败都必须让整次发布失败。
"""

from __future__ import annotations

import os
import time
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from cli import cnb, git
from common import constant
from common import version as version_mod
from common.entity.artifact import Artifact
from common.logger import log
from common.utils import human_size
from release import github


def url_for(artifact: Artifact, *, version: str, repo: str) -> str:
    """产物在 CNB Release 下的直链（清单里每一项都用它）。"""
    return f"https://cnb.cool/{repo}/-/releases/download/v{version}/{artifact.name}"


def wait_for_tag(repo: str, tag: str, timeout: int = constant.CNB_TAG_SYNC_TIMEOUT) -> None:
    """等待 sync-mirrors 把 tag 推到 CNB。

    手动触发（workflow_dispatch）时 tag 是 workflow 自己打的，需要等镜像工作流同步过去。
    """
    token = os.environ.get("CNB_TOKEN", "")
    url = f"https://cnb:{token}@cnb.cool/{repo}.git"
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if git.ls_remote(url, f"refs/tags/{tag}"):
            log("INFO", f"CNB 已同步 tag {tag}")
            return
        time.sleep(10)
    raise TimeoutError(f"tag {tag} 未在 {timeout} 秒内同步到 CNB（请检查 sync-mirrors 工作流）")


def release_id_by_tag(repo: str, tag: str) -> str | None:
    """按 tag 查 CNB Release 的 id；不存在时返回 None。"""
    try:
        data = cnb.json_call(["releases", "get-release-by-tag", "--repo", repo, "--tag", tag])
    except cnb.CnbError as exc:
        log("INFO", f"CNB tag {tag} 暂无 Release（{exc.detail or '查询失败'}），将创建")
        return None
    if isinstance(data, dict) and data.get("id") is not None:
        return str(data["id"])
    raise RuntimeError(f"cnb get-release-by-tag 响应无法识别: {str(data)[:300]}")


def upload_asset(repo: str, release_id: str, path: Path) -> None:
    """三步上传单个附件：申请预签名 URL → PUT 文件 → 确认上传。"""
    size = path.stat().st_size
    data: Any = cnb.json_call(
        [
            "releases",
            "post-release-asset-upload-url",
            "--repo",
            repo,
            "--release-id",
            release_id,
            "--asset-name",
            path.name,
            "--size",
            str(size),
            "--overwrite",
            "--ttl",
            "0",
        ]
    )
    upload_url = data.get("upload_url") if isinstance(data, dict) else None
    verify_url = data.get("verify_url") if isinstance(data, dict) else None
    if not isinstance(upload_url, str) or not isinstance(verify_url, str):
        raise RuntimeError(f"获取附件上传地址失败: {str(data)[:300]}")

    cnb.put_file(upload_url, path)

    segments = cnb.unquote_segments(verify_url)
    if len(segments) < 2:
        raise RuntimeError(f"verify_url 无法解析: {verify_url}")
    upload_token, asset_path = segments[-2], segments[-1]
    cnb.json_call(
        [
            "releases",
            "post-release-asset-upload-confirmation",
            "--repo",
            repo,
            "--release-id",
            release_id,
            "--upload-token",
            upload_token,
            "--asset-path",
            asset_path,
            "--ttl",
            "0",
        ]
    )
    log("INFO", f"已上传 CNB 附件: {path.name} ({human_size(size)})")


def publish(
    *,
    version: str,
    tag: str,
    notes_path: Path,
    files: Sequence[Path],
    draft: bool,
    repo: str = constant.CNB_REPO_DEFAULT,
) -> None:
    """创建或更新 CNB Release，并上传全部附件。"""
    prerelease = version_mod.is_prerelease(version)
    make_latest = "false" if (draft or prerelease) else "true"
    flags = ["--make-latest", make_latest, *(["--draft"] if draft else []), *(["--prerelease"] if prerelease else [])]

    existing_id = release_id_by_tag(repo, tag)
    if existing_id is not None:
        cnb.json_call(
            [
                "releases",
                "patch-release",
                "--repo",
                repo,
                "--release-id",
                existing_id,
                "--name",
                version,
                "--body-file",
                str(notes_path),
                *flags,
            ]
        )
        release_id = existing_id
        log("INFO", f"已更新 CNB Release {release_id}（tag {tag}）")
    else:
        commitish = github.target_commitish(tag)
        created: Any = cnb.json_call(
            [
                "releases",
                "post-release",
                "--repo",
                repo,
                "--tag-name",
                tag,
                "--target-commitish",
                commitish,
                "--name",
                version,
                "--body-file",
                str(notes_path),
                *flags,
            ]
        )
        release_id_raw = created.get("id") if isinstance(created, dict) else None
        if release_id_raw is None:
            raise RuntimeError(f"创建 CNB Release 后未获取到 id: {str(created)[:300]}")
        release_id = str(release_id_raw)
        log("INFO", f"已创建 CNB Release {release_id}（tag {tag}）")

    for path in files:
        upload_asset(repo, release_id, path)
    log("INFO", f"CNB Release 同步完成: https://cnb.cool/{repo}/-/releases/tag/{tag}")
