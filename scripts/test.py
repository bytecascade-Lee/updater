#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
测试入口

顺序执行：
    刷新生成物 -> Rust 测试

用法:
    uv run ./scripts/test.py -t x86_64-pc-windows-msvc
    uv run ./scripts/test.py --target x86_64-pc-windows-msvc
"""

import argparse
import sys
from collections.abc import Callable

from cli import cargo, rustc
from codegen import CodegenError, generate_all
from common import gate
from common.entity.target import Target, UnsupportedTargetError
from common.enums.action import Action
from common.logger import error, info, success
from util.sigint import graceful_sigint, never_interrupted


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="测试入口：刷新生成物后执行 Rust 测试")
    _ = parser.add_argument("-t", "--target", required=True, metavar="TRIPLE", help="完整 Rust 目标三元组")
    return parser.parse_args()


def main(*, is_interrupted: Callable[[], bool] = never_interrupted) -> int:
    args = parse_args()

    target = Target(rustc.resolve_triple(args.target))
    _ = gate.ensure(target, Action.TEST, host=rustc.host_target())

    info(f"目标三元组: {target.triple!r}")

    generate_all()
    if is_interrupted():
        return 0

    info(f"运行 Rust 测试（{target.triple}）")
    _ = cargo.test(target)

    success("Rust 测试通过")
    return 0


if __name__ == "__main__":
    with graceful_sigint() as is_interrupted:
        try:
            sys.exit(main(is_interrupted=is_interrupted))
        except (
            CodegenError,
            gate.GateError,
            rustc.RustcError,
            cargo.CargoError,
            UnsupportedTargetError,
        ) as e:
            if not is_interrupted():
                error(f"测试失败: {e}")
                sys.exit(1)
