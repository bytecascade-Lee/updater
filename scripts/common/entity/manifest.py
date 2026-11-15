"""自动更新清单实体（结构以 latest-example.json 为准）。

清单是发布侧与消费方之间的契约，字段名与层级不能随意改动：

    {
      "version": "0.3.0",
      "schemaVersion": 3,
      "publishDate": "2026-11-15T20:00:00+08:00",
      "windows": {
        "x86_64": { "url": "...", "sha256": "...", "size": 1234 },
        "arm64":  { ... }
      }
    }

用 frozen dataclass + __post_init__ 做全量断言：清单是"发出去就收不回"的文件，
宁可在这里炸，也不要发出一份字段缺失或校验和格式错误的清单。
"""

from __future__ import annotations

from collections.abc import Callable, Iterable
from dataclasses import dataclass
from typing import Any

from common.constant import CONFIG_SCHEMA_VERSION
from common.entity.artifact import Artifact
from common.utils import now_iso

_HEX_DIGITS = frozenset("0123456789abcdef")


@dataclass(frozen=True)
class PlatformEntry:
    """清单中某个平台-架构条目的附件信息。"""

    url: str
    sha256: str
    size: int

    def __post_init__(self) -> None:
        if not self.url.startswith("https://"):
            raise ValueError(f"清单 URL 必须是 https: {self.url!r}")
        if len(self.sha256) != 64 or not set(self.sha256.lower()) <= _HEX_DIGITS:
            raise ValueError(f"清单 sha256 必须是 64 位十六进制: {self.sha256!r}")
        if self.size <= 0:
            raise ValueError(f"清单 size 必须为正数: {self.size}")


@dataclass(frozen=True)
class Manifest:
    """更新清单。平台段按 ``{os}: {arch: entry}`` 组织，新增平台只多一个 os 键。"""

    version: str
    schema_version: int
    publish_date: str
    platforms: dict[str, dict[str, PlatformEntry]]

    def __post_init__(self) -> None:
        if not self.version:
            raise ValueError("清单 version 不能为空")
        if self.schema_version != CONFIG_SCHEMA_VERSION:
            raise ValueError(f"清单 schemaVersion 必须是 {CONFIG_SCHEMA_VERSION}，实际 {self.schema_version}")
        if not self.platforms:
            raise ValueError("清单至少需要一个平台条目")

    def to_dict(self) -> dict[str, Any]:
        """转成可直接写盘的 dict（键名与清单契约一致）。"""
        data: dict[str, Any] = {
            "version": self.version,
            "schemaVersion": self.schema_version,
            "publishDate": self.publish_date,
        }
        for os_name, arches in self.platforms.items():
            data[os_name] = {
                arch: {"url": entry.url, "sha256": entry.sha256, "size": entry.size} for arch, entry in arches.items()
            }
        return data

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> Manifest:
        """按清单契约解析 dict（字段名固定为 camelCase，缺失或类型不符即报错）。"""
        missing = [key for key in ("version", "schemaVersion", "publishDate") if key not in data]
        if missing:
            raise ValueError(f"清单缺少字段: {', '.join(missing)}")

        version = data["version"]
        schema_version = data["schemaVersion"]
        publish_date = data["publishDate"]
        if not isinstance(version, str) or not isinstance(schema_version, int) or not isinstance(publish_date, str):
            raise ValueError("清单 version / schemaVersion / publishDate 类型不符")

        platforms: dict[str, dict[str, PlatformEntry]] = {}
        for os_name, arches in data.items():
            if os_name in {"version", "schemaVersion", "publishDate"}:
                continue
            if not isinstance(arches, dict):
                raise ValueError(f"清单平台段 {os_name!r} 必须是对象")
            platforms[os_name] = {}
            for arch, entry in arches.items():
                if not isinstance(entry, dict):
                    raise ValueError(f"清单 {os_name}.{arch} 必须是对象")
                try:
                    platforms[os_name][arch] = PlatformEntry(
                        url=str(entry["url"]),
                        sha256=str(entry["sha256"]),
                        size=int(entry["size"]),
                    )
                except KeyError as exc:
                    raise ValueError(f"清单 {os_name}.{arch} 缺少字段: {exc}") from exc
                except (TypeError, ValueError) as exc:
                    raise ValueError(f"清单 {os_name}.{arch} 字段类型不符: {exc}") from exc
        return cls(
            version=version,
            schema_version=schema_version,
            publish_date=publish_date,
            platforms=platforms,
        )


def build(
    version: str,
    artifacts: Iterable[Artifact],
    url_for: Callable[[Artifact], str],
    *,
    publish_date: str | None = None,
) -> Manifest:
    """按产物列表生成清单。

    Args:
        version: 清单自报的版本号，必须与 Release tag（``v<version>``）一致。
        artifacts: 本次发布的全部产物。
        url_for: 给出某个产物在该发布平台下的直链（GitHub 与 CNB 各一套）。
        publish_date: 发布时间，默认取当前本地时间。
    """
    platforms: dict[str, dict[str, PlatformEntry]] = {}
    for artifact in artifacts:
        entries = platforms.setdefault(artifact.target.os.value, {})
        entries[artifact.target.arch.value] = PlatformEntry(
            url=url_for(artifact),
            sha256=artifact.sha256,
            size=artifact.size,
        )
    return Manifest(
        version=version,
        schema_version=CONFIG_SCHEMA_VERSION,
        publish_date=publish_date or now_iso(),
        platforms=platforms,
    )
