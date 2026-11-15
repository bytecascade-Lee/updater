#!/usr/bin/env python3
"""本地构建入口：产出带构建信息的快照版本。

版本号必须显式给出，且不能自带 ``+`` 构建元数据——脚本会追加 ``<分支>.<提交数>.<短哈希>``。
产物落到 ``release/Local/<完整版本号>/``，多次构建不会互相覆盖。

用法:
    uv run python scripts/build.py 0.3.0
    uv run python scripts/build.py 0.3.0 --target all
    uv run python scripts/build.py 0.3.0 --target arm64 --output-dir release/Local
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from build import builder, metadata, packager
from cli import git
from common import constant, support, version
from common.entry import fail, main_guard
from common.logger import log


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="本地构建 Go 更新器（快照版本，带构建信息）")
    parser.add_argument("version", help="版本号，可带 v，例如 0.3.0 或 0.3.0-rc.1")
    parser.add_argument("--target", default=None, help="目标：all / x86_64 / arm64，缺省为本机架构")
    parser.add_argument(
        "--output-dir",
        default=str(constant.DEFAULT_OUTPUT),
        help="产物根目录（内部按完整版本号分子目录），默认 release/Local",
    )
    return parser.parse_args(argv)


def run(argv: list[str]) -> None:
    args = parse_args(argv)

    release_version = version.validate(args.version, min_level=None)
    if "+" in release_version:
        fail(f"本地构建会自动追加构建信息，版本号不能自带 + 构建元数据：{args.version!r}")

    try:
        targets = support.resolve(args.target)
    except ValueError as exc:
        fail(str(exc))

    build_info = git.build_info(cwd=constant.ROOT)
    full_version = f"{release_version}+{build_info}"
    out_dir = packager.local_dir(Path(args.output_dir), full_version)
    log("INFO", f"版本号: {release_version} | 构建信息: {build_info}")
    log("INFO", f"目标: {', '.join(target.slug for target in targets)}")
    log("INFO", f"产物目录: {out_dir}")

    # 同一批目标共用一份元数据，保证 BuildTime 等字段一致
    info = metadata.BuildInfo.collect(full_version, cwd=constant.ROOT)
    for target in targets:
        builder.build(target, version=full_version, out_dir=out_dir, build_info=info)
    log("INFO", f"构建完成，产物位于 {out_dir}")


if __name__ == "__main__":
    main_guard(lambda: run(sys.argv[1:]))
