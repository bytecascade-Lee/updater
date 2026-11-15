"""构建单个目标：元数据 → go build → 产物实体。

不负责版本号来源、目标解析与目录布局策略，那些由入口决定；这里只保证
"给定目标与版本，产出一个可校验的 exe"。
"""

from __future__ import annotations

from pathlib import Path

from build import metadata, packager
from cli import go
from common import constant, support
from common.entity.artifact import Artifact
from common.enums.os import OS
from common.logger import log
from common.support import Target
from common.utils import human_size


def build(
    target: Target,
    *,
    version: str,
    out_dir: Path,
    cwd: Path = constant.ROOT,
    build_info: metadata.BuildInfo | None = None,
) -> Artifact:
    """构建单个目标并返回产物实体（含 sha256 与体积）。

    Args:
        target: 目标平台与架构。
        version: 产物文件名里的版本号（不带 v；本地快照可含 ``+构建信息``）。
        out_dir: 产物输出目录。
        cwd: 工程根目录。
        build_info: 复用已采集的构建元数据；为 None 时现场采集。
    """
    support.ensure_buildable(target, OS.current())
    info = build_info or metadata.BuildInfo.collect(version, cwd=cwd)
    output = packager.output_path(out_dir, version, target)

    log("INFO", f"构建 {target.slug}: {output.name}")
    go.build(
        package=constant.ENTRY_PACKAGE,
        output=output,
        ldflags=info.ldflags(gui_subsystem=target.os is OS.WINDOWS),
        goos=target.goos,
        goarch=target.goarch,
        cwd=cwd,
    )

    artifact = Artifact.load(output, target=target, version=version)
    log("INFO", f"已生成: {artifact.path} ({human_size(artifact.size)})")
    return artifact
