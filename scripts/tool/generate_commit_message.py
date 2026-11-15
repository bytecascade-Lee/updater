#!/usr/bin/env python3
"""生成变更日志（Markdown）：按 git 范围汇总提交，用于整理 CHANGELOG / 发布说明。

用法:
    uv run python scripts/tool/generate_commit_message.py            # 最新 tag..HEAD（无 tag 则全部）
    uv run python scripts/tool/generate_commit_message.py -a         # 全部提交
    uv run python scripts/tool/generate_commit_message.py -s v0.1.0  # v0.1.0..HEAD（不含 v0.1.0）
    uv run python scripts/tool/generate_commit_message.py -e v0.2.0  # 初始提交..v0.2.0（含）
    uv run python scripts/tool/generate_commit_message.py -s v0.1.0 -e v0.2.0

输出到 docs/changes/<范围>.md（该目录不入库，仅本地留存）。
"""

from __future__ import annotations

import argparse
import sys
from datetime import datetime
from pathlib import Path

# 以 `python scripts/tool/xxx.py` 直接运行时，把 scripts/ 放回 sys.path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from cli import git  # noqa: E402
from common import constant  # noqa: E402
from common.logger import log  # noqa: E402

OUT_DIR = constant.ROOT / "docs" / "changes"


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="生成 Git 变更日志 (Change Log)",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=(
            "示例:\n"
            "  %(prog)s                         # 最新 tag..HEAD（无 tag 则全部）\n"
            "  %(prog)s -a                      # 全部提交\n"
            "  %(prog)s -s v0.1.0               # v0.1.0..HEAD（不含 v0.1.0）\n"
            "  %(prog)s -e v0.2.0               # 初始提交..v0.2.0（含）\n"
            "  %(prog)s -s v0.1.0 -e v0.2.0     # v0.1.0..v0.2.0\n"
        ),
    )
    parser.add_argument("-a", "--all", action="store_true", help="生成所有提交（忽略 -s/-e）")
    parser.add_argument("-s", "--start", help="起始标签/commit（不含自身）")
    parser.add_argument("-e", "--end", help="结束标签/commit（含自身）")
    return parser.parse_args(argv)


def _safe(name: str) -> str:
    return name.replace("/", "_").replace(" ", "_")


def output_filename(start: str | None, end: str | None, all_mode: bool) -> str:
    """按范围推导文件名：<起点>-to-<终点>.md。"""
    if all_mode:
        return "root-to-HEAD.md"
    if start is not None and end is not None:
        return f"{_safe(start)}-to-{_safe(end)}.md"
    if start is not None:
        return f"{_safe(start)}-to-HEAD.md"
    if end is not None:
        return f"root-to-{_safe(end)}.md"
    latest = git.latest_tag(cwd=constant.ROOT)
    return f"{_safe(latest)}-to-HEAD.md" if latest else "root-to-HEAD.md"


def render(commits: list[git.Commit], start: str | None, end: str | None) -> str:
    """生成 Markdown 正文。"""
    start_desc = start or "root"
    end_desc = end or "HEAD"
    lines = [
        "# 变更日志 (Change Log)\n",
        f"**生成时间**: {datetime.now().strftime('%Y-%m-%d %H:%M:%S %Z')}\n",
        f"**当前分支**: {git.branch(cwd=constant.ROOT)}\n",
        f"**版本范围**: {start_desc} → {end_desc}\n",
        f"**提交总数**: {len(commits)}\n",
        "\n---\n",
    ]

    if not commits:
        lines.append("\n## 无新提交\n")
        lines.append(f"\n在范围 `{start_desc} → {end_desc}` 内没有新的变更。\n")
        return "".join(lines)

    lines.append("\n## 提交列表\n")
    digits = len(str(len(commits)))
    for index, commit in enumerate(commits, start=1):
        lines.append(f"\n### {index:0{digits}d}-{commit.subject}\n")
        lines.append(f"> Hash: {commit.short_hash}   At: {commit.time}\n")
        if commit.body:
            lines.append(commit.body + "\n")
        if index != len(commits):
            lines.append("\n---\n")
    return "".join(lines)


def main(argv: list[str]) -> None:
    args = parse_args(argv)
    root = constant.ROOT

    if not git.is_repo(cwd=root):
        log("ERROR", f"当前目录不是 Git 仓库: {root}")
        raise SystemExit(1)

    all_mode = bool(args.all)
    start: str | None = None if all_mode else args.start
    end: str | None = None if all_mode else args.end

    # 校验引用的 tag / commit 是否存在
    for ref in (start, end):
        if ref is None:
            continue
        try:
            git.rev_parse(ref, cwd=root)
        except git.GitError:
            log("ERROR", f"无法解析 {ref!r}，请确认标签或 commit hash 是否存在")
            raise SystemExit(1) from None

    if not all_mode and start is None and end is None:
        latest = git.latest_tag(cwd=root)
        if latest:
            log("INFO", f"使用最新标签: {latest}")
            start = latest
        else:
            log("INFO", "未找到任何标签，从初始提交开始")

    log("INFO", f"范围: {start or 'root'} → {end or 'HEAD'}")
    commits = git.commit_range(start, end, cwd=root)
    log("INFO", f"共找到 {len(commits)} 个提交")

    path = OUT_DIR / output_filename(start, end, all_mode)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(render(commits, start, end), encoding="utf-8")
    log("INFO", f"已保存: {path}")


if __name__ == "__main__":
    main(sys.argv[1:])
