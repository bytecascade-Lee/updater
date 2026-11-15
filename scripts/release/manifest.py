"""更新清单的落盘。

清单结构由 common.entity.manifest 定义（含全量断言），这里只负责"写到哪里"。
两个发布平台各一份：结构相同，附件直链不同。
"""

from __future__ import annotations

from pathlib import Path

from common.entity.manifest import Manifest
from common.logger import log
from common.utils import write_json

GITHUB_MANIFEST = "latest-github.json"
CNB_MANIFEST = "latest-cnb.json"


def write(path: Path, manifest: Manifest) -> None:
    """把清单写为 JSON（2 空格缩进，保留中文）。"""
    write_json(path, manifest.to_dict())
    log("INFO", f"已生成 {path.name}")
