"""发布说明提取：从 RELEASE_NOTES.md 取 ``## <版本>`` 章节。"""

from __future__ import annotations

import datetime
import re
from pathlib import Path

from common import constant


def extract(version: str, *, root: Path = constant.ROOT, draft: bool = False) -> str:
    """返回该版本的发布说明正文（Markdown）。

    Args:
        version: 版本号（不带 v），需与 RELEASE_NOTES.md 的 ``## <版本>`` 标题一致。
        root: 工程根目录。
        draft: 草稿发布时不要求写正文，返回占位内容。
    """
    if draft:
        return f"## Draft Release At {datetime.datetime.now()}\n\nComplete the draft here.\n"

    notes_file = root / constant.RELEASE_NOTES
    if not notes_file.exists():
        raise FileNotFoundError(f"发布说明文件不存在: {notes_file}")

    body: list[str] = []
    in_section = False
    for line in notes_file.read_text(encoding="utf-8").splitlines():
        # 跳过导航锚点注解行（[//]: # (@section: ...)），避免混入发布正文
        if re.match(r"^\s*\[\/\/\]:\s*#\s*\(", line):
            continue
        if re.match(rf"^## {re.escape(version)}\s*$", line):
            in_section = True
            continue
        if in_section and re.match(r"^##\s", line):
            break
        if in_section:
            body.append(line)

    if not body:
        raise ValueError(f"{constant.RELEASE_NOTES} 中未找到 '## {version}' 章节")
    return "\n".join(body).rstrip() + "\n"
