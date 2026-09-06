#!/usr/bin/env python3
"""
下载 GitHub Actions workflow run 的运行日志（zip），按 workflow 分目录归档。

目录结构（默认输出 release/CI-CD/logs/）：
    release/CI-CD/logs/
    ├── Release/
    │   ├── Release#4-34004489264.zip
    │   └── Release#3-33312690776.zip
    └── Sync Mirrors/
        └── Sync Mirrors#13-34004489242.zip

命名规则：
    <workflow 显示名>#<run 序号>-<run 数据库 ID>.zip
    - run 序号：该 workflow 内递增的 run_number（对应 Actions 页 Release #N）
    - run 数据库 ID：下载日志使用的编号，全局唯一

特性：
    - 幂等：目标 zip 已存在则跳过（增量同步），--force 强制重下
    - 容错：单条失败（日志过期 404/410、进行中无日志等）记 WARNING 继续，
      结尾汇总各 workflow 的成功 / 跳过 / 失败数
    - 预检 gh 登录，未登录给出明确指引

前置条件：
    - 已安装并登录 GitHub CLI（gh auth login，或导出 GH_TOKEN）
    - 仓库以 "owner/repo" 形式可用；未传 --repo 时按
      GITHUB_REPOSITORY 环境变量 → git remote(github → origin) 顺序解析

用法:
    uv run python scripts/download_ci_logs.py                    # 全量增量下载
    uv run python scripts/download_ci_logs.py --workflow Release
    uv run python scripts/download_ci_logs.py --since 2026-09-01 --dry-run
    uv run python scripts/download_ci_logs.py --repo bytecascade-Lee/updater --force
"""

import argparse
import os
import re
import sys
import time
from collections import OrderedDict
from pathlib import Path
from typing import Dict, List, Optional

from common import git, gh
from common.logger import log

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_OUT = ROOT / "release" / "CI-CD" / "logs"

# 解析 git remote URL 中的 owner/repo（支持 https 与 git@github.com: 两种形式）
_REPO_RE = re.compile(r"github\.com[:/]([^/:]+)/([^/.]+?)(?:\.git)?/?$")


def fail(message: str) -> None:
    log("ERROR", message)
    raise SystemExit(1)


def repo_from_url(url: str) -> Optional[str]:
    """从 git remote URL 提取 owner/repo；非 GitHub 地址返回 None"""
    match = _REPO_RE.search(url)
    return f"{match.group(1)}/{match.group(2)}" if match else None


def resolve_repo(repo_arg: Optional[str]) -> str:
    """解析目标仓库：--repo > GITHUB_REPOSITORY > git remote(github → origin)"""
    if repo_arg:
        return repo_arg

    env_repo = os.environ.get("GITHUB_REPOSITORY")
    if env_repo:
        return env_repo

    for remote in ("github", "origin"):
        try:
            url = git.git(["remote", "get-url", remote], cwd=ROOT)
        except git.GitError:
            continue
        repo = repo_from_url(url)
        if repo:
            log("INFO", f"从 git remote {remote} 解析到仓库: {repo}")
            return repo

    fail(
        "无法确定目标仓库。请通过 --repo owner/repo 指定，"
        "或设置 GITHUB_REPOSITORY 环境变量 / 配置 github 远端。"
    )


def sanitize_dir_name(name: str) -> str:
    """workflow 显示名用作目录名；替换 Windows 路径非法字符"""
    cleaned = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "_", name).strip().rstrip(". ")
    return cleaned or "unknown-workflow"


def should_include_run(run: Dict, args: argparse.Namespace) -> bool:
    """按 --workflow / 状态 / --since 过滤单个 run"""
    if args.workflow and run.get("name") not in args.workflow:
        return False
    if not args.include_running and run.get("status") != "completed":
        return False
    if args.since:
        created = run.get("created_at") or ""
        if created[:10] < args.since:
            return False
    return True


def group_runs(runs: List[Dict]) -> "OrderedDict[str, List[Dict]]":
    """按 workflow 显示名分组，组内按 run 序号升序（保持最新记录在末尾）"""
    groups: "OrderedDict[str, List[Dict]]" = OrderedDict()
    for run in runs:
        name = run.get("name") or "unknown"
        groups.setdefault(name, []).append(run)
    for items in groups.values():
        items.sort(key=lambda r: r.get("run_number") or 0)
    return groups


def main() -> None:
    parser = argparse.ArgumentParser(
        description="下载 GitHub Actions workflow run 日志并归档到 release/CI-CD/logs",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=(
            "示例:\n"
            "  uv run python scripts/download_ci_logs.py\n"
            "  uv run python scripts/download_ci_logs.py --workflow Release\n"
            "  uv run python scripts/download_ci_logs.py --since 2026-09-01 --dry-run\n"
        ),
    )
    parser.add_argument("--repo", help="目标仓库 owner/repo（缺省自动解析）")
    parser.add_argument(
        "--workflow", action="append", default=[], metavar="NAME",
        help="只处理指定显示名的 workflow（如 Release），可重复传参；缺省为全部",
    )
    parser.add_argument("--out", default=str(DEFAULT_OUT), help="输出根目录（默认 release/CI-CD/logs）")
    parser.add_argument(
        "--since", metavar="YYYY-MM-DD",
        help="只处理该日期（含）之后触发的 run",
    )
    parser.add_argument(
        "--include-running", action="store_true",
        help="包含未完成的 run（默认只下 status=completed）",
    )
    parser.add_argument("--limit", type=int, help="只取最近 N 条 run（仓库维度）")
    parser.add_argument(
        "--interval", type=float, default=0.2, metavar="SEC",
        help="每次下载间隔秒数，避免触发限流（默认 0.2）",
    )
    parser.add_argument("--force", action="store_true", help="覆盖已存在的 zip")
    parser.add_argument("--dry-run", action="store_true", help="只打印将执行的动作，不落盘")

    args = parser.parse_args()
    out_root = Path(args.out)

    repo = resolve_repo(args.repo)
    log("INFO", f"目标仓库: {repo}")
    log("INFO", f"输出目录: {out_root}")

    # 枚举 run 列表本身需要网络与鉴权，预检无条件执行
    try:
        gh.require_auth()
    except gh.GhAuthError as e:
        fail(str(e))
    log("INFO", "gh 鉴权预检通过")

    # 枚举全部 run（最新在前），再做过滤与分组
    log("INFO", "正在枚举 workflow runs ...")
    runs = gh.list_runs(repo, limit=args.limit)
    if args.workflow:
        log("INFO", f"已过滤 workflow: {', '.join(args.workflow)}")
    if args.since:
        log("INFO", f"已过滤起始日期: {args.since}")
    if not args.include_running:
        skipped_running = sum(1 for r in runs if r.get("status") != "completed")
        if skipped_running:
            log("INFO", f"跳过 {skipped_running} 条未完成的 run（可用 --include-running 包含）")

    selected = [r for r in runs if should_include_run(r, args)]
    groups = group_runs(selected)
    if not groups:
        fail("没有符合条件（含日期/状态/workflow 过滤）的 run")

    log("INFO", f"共 {len(selected)} 条 run 待处理，按 {len(groups)} 个 workflow 分组")
    if args.workflow:
        found = {g for g in groups}
        missing = sorted(set(args.workflow) - found)
        for name in missing:
            log("WARNING", f"未找到名为 {name!r} 的 workflow run")

    totals = {"downloaded": 0, "skipped": 0, "failed": 0, "expired": 0}
    for wf_name, wf_runs in groups.items():
        wf_dir = out_root / sanitize_dir_name(wf_name)
        stats = {"downloaded": 0, "skipped": 0, "failed": 0, "expired": 0}
        log("INFO", f"--- workflow: {wf_name}（{len(wf_runs)} 条）---")

        for run in wf_runs:
            run_id = run.get("id")
            number = run.get("run_number")
            fname = f"{wf_name}#{number}-{run_id}.zip"
            dest = wf_dir / fname
            verb = "跳过（已存在）" if dest.exists() and not args.force else "下载"
            log("INFO", f"[{verb}] {dest}")

            if dest.exists() and not args.force:
                stats["skipped"] += 1
                continue
            if args.dry_run:
                stats["downloaded"] += 1
                continue

            try:
                gh.download_run_log(repo, run_id, dest)
                stats["downloaded"] += 1
            except gh.GhError as e:
                code = gh.http_status(e)
                if code in (404, 410):
                    stats["expired"] += 1
                    log("WARNING", f"{fname}: 日志不可用（HTTP {code}，可能超过保留期或尚未生成）")
                else:
                    stats["failed"] += 1
                    log("ERROR", f"{fname}: 下载失败: {e}")
                continue

            if args.interval > 0 and not args.dry_run:
                time.sleep(args.interval)

        log("INFO", f"--- {wf_name}: 下载 {stats['downloaded']} / 跳过 {stats['skipped']}"
                    f" / 过期 {stats['expired']} / 失败 {stats['failed']} ---")
        for key in totals:
            totals[key] += stats[key]

    if args.dry_run:
        log("INFO", f"[dry-run] 将下载 {totals['downloaded']} 条日志，未实际落盘")
    else:
        log("INFO", f"完成：下载 {totals['downloaded']} / 跳过 {totals['skipped']}"
                    f" / 过期 {totals['expired']} / 失败 {totals['failed']}"
                    f" → {out_root}")
        if totals["failed"]:
            sys.exit(2)


if __name__ == "__main__":
    main()
