#!/usr/bin/env python3
"""下载 GitHub Actions workflow run 的运行日志（zip），按 workflow 分目录归档。

目录结构（默认输出 release/CI-CD/logs/）：
    release/CI-CD/logs/
    ├── Release/
    │   ├── Release#4-34004489264.zip
    │   └── Release#3-33312690776.zip
    └── Sync Mirrors/
        └── Sync Mirrors#13-34004489242.zip

命名规则：``<workflow 显示名>#<run 序号>-<run 数据库 ID>.zip``

特性：
    - 幂等：目标 zip 已存在则跳过（增量同步），--force 强制重下
    - 容错：单条失败（日志过期 404/410、进行中无日志等）记 WARNING 继续，结尾汇总
    - 预检 gh 登录，未登录给出明确指引
    - 默认只处理 .github/workflows 下真实 workflow 的 run；GitHub 内部自动 workflow
      （如 Dependency Graph）默认跳过，--include-gh-runs 可放开

用法:
    uv run python scripts/tool/download_actions_logs.py
    uv run python scripts/tool/download_actions_logs.py --workflow Release
    uv run python scripts/tool/download_actions_logs.py --since 2026-09-01 --dry-run
"""

from __future__ import annotations

import argparse
import os
import re
import sys
import time
from collections import OrderedDict
from pathlib import Path
from typing import Any

# 以 `python scripts/tool/xxx.py` 直接运行时，把 scripts/ 放回 sys.path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from cli import gh, git  # noqa: E402
from common import constant  # noqa: E402
from common.logger import log  # noqa: E402

DEFAULT_OUT = constant.ROOT / "release" / "CI-CD" / "logs"

# 解析 git remote URL 中的 owner/repo（支持 https 与 git@github.com: 两种形式）
_REPO_RE = re.compile(r"github\.com[:/]([^/:]+)/([^/.]+?)(?:\.git)?/?$")


def fail(message: str) -> None:
    log("ERROR", message)
    raise SystemExit(1)


def repo_from_url(url: str) -> str | None:
    """从 git remote URL 提取 owner/repo；非 GitHub 地址返回 None。"""
    match = _REPO_RE.search(url)
    return f"{match.group(1)}/{match.group(2)}" if match else None


def resolve_repo(repo_arg: str | None) -> str:
    """解析目标仓库：--repo > GITHUB_REPOSITORY > git remote(github → origin)。"""
    if repo_arg:
        return repo_arg

    env_repo = os.environ.get("GITHUB_REPOSITORY")
    if env_repo:
        return env_repo

    for remote in ("github", "origin"):
        try:
            url = git.run(["remote", "get-url", remote], cwd=constant.ROOT)
        except git.GitError:
            continue
        repo = repo_from_url(url)
        if repo:
            log("INFO", f"从 git remote {remote} 解析到仓库: {repo}")
            return repo

    fail("无法确定目标仓库。请通过 --repo owner/repo 指定，或设置 GITHUB_REPOSITORY 环境变量 / 配置 github 远端。")
    raise AssertionError("unreachable")


def sanitize_dir_name(name: str) -> str:
    """workflow 显示名用作目录名；替换 Windows 路径非法字符。"""
    cleaned = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "_", name).strip().rstrip(". ")
    return cleaned or "unknown-workflow"


def should_include_run(run: dict[str, Any], args: argparse.Namespace) -> bool:
    """按 --workflow / 状态 / --since 过滤单个 run。"""
    if args.workflow and run.get("wf_display") not in args.workflow:
        return False
    if not args.include_running and run.get("status") != "completed":
        return False
    if args.since:
        created = run.get("created_at") or ""
        if created[:10] < args.since:
            return False
    return True


def group_runs(runs: list[dict[str, Any]]) -> "OrderedDict[str, list[dict[str, Any]]]":
    """按 workflow 显示名（wf_display）分组，组内按 run 序号升序。"""
    groups: OrderedDict[str, list[dict[str, Any]]] = OrderedDict()
    for run in runs:
        name = run.get("wf_display") or "unknown"
        groups.setdefault(name, []).append(run)
    for items in groups.values():
        items.sort(key=lambda r: r.get("run_number") or 0)
    return groups


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="下载 GitHub Actions workflow run 日志并归档到 release/CI-CD/logs",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=(
            "示例:\n"
            "  uv run python scripts/tool/download_actions_logs.py\n"
            "  uv run python scripts/tool/download_actions_logs.py --workflow Release\n"
            "  uv run python scripts/tool/download_actions_logs.py --since 2026-09-01 --dry-run\n"
        ),
    )
    parser.add_argument("--repo", help="目标仓库 owner/repo（缺省自动解析）")
    parser.add_argument(
        "--workflow",
        action="append",
        default=[],
        metavar="NAME",
        help="只处理指定显示名的 workflow（如 Release），可重复传参；缺省为全部",
    )
    parser.add_argument("--out", default=str(DEFAULT_OUT), help="输出根目录（默认 release/CI-CD/logs）")
    parser.add_argument("--since", metavar="YYYY-MM-DD", help="只处理该日期（含）之后触发的 run")
    parser.add_argument("--include-running", action="store_true", help="包含未完成的 run（默认只下 status=completed）")
    parser.add_argument(
        "--include-gh-runs",
        action="store_true",
        help="也处理 GitHub 内部自动 workflow 的 run（如 Dependency Graph），默认跳过",
    )
    parser.add_argument("--limit", type=int, help="只取最近 N 条 run（仓库维度）")
    parser.add_argument(
        "--interval",
        type=float,
        default=0.2,
        metavar="SEC",
        help="每次下载间隔秒数，避免触发限流（默认 0.2）",
    )
    parser.add_argument("--force", action="store_true", help="覆盖已存在的 zip")
    parser.add_argument("--dry-run", action="store_true", help="只打印将执行的动作，不落盘")
    return parser


def resolve_real_workflow_ids(repo: str, workflows: list[dict[str, Any]]) -> set[Any]:
    """用 .github/workflows 的真实文件做白名单，排除 GitHub 内部自动 workflow。

    workflows API 同样包含内部自动 workflow（如 Dependency Graph，其 run 的 name 是
    "Graph Update: ..." 这类更新标题而非 workflow 名），因此不能只信 API。
    """
    wf_name_by_id = {w["id"]: w["name"] for w in workflows}
    if not wf_name_by_id:
        log("WARNING", "workflows API 未返回任何 workflow，退化为不过滤")
        return set()

    try:
        wf_files = set(gh.list_dir_names(repo, ".github/workflows"))
    except gh.GhError as exc:
        log("WARNING", f"读取 .github/workflows 目录失败，本次不过滤内部 workflow: {exc}")
        return set(wf_name_by_id)
    if not wf_files:
        log("WARNING", ".github/workflows 目录为空或无交集，本次不过滤内部 workflow")
        return set(wf_name_by_id)

    paths = {f".github/workflows/{name}" for name in wf_files}
    real_ids = {w["id"] for w in workflows if w.get("path") in paths}
    if not real_ids:
        log("WARNING", "workflows API 路径与 .github/workflows 文件无交集，退化为不过滤")
        return set(wf_name_by_id)
    return real_ids


def main() -> None:
    args = build_parser().parse_args()
    out_root = Path(args.out)

    repo = resolve_repo(args.repo)
    log("INFO", f"目标仓库: {repo}")
    log("INFO", f"输出目录: {out_root}")

    # 枚举 run 本身需要网络与鉴权，预检无条件执行
    try:
        gh.require_auth()
    except gh.GhAuthError as exc:
        fail(str(exc))
    log("INFO", "gh 鉴权预检通过")

    log("INFO", "正在枚举 workflow runs ...")
    runs = gh.list_runs(repo, limit=args.limit)

    workflows = gh.list_workflows(repo)
    real_wf_ids = resolve_real_workflow_ids(repo, workflows)
    wf_name_by_id = {w["id"]: w["name"] for w in workflows}

    kept: list[dict[str, Any]] = []
    skipped_internal = 0
    for run in runs:
        wf_id = run.get("workflow_id")
        run["wf_display"] = wf_name_by_id.get(wf_id) or run.get("name") or "unknown"
        if not args.include_gh_runs and wf_id not in real_wf_ids:
            skipped_internal += 1
            continue
        kept.append(run)
    runs = kept
    if skipped_internal:
        log(
            "INFO",
            f"跳过 {skipped_internal} 条 GitHub 内部自动 workflow 的 run"
            "（如 Dependency Graph，可用 --include-gh-runs 放开）",
        )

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
        missing = sorted(set(args.workflow) - set(groups))
        for name in missing:
            log("WARNING", f"未找到名为 {name!r} 的 workflow run")

    totals = {"downloaded": 0, "skipped": 0, "failed": 0, "expired": 0}
    for wf_name, wf_runs in groups.items():
        # 目录与文件名统一用 sanitize 后的安全名，避免 `:` `/` 等字符导致 mkdir / 写文件失败
        safe = sanitize_dir_name(wf_name)
        wf_dir = out_root / safe
        stats = {"downloaded": 0, "skipped": 0, "failed": 0, "expired": 0}
        log("INFO", f"--- workflow: {wf_name}（{len(wf_runs)} 条）---")

        for run in wf_runs:
            run_id = run.get("id")
            number = run.get("run_number")
            if run_id is None or number is None:
                stats["failed"] += 1
                log("ERROR", f"{wf_name}: run 缺 id/run_number 字段，跳过（{run}）")
                continue

            dest = wf_dir / f"{safe}#{number}-{run_id}.zip"
            verb = "跳过（已存在）" if dest.exists() and not args.force else "下载"
            log("INFO", f"[{verb}] {dest}")

            if dest.exists() and not args.force:
                stats["skipped"] += 1
                continue
            if args.dry_run:
                stats["downloaded"] += 1
                continue

            try:
                gh.download_run_log(repo, int(run_id), dest)
                stats["downloaded"] += 1
            except Exception as exc:  # noqa: BLE001 —— 单条失败绝不中断批次
                if isinstance(exc, gh.GhError):
                    code = gh.http_status(str(exc))
                    if code in (404, 410):
                        stats["expired"] += 1
                        log("WARNING", f"{dest.name}: 日志不可用（HTTP {code}，可能超过保留期或尚未生成）")
                        continue
                stats["failed"] += 1
                log("ERROR", f"{dest.name}: 下载失败: {exc}")
                continue

            if args.interval > 0:
                time.sleep(args.interval)

        log(
            "INFO",
            f"--- {wf_name}: 下载 {stats['downloaded']} / 跳过 {stats['skipped']}"
            f" / 过期 {stats['expired']} / 失败 {stats['failed']} ---",
        )
        for key in totals:
            totals[key] += stats[key]

    if args.dry_run:
        log("INFO", f"[dry-run] 将下载 {totals['downloaded']} 条日志，未实际落盘")
        return

    log(
        "INFO",
        f"完成：下载 {totals['downloaded']} / 跳过 {totals['skipped']}"
        f" / 过期 {totals['expired']} / 失败 {totals['failed']} → {out_root}",
    )
    if totals["failed"]:
        sys.exit(2)


if __name__ == "__main__":
    main()
