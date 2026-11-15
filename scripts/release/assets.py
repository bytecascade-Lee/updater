"""发布产物收集。

按目标矩阵在目录里逐个找产物，找不到或有多余的都直接失败——发布是一次性动作，
少传一个架构或混进上一次的残留，发出去就收不回来。
"""

from __future__ import annotations

from collections.abc import Iterable
from pathlib import Path

from build import packager
from common.entity.artifact import Artifact
from common.support import Target

_ARTIFACT_SUFFIXES = (".exe", ".zip", ".tar", ".gz")


def collect(assets_dir: Path, version: str, targets: Iterable[Target]) -> list[Artifact]:
    """收集全部目标对应的产物。

    Args:
        assets_dir: 产物目录（CI 由 download-artifact 落到 assets/）。
        version: 产物文件名中的版本号（CI 为纯版本，不含构建信息）。
        targets: 期望的目标列表，通常来自 support.resolve("all")。

    Raises:
        FileNotFoundError: 目录不存在、缺产物，或存在预期外的产物。
    """
    if not assets_dir.is_dir():
        raise FileNotFoundError(f"产物目录不存在: {assets_dir}")

    expected = {packager.artifact_name(version, target): target for target in targets}
    found = {path.name: path for path in assets_dir.iterdir() if path.is_file()}

    missing = sorted(name for name in expected if name not in found)
    if missing:
        raise FileNotFoundError(f"缺少产物: {', '.join(missing)}")

    unexpected = sorted(name for name in found if name not in expected and name.lower().endswith(_ARTIFACT_SUFFIXES))
    if unexpected:
        raise FileNotFoundError(f"存在预期外的产物（可能混入上次构建残留）: {', '.join(unexpected)}")

    return [Artifact.load(found[name], target=target, version=version) for name, target in expected.items()]
