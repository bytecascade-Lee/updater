"""git 命令封装：只负责调用与解析，不做环境嗅探，也不决定业务含义。

失败一律抛 [`GitError`]（[`ProcessError`] 的子类），由调用方翻译成用户可读的提示。
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

from cli import _process


class GitError(_process.ProcessError):
    """git 命令失败。"""


def run(args: Sequence[str], cwd: Path | None = None) -> str:
    """执行任意 git 子命令，返回去除首尾空白的 stdout。"""
    try:
        return _process.run(["git", *args], cwd=cwd).stdout.strip()
    except _process.ProcessError as exc:
        raise GitError(exc.argv, exc.returncode, exc.detail) from exc


def is_repo(cwd: Path | None = None) -> bool:
    """当前目录是否在 git 仓库内。"""
    try:
        run(["rev-parse", "--git-dir"], cwd)
    except GitError:
        return False
    return True


def rev_parse(ref: str, cwd: Path | None = None) -> str:
    """把 ref（tag / 短 hash / 分支）解析为对象 hash；无法解析时抛 GitError。"""
    return run(["rev-parse", ref], cwd)


def head_hash(*, short: bool = False, cwd: Path | None = None) -> str:
    """HEAD 的 commit hash；short=True 取短 hash。"""
    return run(["rev-parse", "--short", "HEAD"] if short else ["rev-parse", "HEAD"], cwd)


def branch(cwd: Path | None = None) -> str:
    """当前分支名；detached HEAD 时返回 detached@<tag> 或 detached@<短 hash>。"""
    name = run(["rev-parse", "--abbrev-ref", "HEAD"], cwd)
    if name != "HEAD":
        return name
    try:
        tag = run(["describe", "--tags", "--exact-match"], cwd)
    except GitError:
        return f"detached@{head_hash(short=True, cwd=cwd)}"
    return f"detached@{tag}"


def commit_count(cwd: Path | None = None) -> int:
    """从初始提交到 HEAD 的提交总数。"""
    return int(run(["rev-list", "--count", "HEAD"], cwd))


def head_commit_time(cwd: Path | None = None) -> str:
    """HEAD 的提交时间（committer date，ISO 8601）。"""
    return run(["log", "-1", "--format=%cd", "--date=iso8601-strict"], cwd)


def tags(cwd: Path | None = None) -> list[str]:
    """全部 tag，按创建时间从新到旧。"""
    return [line for line in run(["tag", "--sort=-creatordate"], cwd).splitlines() if line]


def latest_tag(cwd: Path | None = None) -> str | None:
    """最新的 tag；没有任何 tag 时返回 None。"""
    found = tags(cwd)
    return found[0] if found else None


def ls_remote(url: str, ref: str, cwd: Path | None = None) -> str | None:
    """查询远端 ref 的 hash；ref 不存在或无法连接时返回 None。

    供轮询使用：不抛异常，调用方按"还没同步到"处理。
    """
    proc = _process.run(["git", "ls-remote", url, ref], cwd=cwd, check=False)
    if proc.returncode != 0:
        return None
    return proc.stdout.strip() or None


def build_info(cwd: Path | None = None) -> str:
    """构建信息字符串：``<branch>.<提交数>.<短哈希>``，分支名中的 ``/`` 换成 ``-``。"""
    name = branch(cwd).replace("/", "-")
    return f"{name}.{commit_count(cwd)}.{head_hash(short=True, cwd=cwd)}"


@dataclass(frozen=True)
class Commit:
    """一条提交记录。"""

    full_hash: str
    short_hash: str
    timestamp: int
    time: str
    subject: str
    body: str


def commit_range(start: str | None = None, end: str | None = None, cwd: Path | None = None) -> list[Commit]:
    """按范围取提交（start 不含、end 含），按时间升序返回。

    start 为 None 时从初始提交开始；end 为 None 时到 HEAD 结束。
    """
    if start is None:
        spec = "--root" if end is None else end
    elif end is None:
        spec = f"{start}..HEAD"
    else:
        spec = f"{start}..{end}"

    fmt = "%H%x00%h%x00%ct%x00%ci%x00%s%x00%b%x01"
    raw = run(["log", spec, f"--pretty=format:{fmt}", "--reverse"], cwd)

    commits: list[Commit] = []
    for block in raw.rstrip("\x01").split("\x01"):
        if not block:
            continue
        parts = block.split("\x00")
        if len(parts) < 6:
            continue
        full_hash, short_hash, timestamp, time, subject, body = parts[:6]
        commits.append(
            Commit(
                full_hash=full_hash,
                short_hash=short_hash,
                timestamp=int(timestamp),
                time=time,
                subject=subject.strip(),
                body=body.strip(),
            )
        )
    commits.sort(key=lambda c: c.timestamp)
    return commits
