"""cnb cli 封装。

Windows 上由 npm 安装的 cnb 是 ``.cmd`` shim，subprocess 无法直接执行，且
``cmd.exe /c`` 会拆解含空格或引号的参数；统一改为 ``node`` 直接调用 cli 入口。

本模块只管调用与 JSON 解析；发布流程（建 Release、传附件）在 release.cnb。
"""

from __future__ import annotations

import json
import re
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from cli import _process

_JSON_RE = re.compile(r"\{.*\}", re.S)


class CnbError(_process.ProcessError):
    """cnb 命令失败。"""


def _cli() -> list[str]:
    """返回调用 cnb-cli 的 argv 前缀（node + cli 入口 js）。"""
    node = _process.which("node", "cnb cli 依赖 Node.js，请先安装")
    shim = _process.which("cnb", "请先安装 @cnbcool/cnb-cli")
    entry = Path(shim).resolve().parent / "node_modules" / "@cnbcool" / "cnb-cli" / "bin" / "cnb.js"
    if not entry.exists():
        raise CnbError([node, str(entry)], 127, f"未找到 cnb-cli 入口: {entry}")
    return [node, str(entry)]


def run(args: Sequence[str], *, verbose: bool = False) -> str:
    """执行 cnb 子命令，返回去除首尾空白的 stdout。"""
    argv = [*_cli(), *args, *(["--verbose"] if verbose else [])]
    try:
        return _process.run(argv).stdout.strip()
    except _process.ProcessError as exc:
        raise CnbError(exc.argv, exc.returncode, exc.detail) from exc


def json_call(args: Sequence[str]) -> Any:
    """执行 cnb 子命令（--verbose）并解析 JSON，剥掉 ``{status, data}`` 外壳。"""
    text = run(args, verbose=True)
    try:
        data: Any = json.loads(text)
    except json.JSONDecodeError:
        match = _JSON_RE.search(text)
        if match is None:
            raise CnbError(["cnb", *args], 1, f"输出无法解析为 JSON: {text[:500]}") from None
        data = json.loads(match.group(0))
    if isinstance(data, dict):
        payload = data.get("data")
        if isinstance(payload, dict) and "errcode" in payload:
            raise CnbError(["cnb", *args], 1, str(payload.get("errmsg", payload)))
        if isinstance(payload, dict):
            return payload
    return data


def put_file(url: str, path: Path) -> None:
    """向预签名 URL PUT 文件内容（不带鉴权头）。"""
    request = urllib.request.Request(
        url,
        data=path.read_bytes(),
        method="PUT",
        headers={"Content-Type": "application/octet-stream"},
    )
    try:
        with urllib.request.urlopen(request, timeout=600):
            pass
    except urllib.error.HTTPError as exc:
        detail = exc.read().decode("utf-8", errors="replace")[:300]
        raise CnbError(["PUT", url], exc.code, detail) from exc


def unquote_segments(url: str) -> list[str]:
    """把 URL 路径拆成已 unquote 的片段，供解析 verify_url 中的 token 与路径。"""
    return [urllib.parse.unquote(segment) for segment in urllib.parse.urlparse(url).path.split("/") if segment]
