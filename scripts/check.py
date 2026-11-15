#!/usr/bin/env python3
"""静态检查入口：Go + Python 工具链，加三条对外契约的一致性核对。

三条契约（改错任何一条都要等下个 rollcaller 版本才暴露，所以放在提交前拦）：

1. 配置版本：Go ``SupportedConfigVersion`` 与 Python ``CONFIG_SCHEMA_VERSION`` 必须一致；
2. 更新清单：``latest-example.json`` 必须是合法清单，平台段与目标矩阵一致；
3. 配置样例与 Schema 必须是合法 JSON。

用法:
    uv run python scripts/check.py
"""

from __future__ import annotations

import re
import sys
from collections.abc import Callable, Sequence

from cli import _process, go, uv
from common import constant, support
from common.entity.manifest import Manifest
from common.utils import read_json

_GO_CONFIG_VERSION = re.compile(r"SupportedConfigVersion\s*=\s*(\d+)")

GO_DIRS = ("cmd", "internal", "pkg")


def _run(label: str, argv: Sequence[str]) -> None:
    """执行命令，非零退出码时把输出并入错误信息。"""
    proc = _process.run(argv, cwd=constant.ROOT, check=False)
    if proc.returncode != 0:
        detail = (proc.stdout + proc.stderr).strip()
        raise RuntimeError(f"{label} 失败\n{detail}" if detail else f"{label} 失败（无输出）")


def _check_gofmt() -> None:
    dirty = go.gofmt_list(list(GO_DIRS), cwd=constant.ROOT)
    if dirty:
        raise RuntimeError("以下文件的 gofmt 格式不符：\n" + "\n".join(f"  {name}" for name in dirty))


def _check_config_version() -> None:
    """Go 侧配置版本与 Python 侧清单 schemaVersion 必须一致。"""
    source = (constant.ROOT / "internal" / "config" / "schema.go").read_text(encoding="utf-8")
    match = _GO_CONFIG_VERSION.search(source)
    if match is None:
        raise RuntimeError("未在 internal/config/schema.go 中找到 SupportedConfigVersion")
    go_version = int(match.group(1))
    if go_version != constant.CONFIG_SCHEMA_VERSION:
        raise RuntimeError(
            f"配置版本漂移：Go SupportedConfigVersion={go_version}，"
            f"Python CONFIG_SCHEMA_VERSION={constant.CONFIG_SCHEMA_VERSION}"
        )


def _check_manifest_example() -> None:
    """latest-example.json 必须是合法清单，且平台段与目标矩阵一致。"""
    data = read_json(constant.ROOT / constant.MANIFEST_EXAMPLE)
    if not isinstance(data, dict):
        raise RuntimeError(f"{constant.MANIFEST_EXAMPLE} 顶层必须是对象")
    manifest = Manifest.from_dict(data)

    expected: dict[str, set[str]] = {}
    for target in support.targets():
        expected.setdefault(target.os.value, set()).add(target.arch.value)
    actual = {os_name: set(arches) for os_name, arches in manifest.platforms.items()}
    if actual != expected:
        raise RuntimeError(f"清单平台段与目标矩阵不一致：期望 {expected}，实际 {actual}")


def _check_json_files() -> None:
    for name in (constant.CONFIG_SCHEMA, constant.CONFIG_EXAMPLE):
        read_json(constant.ROOT / name)


def steps() -> list[tuple[str, Callable[[], None]]]:
    return [
        ("go vet", lambda: _run("go vet", ["go", "vet", "./..."])),
        ("gofmt", _check_gofmt),
        ("ruff check", lambda: _run("ruff check", uv.tool_argv("ruff", ["check", "scripts"]))),
        ("ruff format --check", lambda: _run("ruff format", uv.tool_argv("ruff", ["format", "--check", "scripts"]))),
        ("basedpyright", lambda: _run("basedpyright", uv.tool_argv("basedpyright", []))),
        ("契约：配置版本", _check_config_version),
        ("契约：更新清单样例", _check_manifest_example),
        ("契约：Schema / 样例 JSON", _check_json_files),
    ]


def run() -> int:
    checks = steps()
    total = len(checks)
    failed: list[str] = []
    for index, (label, func) in enumerate(checks, start=1):
        try:
            func()
        except Exception as exc:  # noqa: BLE001 —— 检查项的失败形式多样，一律计入失败
            failed.append(label)
            print(f"[{index}/{total}] {label}: 失败")
            for line in str(exc).splitlines():
                print(f"    {line}")
        else:
            print(f"[{index}/{total}] {label}: 通过")

    if failed:
        print(f"\n检查未通过：{len(failed)}/{total} 项失败（{', '.join(failed)}）")
        return 1
    print(f"\n全部通过：{total}/{total}")
    return 0


if __name__ == "__main__":
    sys.exit(run())
