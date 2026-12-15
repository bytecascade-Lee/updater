#!/usr/bin/env python3
# -*- coding: UTF-8 -*-

"""
格式化入口：gofmt + ruff format + ruff check --fix
"""

from cli import go
from common.entry import main_guard
from common.logger import info

GO_DIRS = ("cmd", "internal", "pkg")


def run() -> None:

    info("执行 Go 格式化")
    go.format()


if __name__ == "__main__":
    main_guard(lambda: run())
