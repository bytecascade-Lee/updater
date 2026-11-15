"""项目级常量：只放事实，不放逻辑。"""

from __future__ import annotations

from pathlib import Path

# 仓库根目录：scripts/common/constant.py → parents[2]
ROOT = Path(__file__).resolve().parents[2]

APP_NAME = "updater"
"""产物名与应用名（产物名形如 updater-<版本>-<os>-<arch>.exe）。"""

ENTRY_PACKAGE = "./cmd/updater"
"""go build 的入口包。"""

RELEASE_NOTES = "RELEASE_NOTES.md"
"""发布说明来源文件，publish 时按 ``## <版本>`` 取章节。"""

MANIFEST_EXAMPLE = "latest-example.json"
"""自动更新清单的样例文件，清单结构以它为准。"""

CONFIG_SCHEMA = "config.schema.json"
CONFIG_EXAMPLE = "example.json"

DEFAULT_OUTPUT = ROOT / "release" / "Local"
"""本地构建产物根目录（内部再按完整版本号分目录）。"""

DEFAULT_ASSETS_DIR = Path("assets")
"""发布时收集产物的目录（CI 由 download-artifact 落到这里）。"""

CONFIG_SCHEMA_VERSION = 3
"""更新清单的 schemaVersion，含义是"该版本更新器支持的最高配置版本"。

必须与 ``internal/config/loader.go`` 的 ``SupportedConfigVersion`` 一致：写清单的地方
不直接解析 Go 源码，改由 check.py 核对两处，漂移即失败。
"""

CNB_REPO_DEFAULT = "ordinary-glory/updater"
"""CNB 仓库路径，可用环境变量 CNB_REPO 覆盖。"""

CNB_TAG_SYNC_TIMEOUT = 300
"""等待 sync-mirrors 把 tag 同步到 CNB 的超时（秒）。"""
