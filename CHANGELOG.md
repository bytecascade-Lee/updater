# CHANGELOG

All notable changes to this project will be documented in this file.

---

## Unreleased

### Breaking Changes

- **配置只认 version 3**：版本门由「1 / 2 / 3」收口为单一常量 `SupportedConfigVersion`（值为 3），v1（`wait.pid` + `runtime.logFile`）与 v2（扁平 `runtime.log.consoleLevel` / `fileLevel`）配置不再被接受；报错区分「过新」（升级更新器）与「过旧」（升级生成配置的一方），两者处置动作相反（`internal/config/loader.go`、`internal/config/schema.go`）
- **配置改为严格解析**：`Load` 改用 `json.Decoder` + `DisallowUnknownFields`，出现更新器不认识的键（含键名拼错与已删除的旧字段）直接报错，不再静默忽略（`internal/config/loader.go`）
- **非法取值不再降级为告警**：`wait.pids` 中的非正整数由「记告警后忽略」改为报错（避免等待阶段被静默跳过、在文件仍被占用时开始替换）；无法识别的日志级别名称由「回退 info」改为报错；`rollback.maxAttempts` 显式 0 报错（`internal/config/loader.go`）
- `version` 必须是 JSON 整数，`"3"` 这类整数字符串不再被接受（删除 `FlexibleInt`）（`internal/config/schema.go`）
- **脚本入口重排**：`release_local.py` / `release_ci.py` / `publish.py` 下线，改为 `build.py` / `release.py` / `check.py` / `test.py` / `format.py` 五个入口，CI 工作流同步切换（`scripts/`、`.github/workflows/release.yaml`）

### Added

- 新增 `scripts/cli/` 层：`_process`（统一执行/编码/错误翻译）、`git`、`gh`（含 Actions API）、`cnb`（Windows 上经 node 调用 cli 入口）、`go`（build/vet/test/gofmt）、`uv`（开发工具执行）
- 新增 `scripts/common/` 层：`enums`（OS / Arch 枚举）、`support`（**目标矩阵**：Target + BuildRule，标注每个目标的构建宿主约束）、`constant`、`ci`（Actions 环境读取）、`utils`、`version`、`entity`（Artifact / Manifest）
- 新增 `scripts/build/` 层：`metadata`（ldflags 注入）、`packager`（产物命名与目录布局）、`builder`（单目标构建）
- 新增 `scripts/release/` 层：`assets`（产物收集与缺件校验）、`manifest`（双清单落盘）、`notes`（发布说明提取）、`github`（Release 发布）、`cnb`（Release 同步与附件三步上传）
- 新增 `scripts/tool/`：`download_actions_logs.py`（原 `download_ci_logs.py`）、`generate_commit_message.py`，改为复用 `cli/` 层
- 新增 `scripts/check.py` 的三条契约核对：Go `SupportedConfigVersion` 与 Python `CONFIG_SCHEMA_VERSION` 一致、`latest-example.json` 与目标矩阵一致、Schema 与样例 JSON 合法
- 新增 `common/entity/manifest.py` 的 `Manifest.from_dict`，check 与生产共用同一套清单断言
- pyproject 增加 ruff / basedpyright 配置与 dev 依赖；`.gitattributes` 为 `*.go` 固定 `eol=lf`（`core.autocrlf=true` 下 git 会把 Go 文件检出成 CRLF，导致 `gofmt -l` 全量标脏）
- 新增 `.github/workflows/ci.yaml`：push（develop / master）与 PR 上跑 `check.py` + `test.py`；`release.yaml` 增加 check job，build 依赖 `[validate, check]`（`.github/workflows/`）

### Changed

- 默认值改为解析期一次性填充：`Load` 增加第二遍解码，用 `optionalFields` 影子结构区分「字段省略」与「显式零值」，填好后丢弃；新增 `DefaultWaitTimeout` / `DefaultWaitInterval` / `DefaultMaxAttempts` 常量与 `intOr` / `boolOr` 辅助（`internal/config/loader.go`）- `Wait.Timeout`、`Wait.Interval`、`Update.CleanBeforeCopy`、`Lifecycle.CaptureToFile`、`Rollback.MaxAttempts` 由 `*int` / `*bool` 改为值类型，运行期不再判空解引用（`internal/config/schema.go`、`internal/runner/orchestrator.go`、`internal/runner/update.go`、`internal/runner/rollback.go`、`internal/runner/launch.go`）
- 删除 `Lifecycle.CaptureFormatOrDefault` / `CaptureToFileEnabled` 两个运行期兜底访问器，launch 阶段直接读字段（`internal/config/schema.go`、`internal/runner/launch.go`）
- 版本门前移至严格解析之前：先读 `version` 再做未知字段校验，旧版配置报「配置过旧」而不是「未知字段 logFile」（`internal/config/loader.go`）
- `rollback.maxAttempts` 的「nil 或 <= 0 回退 1」改为由 `Validate` 保证 `>= 1`，`ExecuteRollback` 直接取用（`internal/runner/rollback.go`）
- `backup.location` 位于 `target` 内的放行提示由 `Config.Warnings` 移至 `runner.Preflight`，仅在 `--check` 输出（`internal/config/loader.go`、`internal/runner/preflight.go`）
- `Config` 显式声明 `$schema` 字段，使编辑器关联指令不被严格模式判为未知字段（`internal/config/schema.go`）
- `config.schema.json` 单版化：只描述 version 3，`version` 改为 `const: 3`，删除 `runtime.logFile`、`runtime.log.consoleLevel` / `fileLevel`、`wait.pid`，补 `$schema` 属性；日志级别与 PID 的非法值改为「报错」表述，`rollback.maxAttempts` 补 `minimum: 1`（`config.schema.json`）
- `example.json` 的 `launch.execution.mode` 显式写为 `direct`，与默认值一致（`example.json`）
- README 补充配置版本与严格解析说明（`README.md`、`README-en-US.md`）
- 重写配置测试：新增 `TestConfigVersionGate`、`TestWaitPIDs`、`TestDefaultsResolution`、`TestRejectUnknownFields`、`TestLegacyConfigReportsVersionFirst`、`TestPreflightBackupLocationInsideTarget`，删除 v1/v2 兼容矩阵与跨版本取值用例（`internal/config/loader_test.go`、`internal/runner/preflight_test.go`）
- `release.yaml` 构建 job 改为 matrix（`x86_64` / `arm64`，`fail-fast: false`），三个 job 全部走 `scripts/release.py`；CI 用 `--no-dev` 避免安装 lint 工具（`.github/workflows/release.yaml`）
- `latest-example.json` 改为**合法清单**：字段值换成真实格式（https URL、64 位 sha256、数值 size），既当文档又能被 check 校验（`latest-example.json`）
- README 更新脚本入口表与项目结构（`README.md`、`README-en-US.md`）

### Fixed

- 修正构建信息注入的静默失效：`cmd/updater/main.go` 声明的是 `Branch`，旧脚本注入 `-X main.GitBranch` 从未生效（linker 不报错，只是留空），`--build-info` 的 `branch` 字段恒为空串；现由 `build/metadata.py` 注入 `main.Branch`（`scripts/build/metadata.py`）
- `latest-example.json` 的 `schemaVersion` 由 2 修正为 3，与配置结构版本对齐（`latest-example.json`）

### Removed

- 移除配置兼容层：`FlexibleInt`、`Runtime.LogFile`、`Log.ConsoleLevel` / `Log.FileLevel`、`Wait.PID`、`Config.Warnings`，以及 `normalize()` / `normalizeLog()` 与 `logFieldCandidate` / `logFieldPair` / `adoptLogField` 候选链（`internal/config/`）
- 移除旧脚本入口与旧模块：`release_local.py`、`release_ci.py`、`publish.py`、`download_ci_logs.py`、`generate_commit_message.py`（迁至 `scripts/tool/`）、`common/{builder,gh,git}.py`（分别由 `build/builder.py`、`cli/gh.py`、`cli/git.py` 取代）（`scripts/`）

---

## 0.3.0

### Breaking Changes

- 配置新增 version 3：日志字段由 `runtime.logFile`（路径）与 `runtime.log.consoleLevel` / `runtime.log.fileLevel`（扁平级别）归位为 `runtime.log.file` 与 `runtime.log.level.{console,file}`；version 1（`wait.pid` + `logFile`）与 version 2（`wait.pids` + `logFile` + 扁平级别）仍完整兼容，`Validate` 的版本门由「1 或 2」放宽为「1 / 2 / 3」（`internal/config/loader.go`、`internal/config/schema.go`）
- **跨版本门禁**：旧更新器最高支持 version 2，读到 version 3 配置会以 `unsupported config version 3: please upgrade the updater tool` 拒绝执行；产家须在确认目标机均为新版更新器后再切换 version 3，过渡期应保持旧版本号并双写新旧日志键

### Added

- 新增 `Runtime.Log` 三级结构与 `Log` / `LogLevel` 类型，支持 `runtime.log.file`、`runtime.log.level.console`、`runtime.log.level.file`；旧字段 `logFile`、`consoleLevel`、`fileLevel` 保留为跨版本兜底（`internal/config/schema.go`）
- 新增 `update.backup.cleanupOnSuccess`：launch 阶段成功返回后 best-effort 清理本次备份目录，失败仅告警（`internal/config/schema.go`、`internal/runner/orchestrator.go`）
- 新增 `launch.lifecycle.captureFormat`（`log` 经 logrus 格式化 / `raw` 字节原样透传）与 `captureToFile`（`*bool`，省略默认 `true`，以指针区分显式 `false`）（`internal/config/schema.go`）
- 新增 `CaptureFormatOrDefault`、`CaptureToFileEnabled` 辅助方法与捕获格式常量，统一输出捕获的默认值与判定逻辑（`internal/config/schema.go`）
- 新增 `runner.CleanupBackup`：删除备份目录并输出开始/完成/失败提示，拒绝删除盘根与包含 `update.target` 的路径以免误删程序自身（`internal/runner/update.go`）
- 新增 `logger.CaptureWriter` / `CaptureOptions` / `Flusher` 接管子进程 stdout/stderr，支持 `log`/`raw` 形态与是否落盘；`log` 形态按行缓冲投递，`raw` 形态原样透传（`internal/logger/log.go`）
- 新增 `logger.Init` 的 `Levels` 入参，控制台与日志文件各自独立设定最低级别，由两个独立 logrus 实例承载，任一路不存在时静默（`internal/logger/log.go`、`cmd/updater/main.go`）
- 新增 `logger.writeForced`：用 Formatter 现场格式化后直接写 `Out`，绕过文件一路级别阈值强制落盘捕获内容，保证 `captureToFile` 为真时全部写入（`internal/logger/log.go`）
- 新增 `logger.lockedWriter` 串行化 logrus 与捕获输出的底层写入，避免并发下同一行被撕裂（`internal/logger/log.go`）
- 新增 `logger.parseLevel`：空值或非法级别名防御性回退 `info`，日志初始化不因配置瑕疵失败（`internal/logger/log.go`）
- 新增 `normPathSet` 辅助，与 runner 侧排除/保留集合同构，用于 `backup.location` 落点校验（`internal/config/loader.go`）
- 新增 `config.schema.json` 的 `logLevelName` 定义，取值对齐 `logrus.ParseLevel`，空串表示默认 `info`（`config.schema.json`）
- 新增 `scripts/common/gh.py` GitHub CLI 操作封装：`require_auth()` 鉴权预检、`list_workflows()` / `list_runs()` / `list_dir_names()` 枚举、`download_run_log()` 下载 run 日志 zip 并做魔数校验、`http_status()` 状态码解析，统一 `GhError` / `GhAuthError` 异常体系
- 新增 `scripts/download_ci_logs.py` 下载 GitHub Actions 日志归档：按 workflow 显示名分组归档到 `release/CI-CD/logs/<workflow名>/`，支持 `--repo` / `GITHUB_REPOSITORY` / git remote 三种仓库来源、`--workflow` / `--since` / `--include-running` / `--limit` 过滤、增量跳过已存在 zip、`--dry-run` 预览与 `--interval` 限流
- 新增 GitHub 内部自动 workflow（如 Dependency Graph）白名单过滤：以 `.github/workflows` 目录文件与 workflows API 路径对比构建白名单，默认跳过其 run，`--include-gh-runs` 可放开（`scripts/download_ci_logs.py`）

### Changed

- 重构 `normalizeLog()`：改为按所声明 version 的原生字段优先、另一形态兜底取值（v1/v2 走 `logFile` 与扁平级别，v3 走 `log.file` 与 `log.level.*`），归一化后旧字段一律清空；被采用的字段若非版本原生字段则记一条告警说明其归属版本（`internal/config/loader.go`）
- 重构 `applyDefaults()`：日志路径与级别默认值收口到 `normalizeLog()`，避免提前预填默认值遮蔽旧扁平字段导致取值分支失效（`internal/config/loader.go`）
- 调整 `Validate()`：版本门放宽为 1/2/3，日志路径校验改用 `runtime.log.file`，并新增 `launch.lifecycle.captureFormat` 枚举校验（`internal/config/loader.go`）
- 调整 `normalize()`：`wait.pid` 的拒绝逻辑由 version 2 扩展到 version 3（`internal/config/loader.go`）
- 放开 `backup.location` 落点校验：位于 `target` 内部时须同时命中某个 `backup.exclude` 条目与某个 `update.preserve` 条目才放行并追加非致命告警，缺任一条分别报错并指明缺失项（`internal/config/loader.go`）
- 调整 launch 捕获输出：驻留模式下子进程 stdout/stderr 由 `logger.Writer` 改为 `logger.CaptureWriter`，并新增 `flushCapture` 在子进程退出或守护超时后刷出末尾未成行残留（`internal/runner/launch.go`）
- 调整日志路径来源：`Preflight`、`ExecuteUpdate` 与 `logger.Init` 统一由 `cfg.Runtime.LogFile` 改为归一化后的 `cfg.Runtime.Log.File`，避免旧字段被清空后相关逻辑被静默跳过（`internal/runner/preflight.go`、`internal/runner/orchestrator.go`、`cmd/updater/main.go`）
- 调整日志投递为逐路进行，`lineHook` 仅挂控制台一路，避免文件日志触发进度条清行（`internal/logger/log.go`）
- 补充 `ExecuteLaunch`、`ExecuteUpdate`、`Run` 文档注释，说明捕获格式与落盘规则、刷新时机、备份存在与仍需回滚的等价关系及被强杀/断电时备份残留的边界情况（`internal/runner/launch.go`、`internal/runner/update.go`、`internal/runner/orchestrator.go`）
- 升级示例配置到 version 3：`runtime` 改为 `log.file` 与 `log.level.*` 形态（示例级别 `console=info`、`file=debug`），`update.backup` 新增 `cleanupOnSuccess`，`launch.lifecycle` 新增 `captureFormat` / `captureToFile`（`example.json`、`docs/dev/example.json`）
- 更新 `config.schema.json` 为三版并行：version 枚举扩为 1/2/3，`runtime.logFile` 等旧字段标注为已弃用但允许，补充 `runtime.log`、`update.backup.cleanupOnSuccess`、`launch.lifecycle.captureFormat` / `captureToFile` 与 `logLevelName`，`backup.location` 说明改为允许位于 `target` 内部但须同时命中 `backup.exclude` 与 `update.preserve`
- 补充版本兼容、日志双路与捕获输出、备份清理的测试用例：`TestLogFieldVersionCompat`（v1/v2/v3 取值次序与跨版本告警）、`TestLogLevelNormalize`、`TestBackupLocationPlacement`、`TestCaptureFields`、`TestCaptureLogFormatIgnoresFileLevel` 等（`internal/config/loader_test.go`、`internal/logger/log_test.go`、`internal/runner/cleanup_test.go`、`internal/runner/preflight_test.go`）
- 同步文档：`README.md` / `README-en-US.md` 补充日志双路、输出捕获与备份清理的阶段说明，`docs/dev/json配置说明.md`、`docs/dev/开发手册.md`、`docs/config-schema-review.md` 同步新字段、校验规则与版本矩阵

### Removed

- 移除 `logger.Writer()`，由 `logger.CaptureWriter()` 取代（`internal/logger/log.go`）

---

## 0.2.0

### Breaking Changes

- 自动更新清单 `latest-*.json` 的 `schemaVersion` 由 1 升至 2，含义统一为“该版本更新器最高支持的配置版本”（与配置 `version` 对齐）；解析清单的自定义客户端需按新语义适配
- 配置新增 version 2：`wait.pid` 降级为 version 1 专属，version 2 使用 `wait.pids`（`[]int`）等待多个进程；version 1 配置仍完整兼容，新产家建议迁移至 version 2

### Added

- 新增 `updater --check <config.json>` 只读校验命令与 `runner.Preflight` 环境预检，输出配置结构与运行环境（source/target、启动路径、日志路径）结论，不产生任何磁盘副作用（`cmd/updater/main.go`、`internal/runner/preflight.go`）
- 新增 `config.schema.json` JSON Schema 编写辅助（draft-07 严格模式），编辑器内可获得字段提示与即时校验
- 新增非致命配置告警通道 `Config.Warnings`（`json:"-"`），由 main 在日志初始化完成后统一输出（`internal/config`、`cmd/updater/main.go`）

### Changed

- 配置加载新增 `normalize()`：version 1/2 统一收敛为内部 `PIDs` 表示，并对 `wait.pid`/`wait.pids` 互斥与越界版本做强校验；version 1 继续兼容（`internal/config/loader.go`）
- `WaitForExit` 改为按存活集合轮询，等待全部进程退出；超时 `forceKill` 仅强制结束仍存活的进程，并等待全部彻底退出（`internal/runner/wait.go`、`orchestrator.go`）
- 示例与 Schema 同步 version 2 结构：`example.json`、`config.schema.json` 支持 1/2，`latest-example.json` 与 `scripts/publish.py` 的 `schemaVersion` 升至 2
- README 配置与清单示例改为引用仓库文件，并补充 GoLand/Zed/VS Code 的 Schema 关联说明

### Fixed

- 修复更新器日志文件位于安装目录内时，备份、清理与文件替换受运行中句柄影响而失败的问题：日志文件与 updater.exe 同等隐式跳过（`internal/runner/update.go`）
- 修复产家配置含非正整数 `pids` 元素时更新直接失败、应用无法重新拉起的问题：改为记录告警并在内部忽略非法元素

---

## 0.1.2

### Changed

- 重构构建信息字段命名与 JSON 输出：`GitCommit` → `ShortHash`，时间戳格式改为 ISO 8601，`buildInfoJSON` 新增 `branch` 字段，新增 `build-info-example.json` 示例文件
- 自动更新清单 `latest.json` 格式调整：`schemaVersion` 从字符串改为数字，`publishTimestamp`（毫秒时间戳）改为 `publishDate`（ISO 8601 含时区）

---

## 0.1.1

### Changed

- 重构 `ui/console.go` 控制台策略并新增 `SetupCLI`：CLI 命令（`-v`/`-h`/`--build-info`/无参数/配置错误）在 stdout 为有效管道/重定向时不触碰窗口（Rust 捕获场景），否则优先 `AttachConsole(-1)` 复用父终端，双击等无父控制台场景 `AllocConsole` 弹窗并在 `Teardown` 时等待按键退出
- 调整 `ui.Setup` 升级流程：`headless=false` 时优先附加父终端复用，失败才 `AllocConsole` 弹独立窗口；`headless=true` 保持完全静默且不触碰标准句柄
- `main.go` 各 CLI 分支接入 `SetupCLI`/`Teardown`，保证 `-H windowsgui` 下 `-v`/`-h`/`--build-info`/无参数/配置错误输出可达
- 日志模块 `logger` 在打开日志文件前自动创建父目录，避免因目录缺失导致 `OpenFile` 失败
- 配置加载模块 `config` 使用 `new(T)` 简化默认值赋值，移除 `update.preserve` 非空校验，允许空数组

---

## 0.1.0

### Added

- 新增更新流程编排模块 `runner`，按序执行 wait → update → launch 流程，launch 失败时若启用备份与回滚则自动执行 rollback
- 新增 JSON 配置文件加载模块 `config`，支持 `Load` 读取、`Validate` 校验、`applyDefaults` 默认值填充，以及 `FlexibleInt` 兼容整数与数字字符串
- 新增等待阶段模块 `wait`，轮询指定 PID 直至进程退出，支持超时后按 `forceKill` 决定是否强制终止，强制终止后等待 5 秒确保文件锁释放
- 新增文件更新阶段模块 `update`，执行备份 → 清理 → 拷贝四步流程；`syncSourceToTarget` 支持 preserve 路径跳过写入，`copyDir` 支持 excludeSet 路径排除
- 新增启动阶段模块 `launch`，支持 direct/interpreted 两种启动模式，stayAlive 的分离/守护/驻留三种行为，以及 captureOutput 将子进程输出重定向至日志
- 新增回滚阶段模块 `rollback`，还原备份至 target 目录并以分离模式启动 fallback 进程，支持 `maxAttempts` 多次重试
- 新增 Windows 路径工具函数 `pkg/winutil`：`NormPath` 归一化路径、`IsPathInside` 判断路径包含关系、`PathInSet` 命中归一化集合
- 新增 Windows 进程管理函数：`ProcessExists` 检查进程是否存在、`KillProcess` 强制终止、`NewDetachedProcAttr` 返回分离启动属性
- 新增基于 logrus 的日志模块 `logger`，支持 headless 模式控制控制台与文件双写，`lineHook` 在每条日志前清除进度条所在行
- 新增进度条模块 `ui`，通过 `\r` 原地覆盖实现固定在输出最下方的状态行，支持 headless 场景下所有操作为空操作
- 新增 Windows 控制台生命周期管理模块 `ui/console.go`，按 headless 模式按需分配新控制台并通过 `sync.Once` 确保仅分配一次
- 新增 CLI 入口 `cmd/updater`，支持 `-v` 输出版本号、`-b`/`--build-info` 输出 JSON 构建信息、`-h`/`--help` 显示帮助
- 新增构建信息注入机制，通过 ldflags 注入 Version、BuildTime、GitCommit、GitCommitCount、GitCommitTime、GitBranch
- 新增 Python 构建工具链 `scripts/common`：`git.py` Git 操作封装、`version.py` 语义化版本处理、`builder.py` Go 构建辅助、`logger.py` 结构化日志
- 新增本地构建脚本 `release_local.py`，支持 `--target` 指定架构（x64/arm64/all），产物输出至 `release/Local/`
- 新增 CI 构建脚本 `release_ci.py`，版本号从 GitHub Actions 环境变量自动提取，默认校验 min_level="rc"
- 新增统一发布脚本 `publish.py`，发布 GitHub Release 并同步 CNB Release，自动生成 latest-github.json 与 latest-cnb.json 自动更新清单
- 新增变更日志生成脚本 `generate_commit_message.py`，根据 Git 提交范围生成 Markdown 格式变更日志
- 新增 Release 工作流 `.github/workflows/release.yaml`，支持 tag push 与 workflow_dispatch 触发，validate → build → release 三阶段
- 新增代码镜像同步工作流 `.github/workflows/sync-mirrors.yaml`，GitHub 推送自动同步至 CNB 镜像
- 新增配置示例文件 `example.json` 与自动更新清单格式示例 `latest-example.json`
- 新增 README.md（中文）与 README-en-US.md（英文）项目文档
- 新增 `docs/develop/CHANGELOG_STANDARD.md` CHANGELOG 书写规范
- 新增 `docs/develop/RELEASE_NOTES_STANDARD.md` RELEASE_NOTES 书写规范
- 添加 MIT 许可证

### Fixed

- 修复 `ProcessExists` 在进程被终止后仍误判存活的问题：`OpenProcess` 成功后增加 `GetExitCodeProcess` 检查退出码是否为 STILL_ACTIVE (259)

### Changed

- 重构 Release 工作流，build job 从矩阵策略改为单 job 内串行构建 x86_64 和 arm64，各架构产物分别上传为独立 artifact
- 添加 `.gitattributes` 配置文本文件 LF 规范化、Go 源文件 diff=golang、Shell 脚本强制 LF 行尾、二进制文件标记
- 添加 `.gitignore` 忽略 IDE 配置、Python 缓存、构建产物目录、文档草稿、日志文件、环境变量文件及 Go 可执行文件
