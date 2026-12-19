# Updater

[![Quality Gate](https://github.com/bytecascade-Lee/updater/actions/workflows/quality-gate.yaml/badge.svg?branch=develop)](https://github.com/bytecascade-Lee/updater/actions/workflows/quality-gate.yaml)
[![Release](https://img.shields.io/github/v/release/bytecascade-Lee/updater?display_name=tag)](https://github.com/bytecascade-Lee/updater/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows%20x86__64%20%7C%20arm64-0078D6.svg)](#平台支持)

[简体中文](README.md) | [English](README_EN.md)

`updater` 是一个独立的、配置驱动的 Windows 便携应用自动更新器。它不依赖特定应用框架或运行时，适用于任何需要「退出旧进程 → 备份/替换文件 → 启动新进程」的 Windows 便携软件：调用方只需准备好新版本目录和一份 JSON 配置，由 `updater` 完成更新编排与失败恢复。

## 特性

- **单文件可执行**：不引入运行时依赖，不要求目标应用来自某个框架。
- **配置驱动**：一份 JSON 描述等待、替换、备份、启动与恢复策略；支持 JSON Schema。
- **可保留的便携布局**：允许 `source` 位于 `target` 内部（如 `target/data/temp/...`），通过 `preserve` 保护数据、日志与升级暂存目录。
- **失败恢复**：`update` / `launch` 失败时按配置清理并还原备份，并可独立拉起旧版本；两者互不阻塞。
- **灵活启动**：支持直接运行可执行文件或被解释器运行的脚本，支持工作目录、参数、环境变量叠加、分离/等待/限时守护以及输出捕获。
- **严格校验**：版本门、未知字段拒绝、绝对路径与危险目录布局检查，尽量在动手前失败。

## 工作流程

```text
wait  ─▶  update  ─▶  launch  ─▶  （失败时）recovery
```

1. **wait**：等待配置中的旧进程 PID 退出；超时按 `force_kill` 强杀或直接失败。`pids` 为空时跳过。
2. **update**：预检 `source` 目录 → 备份当前目录（如启用）→ `replace` 清理目标（跳过保留路径）或 `overlay` 合并 → 复制新版本。
3. **launch**：按 `launch.execution` 与 `launch.context` 启动新版本，并按 `lifecycle.stay_alive` 决定分离、无限等待或限时守护。
4. **recovery**（仅 `update` / `launch` 失败时）：按 `recovery.restore` 清理并还原备份，按 `recovery.launch` 重新启动旧版本。`wait` 失败不会触发恢复。

失败时退出码：

- `update` 失败：返回 `3`；启用恢复且恢复成功时仍返回 `3`。
- `launch` 失败：返回 `4`；启用恢复且恢复成功时仍返回 `4`。
- 恢复阶段自身出现错误：返回 `5`。
- `wait` 失败：返回 `2`。
- 用法、配置或日志初始化错误：返回 `1`；全部成功返回 `0`。

即使 `recovery.restore` 失败，也会继续尝试 `recovery.launch`；所有恢复动作完成后统一汇总错误。

## 快速开始

`updater.exe` 接收一份配置文件路径，由调用方在下载并解压新版本后生成配置并启动：

```powershell
updater.exe D:\Apps\MyApp\data\temp\update\config\update.json
```

最小配置示例（完整字段见 [examples/config.json](examples/config.json)）：

```json
{
  "$schema": "../resources/config.schema.json",
  "version": 4,
  "update": {
    "source": "D:/Apps/MyApp/data/temp/update/staging/1.1.0",
    "target": "D:/Apps/MyApp",
    "preserve": ["data"]
  },
  "backup": {
    "enabled": true
  },
  "launch": {
    "execution": {
      "path": "D:/Apps/MyApp/MyApp.exe"
    }
  }
}
```

上例中 `source` 位于 `target/data` 内，因此必须由 `preserve` 覆盖，否则清理阶段会删除待复制的新版本。

## 命令行

```text
updater <config.json>
updater <命令> [--json]
```

| 命令 / 选项 | 说明 |
|-------------|------|
| `<config.json>` | 执行更新流程的配置文件路径 |
| `-h`, `--help` | 显示用法、命令与选项 |
| `-v`, `--version` | 输出版本号，如 `0.4.0` |
| `--pubkey` | 输出 `tauri-cli` 签名时使用的公钥 |
| `--build-info` | 输出构建信息（版本、提交、构建时间、目标平台） |
| `--json` | 将命令结果输出为单个 JSON 对象；对 `--help` 无效果 |
| `--` | 停止解析选项，后续参数按配置文件路径处理 |

退出码：

| 退出码 | 含义 |
|--------|------|
| `0` | 更新成功，或命令执行成功 |
| `1` | 用法错误、配置错误、日志初始化错误或命令失败 |
| `2` | `wait` 阶段失败 |
| `3` | `update` 阶段失败（含恢复成功） |
| `4` | `launch` 阶段失败（含恢复成功） |
| `5` | `recovery` 阶段失败 |

## 配置

- 结构版本：`4`。版本不匹配会在严格解析前直接报错，并区分「配置过旧」与「请升级更新器」。
- JSON Schema：[resources/config.schema.json](resources/config.schema.json)（Draft 2020-12）
- 完整示例：[examples/config.json](examples/config.json)
- 配置文件按 UTF-8 解析，**拒绝未知字段**；所有路径字段除 `update.preserve` 外必须使用绝对路径。

### 顶层字段

| 字段 | 必填 | 说明 |
|------|------|------|
| `$schema` | 否 | JSON Schema 关联路径，仅供编辑器使用 |
| `version` | 是 | 配置结构版本，当前必须为 `4` |
| `runtime` | 否 | 更新器自身的界面与日志设置 |
| `wait` | 否 | 等待旧进程退出的策略 |
| `update` | 是 | 核心文件替换设置 |
| `backup` | 否 | 更新前备份设置 |
| `launch` | 是 | 新进程启动设置 |
| `recovery` | 否 | 失败后的恢复策略 |

### `runtime`

| 字段 | 默认值 | 说明 |
|------|--------|------|
| `headless` | `false` | `true` 时禁用进度行与控制台日志，且无控制台时不新建窗口；`false` 时配置加载后若仍无可用输出，会新建控制台窗口 |
| `log.file` | 无 | 日志文件或目录的绝对路径；省略 / `null` / 空串表示不写文件。指向目录或以分隔符结尾时自动生成带 UTC 时间戳的日志文件名 |
| `log.level.console` | `"info"` | 控制台最低日志级别 |
| `log.level.file` | `"info"` | 文件最低日志级别 |

日志级别可写 `trace`、`debug`、`info`、`warn`、`error`、`off`（也接受 `warning` 与数字 `0..5`，大小写不敏感；空串按 `info`）。

### `wait`

| 字段 | 默认值 | 说明 |
|------|--------|------|
| `pids` | `[]` | 需要等待退出的旧进程 PID；空数组跳过等待；PID 必须为正整数 |
| `timeout` | `5000` | 等待超时（毫秒） |
| `force_kill` | `false` | 超时后是否强制结束仍存活的进程；`false` 时超时直接失败 |
| `interval` | `250` | 轮询间隔（毫秒）；`0` 使用默认值 |

### `update`

| 字段 | 必填/默认 | 说明 |
|------|-----------|------|
| `source` | 必填 | 新版本目录绝对路径；运行时必须存在且为目录 |
| `target` | 必填 | 待更新目录绝对路径；不能是卷根目录 |
| `mode` | `"replace"` | `replace`：先清理未保留内容再复制；`overlay`：不清理，直接覆盖合并 |
| `preserve` | `[]` | 相对 `target` 的保留路径列表，如 `"data"`、`"data/logs"`；不能为空、不能是绝对路径、不能包含 `.` / `..` 等特殊段 |

`preserve` 语义：清理与备份会跳过这些路径；还原不会覆盖它们；复制阶段不会覆盖其中已存在的文件（源目录中新增且目标不存在的文件仍可能被写入）。

### `backup`

| 字段 | 默认值 | 说明 |
|------|--------|------|
| `enabled` | `false` | 更新前是否备份 `target` |
| `location` | 自动生成 | 备份目录绝对路径；省略时生成在 `target` 父目录下，名形如 `<target 名>.bak-<UTC 时间戳>` |
| `cleanup_on_success` | `false` | `launch` 成功后是否删除本次备份；失败时备份始终保留 |

### `launch`

| 字段 | 必填/默认 | 说明 |
|------|-----------|------|
| `execution.mode` | `"direct"` | `direct`：直接运行 `execution.path`；`interpreted`：通过解释器运行 |
| `execution.path` | 必填 | 可执行文件或脚本的绝对路径 |
| `execution.interpreter` | `[]` | 解释器命令及前置参数；`interpreted` 模式下不能为空；实际命令为 `interpreter[0]` + `interpreter[1..]` + `path` + `context.args` |
| `context.workspace` | 无 | 子进程工作目录绝对路径；省略时取 `execution.path` 的父目录 |
| `context.args` | 无 | 附加参数列表；省略 / `null` 表示无参数 |
| `context.env` | 无 | 环境变量对象；在继承更新器自身环境的基础上叠加，同名键覆盖 |
| `lifecycle.stay_alive` | `0` | `0`：分离启动后立即返回；`-1`：无限等待子进程退出，退出码非 0 视为失败；`>0`：最多守护指定毫秒数，期间提前非 0 退出视为失败，超时后更新器退出且子进程继续运行 |
| `lifecycle.capture.enabled` | `false` | 是否捕获子进程输出；仅当 `stay_alive != 0` 时生效 |
| `lifecycle.capture.format` | `"log"` | `log`：带时间戳与级别的日志行；`raw`：原样透传 |
| `lifecycle.capture.to_file` | `true` | 捕获内容是否同时写入日志文件（不受文件日志级别阈值限制） |

### `recovery`

| 字段 | 默认值 | 说明 |
|------|--------|------|
| `restore` | `false` | 失败时清理 `target` 并还原备份；为 `true` 时要求 `backup.enabled` 为 `true` |
| `launch` | `null` | 失败时重新启动的应用；省略 / `null` 表示只还原不启动 |
| `recovery.launch.execution` | 必填（当 `launch` 非空） | 恢复时启动的可执行文件/解释器配置，规则与 `launch.execution` 相同 |
| `recovery.launch.context` | 继承 | 各字段可省略 / `null` 表示继承顶层 `launch.context`；显式 `args: []` 或 `env: {}` 表示覆盖为空数组/空对象（不继承） |
| `max_attempts` | `1` | 重新启动的最大尝试次数，至少为 `1` |

恢复启动始终以分离方式运行，不继承 `lifecycle.stay_alive` / `capture`。`env` 始终是「继承更新器当前环境 + 覆盖指定键」，没有清空环境的独立开关。

### 路径与布局校验

- `update.source`、`update.target`、`backup.location`、`launch.execution.path`、`launch.context.workspace`、`recovery.launch.execution.path`、`recovery.launch.context.workspace`、`runtime.log.file` 均必须是绝对路径。
- `update.target` 不能是卷根目录。
- `update.source` 与 `update.target` 不能相同；`update.target` 不能位于 `update.source` 内部（复制会递归）。
- `update.source` 可以位于 `update.target` 内部，但必须落在某个 `preserve` 条目之下，否则清理会删除源目录。
- `backup.location` 不能是 `update.target` 本身或其祖先；位于 `update.target` 内部时必须落在 `preserve` 之下；启用备份时不能与 `update.source` 相同或互为父子。
- `recovery.restore=true` 要求 `backup.enabled=true`。
- 更新器自身可执行文件与当前日志文件即使位于 `target` 内，也会在备份、清理和还原时自动跳过。

## 恢复行为

1. `update` 阶段失败时，只有**完整成功**的备份路径会交给恢复流程；备份半途失败不会拿半成品还原。
2. `launch` 阶段失败时使用本次更新完成的备份（若存在）。
3. `recovery.restore`：先校验备份存在，再清理 `target`（保留 `preserve`、更新器自身与日志文件），最后把备份复制回去，确保失败更新新增的文件不会残留。
4. `recovery.launch`：用 `execution` 与解析后的 `context` 构造命令，分离启动并重试 `max_attempts` 次。
5. 还原与重新启动彼此独立：任一失败都会继续尝试另一个，最终若有错误则返回退出码 `5`。

## 控制台与日志

- 更新器在 Windows 上以 GUI 子系统构建：从终端启动时会附着父控制台；stdout 被重定向时保留重定向输出。
- `headless=false` 且没有任何输出通道时，会在配置加载后新建控制台并要求可见输出；`headless=true` 时绝不新建控制台，也不输出进度行与控制台日志。
- 更新器拉起的子进程始终使用 `CREATE_NO_WINDOW`，不会因为父进程没有控制台而弹出新的黑色控制台窗口；对 GUI 应用无副作用。
- 日志文件使用追加写入；捕获内容在 `to_file=true` 时始终写入文件日志。

## 构建与发布

需要 Rust 工具链、uv、just、PowerShell（`justfile` 使用 `pwsh`）以及 Node.js / pnpm（用于安装发布签名所使用的 CLI 工具）。

常用命令通过仓库根目录的 `justfile` 提供，`just --list` 可查看全部配方：

```bash
just setup                                       # 准备本地开发环境
just doctor                                      # 只进行体检，不修改环境

just check x86_64-pc-windows-msvc                # Rust 格式 / lint 与脚本检查
just test x86_64-pc-windows-msvc                 # 刷新生成物并运行测试
just format                                      # 格式化脚本代码

just build 0.4.0 x86_64-pc-windows-msvc          # 本地构建，产物位于 release/Local/<完整版本>/
just release 0.4.0                               # 本地汇总发布清单

just code                                        # 生成构建期代码（build_info 等）
```

脚本工具：

```bash
just msg [选项]            # 生成提交日志到 docs/changes/
just diff [选项]           # 导出 git 变更快照到 docs/diff/
just logs [选项]           # 下载 GitHub Actions 工作流日志到 release/CI-CD/logs
just bump patch            # 按档位打发布 tag，例如 just bump patch / just bump prerelease --serial
```

发布产物为压缩包 `updater-<version>-<os>-<arch>.zip`，包内平铺 `updater.exe`、`README.md` 与 `LICENSE`，同时生成对应的 `.sig`、`.sha256` 文件以及 `latest-*.json` 更新清单；清单顶层包含验签公钥 `pubkey`。发布页正文从 `RELEASE_NOTES.md` 中提取对应版本章节，并附带产物、更新清单下载链接与构建信息；开发者视角的完整变更记录在 `CHANGELOG.md`。

## 平台支持

| 平台 | 架构 | 状态 |
|------|------|------|
| Windows | x86_64 | 支持 |
| Windows | arm64 | 支持 |

更新器目前仅支持 Windows。

## 许可证

[MIT](LICENSE)
