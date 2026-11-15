"""构建产物实体。"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from common.support import Target
from common.utils import human_size, sha256_of


@dataclass(frozen=True)
class Artifact:
    """一个已构建的产物文件。

    version 是产物文件名里用的版本号：CI 为纯版本（``0.3.0``），本地构建为带构建信息的
    快照版本（``0.3.0+develop.42.abc1234``）。sha256 / size 在加载时算好，供清单直接使用。
    """

    path: Path
    target: Target
    version: str
    sha256: str
    size: int

    @classmethod
    def load(cls, path: Path, *, target: Target, version: str) -> Artifact:
        """按文件加载产物并计算校验和；文件不存在时抛 FileNotFoundError。"""
        if not path.is_file():
            raise FileNotFoundError(f"产物不存在: {path}")
        return cls(
            path=path,
            target=target,
            version=version,
            sha256=sha256_of(path),
            size=path.stat().st_size,
        )

    @property
    def name(self) -> str:
        """产物文件名。"""
        return self.path.name

    @property
    def human_size(self) -> str:
        """人类可读体积。"""
        return human_size(self.size)
