# 版本发布说明

> 本文件记录项目的对外发版说明，如有问题或建议，欢迎在 [Issue](https://github.com/bytecascade-Lee/updater/issues) 区提出。

---

## 目录

- [0.4.0](#v0-4-0) — 使用 Rust 重写，全新配置结构、失败恢复、无黑窗启动与约 826 KiB 发布体积

---

## 0.4.0 {#v0-4-0}

### 版本亮点

`updater` 是一个完全使用 Rust 重写的、独立的、配置驱动的 Windows 便携应用自动更新器：退出旧进程 → 备份与替换文件 → 启动新进程，失败时还原备份并重新拉起旧版本。它不绑定 Tauri 或任何特定应用框架，适用于所有需要替换目录式便携应用的场景。

0.4.0 是当前配置结构与恢复流程的第一个稳定发布版本，主要包括：

- 全新的配置结构（`version: 4`），拆分 `update` / `backup` / `launch` / `recovery` 四个职责清晰的部分；
- 更新失败或启动失败时自动清理、还原备份并重新拉起旧版本；
- 完整支持便携布局，允许新版本目录位于目标目录内部并通过 `preserve` 保护数据；
- 可解释执行脚本、环境变量叠加、参数传递、输出捕获与可控生命周期；
- 修复无控制台进程启动时黑窗口闪烁，并按 `headless` 决定是否新建控制台；
- 发布 profile 启用 LTO、单编译单元与符号裁剪，压缩后的便携包约为 400 KiB，`updater.exe` 约 826 KiB；
- 新增 `--pubkey` 命令行能力，更新清单顶层携带验签公钥。

### 配置结构 v4

```json
{
  "version": 4,
  "runtime": { "headless": true, "log": { "file": "D:/Apps/MyApp/data/logs/updater.log" } },
  "wait": { "pids": [], "timeout": 5000, "force_kill": false, "interval": 250 },
  "update": {
    "source": "D:/Apps/MyApp/data/temp/update/staging/1.1.0",
    "target": "D:/Apps/MyApp",
    "mode": "replace",
    "preserve": ["data"]
  },
  "backup": { "enabled": true, "cleanup_on_success": false },
  "launch": {
    "execution": { "path": "D:/Apps/MyApp/MyApp.exe" },
    "context": { "workspace": "D:/Apps/MyApp", "args": [], "env": {} },
    "lifecycle": { "stay_alive": 0, "capture": { "enabled": false } }
  },
  "recovery": {
    "restore": true,
    "launch": {
      "execution": { "path": "D:/Apps/MyApp/MyApp.exe" },
      "context": { "args": ["--recovered"] }
    },
    "max_attempts": 2
  }
}
```

- `backup` 提升为顶层配置，与 `update`、`recovery` 并列；备份位置省略时自动生成在目标目录旁。
- `update.mode` 支持 `replace`（清理未保留内容后复制）与 `overlay`（直接覆盖合并）。
- `update.preserve` 统一使用相对 `target` 的路径（如 `data`），同时作用于清理、备份、复制与还原。
- `launch.lifecycle.capture` 合并输出格式与落盘选项。
- `launch.context` 与 `recovery.launch.context` 的字段均可省略；恢复启动省略的字段继承顶层 `launch.context`，显式 `args: []` / `env: {}` 则覆盖为空。
- `recovery` 取代旧的 rollback 命名：`restore` 控制是否还原备份，`launch` 控制是否重新启动旧进程；恢复启动始终以分离方式运行。
- 配置严格校验未知字段、版本号与危险目录布局；新增 [JSON Schema](resources/config.schema.json) 与 [完整示例](examples/config.json)。

### 失败恢复

- `update` 失败与 `launch` 失败都会触发恢复流程；`wait` 失败不会触发恢复。
- 只有完整完成的备份才会用于恢复；备份半途失败不会拿半成品覆盖目标目录。
- 还原前先清理目标目录中未保留的内容，避免失败更新复制进去的新文件残留。
- 还原与重新拉起旧进程彼此独立：即使还原失败也会继续尝试拉起，最终汇总错误。
- 恢复阶段自身失败返回退出码 `5`；启用恢复且恢复成功时仍返回原阶段退出码（`3` 或 `4`）。

### 等待与启动

- `wait` 支持多个旧进程 PID、超时、轮询间隔与超时强制结束。
- `launch.execution` 支持 `direct` 直接执行与 `interpreted` 通过解释器执行脚本。
- `launch.context` 支持工作目录、参数与环境变量；环境变量采用“继承当前环境 + 同名覆盖”的叠加语义。
- `lifecycle.stay_alive` 支持 `0` 分离返回、`-1` 无限等待子进程退出、`>0` 限时守护。
- `capture` 支持 `log` / `raw` 两种格式与文件落盘，仅当 `stay_alive != 0` 时生效。
- 所有子进程使用 `CREATE_NO_WINDOW`，不会因父进程无控制台而弹出黑色控制台窗口；对 GUI 应用无副作用。

### 控制台与日志

- 更新器在 Windows 上以 GUI 子系统构建：从终端启动时附着父控制台，stdout 重定向时保留重定向。
- `headless: false` 且没有任何输出通道时，配置加载后新建控制台窗口；`headless: true` 时绝不新建控制台。
- 日志同时支持控制台与文件，级别可各自设置；文件日志按追加方式写入，目录路径自动生成 UTC 时间戳文件名。
- 时间统一使用 UTC ISO 8601 毫秒精度格式。
- 控制台输出支持 ANSI 颜色与进度状态行，捕获子进程输出时自动避免与进度行交错。

### 命令行与退出码

- `updater <config.json>` 执行更新流程。
- `updater --help`、`--version`、`--pubkey`、`--build-info` 支持文本与 `--json` 输出。
- `--pubkey` 输出更新器内置的验签公钥，供发布清单与签名校验使用。
- 退出码：`0` 成功；`1` 用法 / 配置 / 日志初始化错误；`2` wait 失败；`3` update 失败；`4` launch 失败；`5` recovery 失败。

### 发布产物与校验

- 更新清单 `latest-github.json` / `latest-cnb.json` 顶层包含 `pubkey`、`schema_version`、`published_at` 与各平台载荷的 URL、SHA-256、签名与大小。
- 发布产物包含 Windows `x86_64` 与 `arm64` 的便携压缩包。
- 构建脚本生成对应的 `.sig`、`.sha256` 与产物记录，发布页正文自动包含下载链接、构建信息与 [RELEASE_NOTES.md](RELEASE_NOTES.md) 中对应版本的内容。

### 工程与工具

- 新增根目录 `justfile`，统一环境准备、检查、测试、构建、发布、提交日志与构建日志下载命令。
- 新增配置驱动端到端测试，覆盖便携布局更新、启动失败恢复与更新失败恢复。
- 新增 JSON Schema、中英文 README、完整示例配置与配置文档。
- 新增 GitHub Actions 日志下载、变更日志生成与 git diff 导出工具。

### 兼容性与升级说明

- 当前仅支持 Windows；支持 `x86_64` 与 `arm64` 便携压缩包。
- 配置结构版本为 `4`，旧配置需要按新结构更新后使用。
- 更新器不依赖目标应用框架；调用方负责下载并解压新版本，然后生成配置并启动 `updater.exe`。
