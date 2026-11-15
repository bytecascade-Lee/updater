#!/usr/bin/env python3
"""格式化入口：gofmt + ruff format + ruff check --fix。

用法:
    uv run python scripts/format.py            # 就地格式化
    uv run python scripts/format.py --check    # 只检查，不写盘（CI 用）
"""

from __future__ import annotations

import sys

from cli import go, uv
from common import constant
from common.entry import fail, main_guard

GO_DIRS = ("cmd", "internal", "pkg")


def run(argv: list[str]) -> None:
    check_only = "--check" in argv

    if check_only:
        dirty = go.gofmt_list(list(GO_DIRS), cwd=constant.ROOT)
        if dirty:
            fail("以下文件的 gofmt 格式不符：" + "，".join(dirty))
        uv.stream_tool("ruff", ["format", "--check", "scripts"], cwd=constant.ROOT)
        uv.stream_tool("ruff", ["check", "scripts"], cwd=constant.ROOT)
        return

    go.gofmt_write(list(GO_DIRS), cwd=constant.ROOT)
    uv.stream_tool("ruff", ["format", "scripts"], cwd=constant.ROOT)
    uv.stream_tool("ruff", ["check", "--fix", "scripts"], cwd=constant.ROOT)


if __name__ == "__main__":
    main_guard(lambda: run(sys.argv[1:]))
