"""构建元数据与 ldflags 注入。

Go 侧没有可改写的版本文件，版本号、构建时间、提交信息全部通过 ``-X`` 注入 ``main`` 包的
变量，因此这里是唯一的注入点，变量名必须与 ``cmd/updater/main.go`` 的声明逐字一致。
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from cli import git
from common.utils import now_iso


@dataclass(frozen=True)
class BuildInfo:
    """一次构建的元数据。"""

    version: str
    """注入 ``main.Version`` 的版本串，带前导 v（如 ``v0.3.0``）。"""

    build_time: str
    """构建时间（本地时区 ISO 8601）。"""

    short_hash: str
    commit_count: int
    commit_time: str
    branch: str

    @classmethod
    def collect(cls, version: str, *, cwd: Path) -> BuildInfo:
        """从 git 与当前时间采集构建元数据；version 不带 v 时自动补上。"""
        tagged = version if version.startswith("v") else f"v{version}"
        return cls(
            version=tagged,
            build_time=now_iso(),
            short_hash=git.head_hash(short=True, cwd=cwd),
            commit_count=git.commit_count(cwd),
            commit_time=git.head_commit_time(cwd),
            branch=git.branch(cwd),
        )

    def ldflags(self, *, gui_subsystem: bool) -> str:
        """拼装 ``go build -ldflags`` 的取值。

        Args:
            gui_subsystem: 是否使用 ``-H windowsgui``（双击不弹控制台）。仅 Windows 成立。
        """
        flags = [
            f"-X main.Version={self.version}",
            f"-X main.BuildTime={self.build_time}",
            f"-X main.ShortHash={self.short_hash}",
            f"-X main.GitCommitCount={self.commit_count}",
            f"-X main.GitCommitTime={self.commit_time}",
            # main.go 里声明的是 Branch（不是 GitBranch）：写错名字 linker 不会报错，
            # 只会静默留空，--build-info 的 branch 字段永远是空串。
            f"-X main.Branch={self.branch}",
            "-s",
            "-w",
        ]
        if gui_subsystem:
            flags.append("-H windowsgui")
        return " ".join(flags)
