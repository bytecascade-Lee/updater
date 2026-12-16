#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
更新清单实体
    {
      "version": "0.4.0",
      "schema_version": 4,
      "published_at": "2026-...",
      "pubkey": "...",
      "platforms": {
        "windows": {
          "x86_64": {
            "portable": {
              "url": "...",
              "sha256": "...",
              "signature": "...",
              "size": 123
            }
          }
        }
      }
    }
"""

import re
from dataclasses import dataclass, field
from datetime import UTC, datetime

from common.constant.updater import CONFIG_SCHEMA_VERSION
from common.entity.version import Version
from common.enums.arch import Arch
from common.enums.kind import Kind
from common.enums.os import OS
from common.enums.source import Source

_SHA256_RE = re.compile(r"^[0-9a-f]{64}$")


class ManifestError(Exception):
    """清单实体不满足契约，如空字段、非法哈希、时间无时区等"""


@dataclass(frozen=True, slots=True)
class Payload:
    """单个下载产物"""

    url: str
    sha256: str
    signature: str
    size: int

    def __post_init__(self) -> None:
        if not isinstance(self.url, str) or not self.url.strip():
            raise ManifestError(f"url 必须是非空字符串: {self.url!r}")
        if not isinstance(self.sha256, str) or not _SHA256_RE.match(self.sha256.lower()):
            raise ManifestError(f"sha256 必须是 64 位十六进制字符串: {self.sha256!r}")
        if not isinstance(self.signature, str) or not self.signature.strip():
            raise ManifestError("signature 必须是非空字符串")
        if not isinstance(self.size, int) or isinstance(self.size, bool) or self.size <= 0:
            raise ManifestError(f"size 必须是大于 0 的整数: {self.size!r}")


@dataclass(frozen=True, slots=True)
class Manifest:
    """一个版本及其各平台载荷"""

    version: Version
    schema_version: int
    published_at: datetime
    pubkey: str
    platforms: dict[OS, dict[Arch, dict[Kind, Payload]]] = field(default_factory=dict)

    def __post_init__(self) -> None:
        if not isinstance(self.version, Version):
            raise ManifestError(f"version 类型必须是 Version: {self.version!r}")
        if self.schema_version != CONFIG_SCHEMA_VERSION:
            raise ManifestError(f"schema_version 必须是 {CONFIG_SCHEMA_VERSION}，实际 {self.schema_version!r}")
        if not isinstance(self.published_at, datetime) or self.published_at.tzinfo is None:
            raise ManifestError(f"published_at 必须是带时区的 datetime: {self.published_at!r}")
        if not isinstance(self.pubkey, str) or not self.pubkey.strip():
            raise ManifestError("pubkey 必须是非空字符串")
        if not self.platforms:
            raise ManifestError("platforms 不能为空")

        for os_name, arches in self.platforms.items():
            if not isinstance(os_name, OS):
                raise ManifestError(f"platforms 的键必须是 OS: {os_name!r}")
            if not isinstance(arches, dict) or not arches:
                raise ManifestError(f"platforms.{os_name.value} 必须是非空对象")
            for arch, payloads in arches.items():
                if not isinstance(arch, Arch):
                    raise ManifestError(f"platforms.{os_name.value} 的键必须是 Arch: {arch!r}")
                if not isinstance(payloads, dict) or not payloads:
                    raise ManifestError(f"platforms.{os_name.value}.{arch.value} 必须是非空对象")
                for kind, payload in payloads.items():
                    if not isinstance(kind, Kind):
                        raise ManifestError(f"platforms.{os_name.value}.{arch.value} 的键必须是 Kind: {kind!r}")
                    if not isinstance(payload, Payload):
                        raise ManifestError(
                            f"platforms.{os_name.value}.{arch.value}.{kind} 必须是 Payload: {payload!r}"
                        )

    @staticmethod
    def name(source: Source) -> str:
        """清单文件名：latest-github.json / latest-cnb.json / latest-develop.json"""
        return f"latest-{source.value}.json"


def now_utc() -> datetime:
    return datetime.now(UTC)
