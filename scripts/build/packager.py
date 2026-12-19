#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
打包：把编译出的 updater.exe 与 README、LICENSE 打成便携 zip

文件名与包内布局是对外契约：
    updater-<version>-<os>-<arch>.zip
    根层级: updater.exe、README.md、LICENSE
"""

import zipfile
from pathlib import Path

from common.constant.paths import LICENSE_PATH, README_PATH, TARGET_DIR
from common.entity.target import Target
from common.entity.version import Version
from common.enums.kind import Kind, KindStyle
from common.logger import success


class PackageError(Exception):
    """打包失败"""


def asset_name(version: Version, target: Target, kind: Kind) -> str:
    """产物文件名：updater-<version>-<os>-<arch><extension>"""
    return f"updater-{version}-{target.os}-{target.arch}{kind.suffix(target.os)}"


def produce(version: Version, target: Target, kind: Kind) -> Path:
    """按载荷样式产出最终压缩包，返回路径"""
    if kind.style is KindStyle.PORTABLE:
        return _produce_archive(version, target, kind)
    raise PackageError(f"未知的载荷样式: {kind.style!r}")


def _produce_archive(version: Version, target: Target, kind: Kind) -> Path:
    """把 updater.exe、README.md、LICENSE 平铺打包为 zip"""
    release_dir = TARGET_DIR / target.triple / "release"
    exe_name = f"updater{target.os.exe_suffix}"
    exe = release_dir / exe_name

    members = (
        (exe, exe_name),
        (README_PATH, "README.md"),
        (LICENSE_PATH, "LICENSE"),
    )
    for path, name in members:
        if not path.is_file():
            raise PackageError(f"打包缺少文件 {name!r}：{str(path)!r} 不存在")

    dest = release_dir / asset_name(version, target, kind)
    dest.unlink(missing_ok=True)
    with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for path, name in members:
            archive.write(path, name)
    success(f"已生成压缩包 {str(dest)!r}")
    return dest
