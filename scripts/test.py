#!/usr/bin/env python3
"""测试入口：go test 的参数直通。

用法:
    uv run python scripts/test.py
    uv run python scripts/test.py -v
    uv run python scripts/test.py -run TestLoad -count=1
"""

from __future__ import annotations

import sys

from cli import go
from common import constant
from common.entry import main_guard


def run(argv: list[str]) -> None:
    go.test(cwd=constant.ROOT, extra_args=argv)


if __name__ == "__main__":
    main_guard(lambda: run(sys.argv[1:]))
