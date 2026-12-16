#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
构造并写出 latest-*.json

清单顶层字段全部为 snake_case：
    version / schema_version / publish_at / platforms
平台 / 架构 / 载荷字段沿用 rollcaller 的 platforms 分组。
"""

import json
from collections.abc import Sequence
from datetime import UTC, datetime
from pathlib import Path

from common.constant.updater import CONFIG_SCHEMA_VERSION
from common.entity.asset import Asset
from common.entity.latest_manifest import Manifest, ManifestError, Payload
from common.entity.version import Version
from common.enums.arch import Arch
from common.enums.kind import Kind
from common.enums.os import OS
from common.enums.source import Source
from release import urls
from util.time import format_to_iso_8601


class LatestManifestError(Exception):
    """清单构造或读取伴生文件失败"""


def _read_text(path: Path, label: str) -> str:
    if not path.is_file():
        raise LatestManifestError(f"缺少{label}: {str(path)!r}")
    text = path.read_text(encoding="ascii").strip()
    if not text:
        raise LatestManifestError(f"{label}为空: {str(path)!r}")
    return text


def _read_sha256(asset: Asset) -> str:
    path = asset.path.with_name(asset.path.name + ".sha256")
    return _read_text(path, "sha256 文件").lower()


def _read_signature(asset: Asset) -> str:
    path = asset.path.with_name(asset.path.name + ".sig")
    return _read_text(path, "签名文件")


def payload(source: Source, version: Version, asset: Asset) -> Payload:
    """读取产物的伴生 .sig / .sha256 / size，构造单个载荷"""
    if not asset.path.is_file():
        raise ManifestError(f"产物文件不存在: {str(asset.path)!r}")
    return Payload(
        url=urls.asset_url(source, version, asset.path.name),
        sha256=_read_sha256(asset),
        signature=_read_signature(asset),
        size=asset.path.stat().st_size,
    )


def build(
    version: Version,
    assets: Sequence[Asset],
    source: Source,
    *,
    publish_at: datetime | None = None,
) -> Manifest:
    """把同一版本的产物按 os / arch / kind 聚合成清单实体"""
    if not assets:
        raise ManifestError("没有可写入清单的产物")

    platforms: dict[OS, dict[Arch, dict[Kind, Payload]]] = {}
    seen: set[tuple[str, str, str]] = set()

    for asset in assets:
        key = (str(asset.target.os), str(asset.target.arch), str(asset.kind))
        if key in seen:
            raise ManifestError(f"清单出现重复载荷: {key!r}")
        seen.add(key)

        arch_map = platforms.setdefault(asset.target.os, {}).setdefault(asset.target.arch, {})
        arch_map[asset.kind] = payload(source, version, asset)

    return Manifest(
        version=version,
        schema_version=CONFIG_SCHEMA_VERSION,
        publish_at=publish_at or datetime.now(UTC),
        platforms=platforms,
    )


def to_dict(manifest: Manifest) -> dict[str, object]:
    """序列化为清单字典"""
    platforms: dict[str, object] = {}

    for os_name in OS:
        arches = manifest.platforms.get(os_name)
        if not arches:
            continue
        arch_dict: dict[str, object] = {}
        for arch in Arch:
            payloads = arches.get(arch)
            if not payloads:
                continue
            kind_dict: dict[str, object] = {}
            for kind in Kind:
                item = payloads.get(kind)
                if item is None:
                    continue
                kind_dict[str(kind)] = {
                    "url": item.url,
                    "sha256": item.sha256,
                    "signature": item.signature,
                    "size": item.size,
                }
            if kind_dict:
                arch_dict[arch.value] = kind_dict
        if arch_dict:
            platforms[os_name.value] = arch_dict

    if not platforms:
        raise ManifestError("清单序列化后 platforms 为空")

    return {
        "version": str(manifest.version),
        "schema_version": manifest.schema_version,
        "publish_at": format_to_iso_8601(manifest.publish_at),
        "platforms": platforms,
    }


def write(manifest: Manifest, path: Path) -> Path:
    """写入 latest-*.json，2 空格缩进、UTF-8、LF 行尾"""
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(to_dict(manifest), ensure_ascii=False, indent=2)
    _ = path.write_text(text, encoding="UTF-8", newline="\n")
    return path
