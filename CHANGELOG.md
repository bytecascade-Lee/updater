# CHANGELOG

> 本文件记录项目的重要变更，如有问题或建议，欢迎在 [PR](https://github.com/bytecascade-Lee/updater/pulls) 区提出。

---

## 目录

- [0.4.0](#0-4-0) — 使用 Rust 重写，全新配置结构、失败恢复、无黑窗启动、约 826 KiB 发布体积与发布工具链

---

## 0.4.0 {#0-4-0}

### 破坏性变更

- 完全使用 Rust 重写，此前的 Golang 编写的已归档，见分支 `archive/go/master`、`archive/go/develop`、`archive/go/refactor-scripts`。
- 不再支持 3 及以下的配置文件结构版本号。

### 新增

- 独立的、配置驱动的 Windows 便携应用更新器编排流程：`wait` → `update` → `launch` → `recovery`。
- 配置结构版本 `4`，包含顶层 `runtime`、`wait`、`update`、`backup`、`launch`、`recovery` 字段，支持未知字段拒绝、版本门禁、绝对路径校验与危险目录布局检查。
- 便携嵌套布局支持：当 `update.source` 位于 `update.target` 内部时，只要落在 `update.preserve` 覆盖范围内即可使用；`preserve` 条目在清理、备份、复制已有文件与还原时均受到保护。
- 更新模式支持 `replace`（复制前清理未保留内容）与 `overlay`（不清理直接合并），并共用相对 `target` 的 `preserve` 列表。
- 顶层独立的 `backup` 配置，支持自动生成带时间戳的备份位置、排除保留目录/更新器自身/日志文件，以及启动成功后可选清理备份。
- `update` 失败与 `launch` 失败均支持恢复流程：清理目标目录、还原完整备份，并按需使用继承或覆盖的上下文重新启动旧版本。还原与重新启动相互独立，退出码区分更新失败（`3`）、启动失败（`4`）与恢复失败（`5`）。
- 进程等待阶段支持多个 PID、超时、轮询间隔与超时强制结束。
- 启动阶段支持直接运行可执行文件与通过解释器运行脚本、工作目录、参数列表、环境变量叠加、分离/无限等待/限时守护生命周期，以及 `log`/`raw` 输出捕获与可选文件落盘。
- 新增 `--pubkey` 命令（支持文本与 JSON 输出）；更新清单新增验签公钥、配置结构版本与 ISO 8601 发布时间。
- 新增 `resources/config.schema.json` JSON Schema、`examples/config.json` 完整示例、中英文 README 与 `RELEASE_NOTES.md`。

### 变更

- 配置模型围绕可复用的 `Context` 重构，`workspace`、`args`、`env` 字段全部改为可选；恢复上下文省略的字段会继承顶层启动上下文。
- 运行器阶段按一个流程一个文件拆分：`wait.rs`、`update.rs`、`launch.rs`、`recovery.rs`（由 rollback 重命名），流程编排与退出码处理保留在 `runner.rs`。
- 控制台能力处理调整：`headless=false` 且无输出通道时新建控制台；`headless=true` 时绝不新建控制台。
- 发布 profile 启用 LTO、单编译单元、体积优化与符号裁剪；发布可执行文件体积约为 826 KiB。

### 修复

- 允许目标目录内部受 `preserve` 保护的便携嵌套 `source` 路径，同时继续拒绝目标目录位于源目录内部的递归布局。
- 还原流程改为在复制备份前先清理目标目录中未保留的内容，避免失败更新遗留的新文件残留。
- 子进程创建不再闪烁黑色控制台窗口：统一使用 `CREATE_NO_WINDOW`，不再与 `DETACHED_PROCESS` 组合（Windows 会忽略该组合下的窗口抑制标志）。
- 已完成备份后的更新失败现在会携带备份路径进入恢复流程；不完整的备份不会用于还原。
- 发布页正文生成现在会从 `RELEASE_NOTES.md` 提取对应版本章节，并为 GitHub 与 CNB 分别渲染下载链接与构建信息。
- 解释器执行模式下统一将 Windows 子进程程序路径规范为反斜杠，修复正斜杠路径调用 `cmd.exe` 时的启动失败。

### 构建与工具

- 新增根目录 `justfile`，提供环境初始化、体检、检查、测试、格式化、构建、发布、代码生成、提交日志、diff 导出与工作流日志下载配方。
- 新增基于真实配置文件与 `data/tests/` 独立测试目录的端到端测试。
- 在 `scripts/tool/` 下新增 GitHub Actions 日志下载、提交变更日志生成与 git diff 快照导出工具。
- 新增 GitHub Actions 质量门禁、发布与镜像同步工作流，支持 GitHub / CNB 双平台产物发布。

### 兼容性

- 仅支持 Windows；发布包目标为 `x86_64-pc-windows-msvc` 与 `aarch64-pc-windows-msvc`。
- 配置结构版本为 `4`；此前版本的配置需要迁移后使用。
- 更新载荷为便携 ZIP 压缩包，包内包含 `updater.exe`、`README.md` 与 `LICENSE`。
