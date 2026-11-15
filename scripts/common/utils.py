"""通用小工具：文件哈希、体积格式化、时间与 JSON 读写。

只放与业务无关的纯函数，避免每个入口各写一份。
"""

from __future__ import annotations

import datetime
import hashlib
import json
from pathlib import Path
from typing import Any

_CHUNK = 1024 * 1024


def sha256_of(path: Path) -> str:
    """计算文件 sha256（分块读取，避免把大文件整体读进内存）。"""
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(_CHUNK), b""):
            digest.update(chunk)
    return digest.hexdigest()


def human_size(num_bytes: int) -> str:
    """把字节数格式化为人类可读的体积。"""
    size = float(num_bytes)
    for unit in ("B", "KB", "MB", "GB"):
        if size < 1024 or unit == "GB":
            return f"{size:.1f} {unit}"
        size /= 1024
    return f"{size:.1f} GB"


def now_iso() -> str:
    """当前本地时间（带时区）的 ISO 8601 字符串。"""
    return datetime.datetime.now().astimezone().isoformat()


def write_json(path: Path, data: Any) -> None:
    """以 2 空格缩进、保留中文的方式写 JSON，文件末尾带换行。"""
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(data, ensure_ascii=False, indent=2) + "\n"
    path.write_text(text, encoding="utf-8")


def read_json(path: Path) -> Any:
    """读取 JSON 文件。"""
    return json.loads(path.read_text(encoding="utf-8"))
