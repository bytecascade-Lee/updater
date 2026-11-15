"""目标支持矩阵。

Go 的交叉编译很强，但"能编译"并不等于"能发布"。updater 的产物形态与信任链对平台有额外
要求，因此这里不搞"能编译就支持"的推断，而是一张显式矩阵：每个 Target 标注构建约束，
新增平台时只需在 MATRIX 里补一行，入口脚本与发布流程都从这张表取值。

现状（P4 平台结构之前）：

- Windows exe：纯 Go + ``CGO_ENABLED=0``，任意宿主都能交叉编译；
- macOS：产物要 codesign + notarize，只能在 macOS 宿主上完成，且被替换的 .app 必须先签名
  + staple，否则 Gatekeeper 会拒绝启动——所以将来补 darwin 时 host_os 必须是 MACOS；
- Linux：打包要保留可执行位（tar.gz），构建本身可任意宿主，但同样没有消费方。

rollcaller 侧的 macOS / Linux target 目前仍是注释状态，因此矩阵里只有 Windows 两项。
"""

from __future__ import annotations

from dataclasses import dataclass

from common.enums.arch import Arch
from common.enums.os import OS


@dataclass(frozen=True, order=True)
class Target:
    """一个构建目标：操作系统 + 架构。"""

    os: OS
    arch: Arch

    @property
    def slug(self) -> str:
        """产物名与命令行里使用的目标标识，如 ``windows-x86_64``。"""
        return f"{self.os.value}-{self.arch.value}"

    @property
    def goos(self) -> str:
        """对应的 GOOS 取值。"""
        return str(self.os.value)

    @property
    def goarch(self) -> str:
        """对应的 GOARCH 取值。"""
        return self.arch.goarch

    @property
    def suffix(self) -> str:
        """产物扩展名（Windows 为 ``.exe``，其余平台为空）。"""
        return ".exe" if self.os is OS.WINDOWS else ""

    def __str__(self) -> str:
        return self.slug


@dataclass(frozen=True)
class BuildRule:
    """单个目标的构建约束。"""

    host_os: OS | None
    """必须在该宿主上构建；None 表示任意宿主（纯 Go 交叉编译即可）。"""

    note: str = ""
    """约束原因，出错时原样带给用户。"""


MATRIX: dict[Target, BuildRule] = {
    Target(OS.WINDOWS, Arch.X86_64): BuildRule(None, "纯 Go + CGO 关闭，任意宿主可交叉编译"),
    Target(OS.WINDOWS, Arch.ARM64): BuildRule(None, "同上"),
}


def targets() -> list[Target]:
    """全部受支持的目标（顺序即矩阵声明顺序）。"""
    return list(MATRIX)


def parse_target(spec: str) -> Target:
    """把用户输入解析为受支持的目标。

    接受 ``windows-x86_64`` 这类完整标识，也接受裸架构名（``x64`` / ``arm64`` / ``amd64``），
    后者默认按 Windows 解释——本项目当前只有 Windows 产物。
    """
    normalized = spec.strip().lower()
    try:
        target = Target(os=OS.WINDOWS, arch=Arch.parse(normalized))
    except ValueError:
        os_part, separator, arch_part = normalized.partition("-")
        if not separator:
            raise ValueError(f"无法解析的 target: {spec!r}") from None
        try:
            target = Target(os=OS.parse(os_part), arch=Arch.parse(arch_part))
        except ValueError as exc:
            raise ValueError(f"无法解析的 target: {spec!r}（{exc}）") from exc
    if target not in MATRIX:
        raise ValueError(f"不支持的 target: {spec!r}，可选: {', '.join(t.slug for t in MATRIX)} 或 all")
    return target


def resolve(spec: str | None) -> list[Target]:
    """解析 ``--target`` 取值。

    - ``None`` / ``host``：本机架构对应的默认目标；
    - ``all``：矩阵里全部目标；
    - 操作系统名（``windows``）：该平台的全部目标；
    - 其他：见 :func:`parse_target`。
    """
    if spec is None or spec.strip().lower() in {"", "host", "current"}:
        preferred = Target(OS.WINDOWS, Arch.current())
        return [preferred] if preferred in MATRIX else targets()[:1]
    normalized = spec.strip().lower()
    if normalized == "all":
        return targets()
    if normalized in {"windows", "win"}:
        return [t for t in MATRIX if t.os is OS.WINDOWS]
    return [parse_target(normalized)]


def ensure_buildable(target: Target, host: OS) -> None:
    """按矩阵校验 target 能否在 host 上构建，不满足时抛 ValueError。"""
    rule = MATRIX.get(target)
    if rule is None:
        raise ValueError(f"不支持的 target: {target.slug}")
    if rule.host_os is not None and rule.host_os is not host:
        raise ValueError(f"{target.slug} 只能在 {rule.host_os.value} 宿主上构建：{rule.note}")
