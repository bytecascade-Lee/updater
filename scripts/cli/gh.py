"""GitHub CLI 封装：gh 命令与 REST 请求的传输层。

约定与 git.py 一致：仓库以 ``owner/repo`` 显式传入，不做默认仓库探测；
失败抛 [`GhError`]，鉴权问题抛 [`GhAuthError`]。

覆盖两类用法：

- Release：发布时由 release.github 直接拼 ``gh release`` 子命令；
- Actions：列 workflow / run、下载 run 日志（tool.download_actions_logs 使用）。
"""

from __future__ import annotations

import json
import re
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from cli import _process

_HTTP_STATUS_RE = re.compile(r"HTTP\s+(\d{3})")
_PAGE_SIZE = 100


class GhError(_process.ProcessError):
    """gh 命令失败。"""


class GhAuthError(GhError):
    """gh 未登录或缺少凭据。"""


def run(args: Sequence[str]) -> str:
    """执行 gh 子命令，返回去除首尾空白的 stdout。"""
    try:
        return _process.run(["gh", *args]).stdout.strip()
    except _process.ProcessError as exc:
        raise GhError(exc.argv, exc.returncode, exc.detail) from exc


def run_bytes(args: Sequence[str]) -> bytes:
    """执行 gh 子命令，返回原始字节 stdout。"""
    try:
        return _process.run_bytes(["gh", *args])
    except _process.ProcessError as exc:
        raise GhError(exc.argv, exc.returncode, exc.detail) from exc


def require_auth() -> None:
    """鉴权预检；未登录时抛出带操作指引的 GhAuthError。"""
    try:
        run(["auth", "status"])
    except GhError as exc:
        raise GhAuthError(
            ["gh", "auth", "status"],
            1,
            f"gh 未通过鉴权预检（{exc}）。请先运行 gh auth login，或在环境中导出 GH_TOKEN。",
        ) from exc


def _api_url(repo: str, endpoint: str) -> str:
    return f"repos/{repo}/{endpoint.lstrip('/')}"


def _api_json(repo: str, endpoint: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
    """执行一次 gh api GET 并解析 JSON 对象。"""
    query = ""
    if params:
        query = "?" + "&".join(f"{key}={value}" for key, value in params.items())
    url = f"{_api_url(repo, endpoint)}{query}"
    raw = run(["api", url])
    if not raw:
        raise GhError(["gh", "api", url], 1, "返回空响应")
    try:
        data = json.loads(raw)
    except json.JSONDecodeError as exc:
        raise GhError(["gh", "api", url], 1, f"返回非 JSON 响应: {exc}") from exc
    if not isinstance(data, dict):
        raise GhError(["gh", "api", url], 1, "返回的 JSON 不是对象")
    return data


def _api_pages(repo: str, endpoint: str, params: dict[str, Any] | None, list_key: str) -> list[dict[str, Any]]:
    """按 total_count 翻页拉取列表型响应中的数组字段。"""
    items: list[dict[str, Any]] = []
    page = 1
    while True:
        body = _api_json(repo, endpoint, {**(params or {}), "per_page": _PAGE_SIZE, "page": page})
        raw_chunk = body.get(list_key)
        chunk = raw_chunk if isinstance(raw_chunk, list) else []
        items.extend(item for item in chunk if isinstance(item, dict))
        total = body.get("total_count")
        total_count = total if isinstance(total, int) else 0
        if not chunk or len(items) >= total_count:
            break
        page += 1
    return items


def list_workflows(repo: str) -> list[dict[str, Any]]:
    """枚举仓库全部 workflow。

    注意 GitHub 内部自动 workflow（如 Dependency Graph）也会出现在这里，
    需要配合 :func:`list_dir_names` 的真实文件白名单来区分。
    """
    return _api_pages(repo, "actions/workflows", {}, "workflows")


def list_dir_names(repo: str, path: str) -> list[str]:
    """列出仓库某目录下的文件名；目录不存在时返回空列表。"""
    try:
        raw = run(["api", _api_url(repo, f"contents/{path}")])
    except GhError as exc:
        if http_status(str(exc)) == 404:
            return []
        raise
    try:
        items = json.loads(raw)
    except json.JSONDecodeError as exc:
        raise GhError(["gh", "api", f"contents/{path}"], 1, f"返回非 JSON 响应: {exc}") from exc
    if not isinstance(items, list):
        return []
    return [
        str(item["name"])
        for item in items
        if isinstance(item, dict) and item.get("type") == "file" and item.get("name")
    ]


def list_runs(repo: str, limit: int | None = None) -> list[dict[str, Any]]:
    """枚举 workflow run（最新在前，自动翻页）；limit 只保留最近 N 条。"""
    items = _api_pages(repo, "actions/runs", {}, "workflow_runs")
    return items[:limit] if limit is not None else items


def download_run_log(repo: str, run_id: int, dest: Path) -> None:
    """下载单个 run 的日志 zip。

    接口返回 302 到签名 URL，gh 自动跟随；下载后校验 zip 魔数，防止空响应伪成功。
    """
    dest.parent.mkdir(parents=True, exist_ok=True)
    data = run_bytes(["api", _api_url(repo, f"actions/runs/{run_id}/logs")])
    if not data.startswith(b"PK\x03\x04"):
        raise GhError(["gh", "api", f"actions/runs/{run_id}/logs"], 1, "下载结果不是有效的 zip")
    dest.write_bytes(data)


def http_status(text: str) -> int | None:
    """从错误信息中解析 HTTP 状态码；无法解析时返回 None。

    典型用途：区分「日志超过保留期」的 404/410 与网络等其他错误。
    """
    match = _HTTP_STATUS_RE.search(text)
    return int(match.group(1)) if match else None
