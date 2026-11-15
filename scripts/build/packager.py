"""产物命名与输出布局。

命名是对外契约：rollcaller 用 ``updater-<版本>-<os>-<arch>.exe`` 做本地文件匹配，
改动这里等于改契约，必须同步上游。
"""

from __future__ import annotations

from pathlib import Path

from common import constant
from common.support import Target


def artifact_name(version: str, target: Target) -> str:
    """产物文件名：``updater-<版本>-<os>-<arch>`` + 平台扩展名。"""
    return f"{constant.APP_NAME}-{version}-{target.slug}{target.suffix}"


def output_path(out_dir: Path, version: str, target: Target) -> Path:
    """产物落盘路径。"""
    return out_dir / artifact_name(version, target)


def local_dir(base_dir: Path, full_version: str) -> Path:
    """本地构建的输出目录：``<base>/<完整版本号>``（含构建信息，便于并存多次构建）。"""
    return base_dir / full_version
