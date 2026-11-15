# Updater

Tauri 便携版自动更新器。解决 Tauri 官方 `tauri-plugin-updater` 仅支持安装包（`.msi`/`.exe`）、不支持便携版（portable zip）自动更新的问题。

## 为什么需要这个项目

Tauri 官方的更新插件原生只支持通过安装包（`.msi`、`.exe`）进行自动更新，不支持便携版（portable zip）压缩包的分发方式。如果你的 Tauri 应用以便携版形式发布，就无法使用官方的自动更新能力。

`updater` 作为一个独立的外部更新器，补充了这个缺口：它接收 JSON 配置，执行 **等待旧进程退出 → 替换文件 → 启动新进程** 的完整更新流程，并支持备份与回滚。

## 工作流程

```
wait  →  update  →  launch  →  （失败时 rollback）
```

1. **Wait** — 轮询旧进程 PID 直到退出（支持超时强制终止）
2. **Update** — 备份当前版本 → 清理目标目录（保留用户数据）→ 复制新版本
3. **Launch** — 启动新进程（支持分离/守护/驻留模式）
4. **Rollback** — 更新后启动失败时，自动还原备份并启动旧版本

## 配置格式

`updater` 接受一个 JSON 配置文件作为输入。字段结构、必填项与默认值以项目根目录的 Schema 为准，完整字段参考仓库中的示例文件：

- **参考样例**：[`example.json`](./example.json) —— 完整字段的示例配置
- **JSON Schema**：[`config.schema.json`](./config.schema.json) —— 字段定义与校验规则；关联编辑器后编写配置可获得字段提示与校验，关联方式见下文

配置的结构版本固定为 `version: 3`，且只接受这一版：旧版（1 / 2）的 `runtime.logFile`、`wait.pid` 等字段已被移除。解析是严格的——未知字段（含键名拼错）、其他版本号、非正整数 PID、无法识别的日志级别都会直接报错退出，不会被静默忽略。

### 在编辑器中关联 Schema

三种编辑器任选其一。若不想做任何编辑器配置，也可以直接在配置 JSON 顶部内联 `"$schema": "./config.schema.json"`，支持 JSON Schema 的编辑器会自动识别（根目录 `example.json` 已内置该引用）。

1. **GoLand**（JetBrains）：打开 `Settings → Languages & Frameworks → Schemas and DTDs → JSON Schema Mappings`，点击 `+` 新建映射：`Schema file or URL` 填写 `config.schema.json` 路径，`File path patterns` 添加你的配置文件模式（如 `config*.json`）。

2. **Zed**：在 Zed 的 `settings.json` 中为 JSON 语言服务器配置 schemas（`./` 开头相对项目根目录解析）：

    ```json
    {
      "lsp": {
        "json-language-server": {
          "settings": {
            "json": {
              "schemas": [
                { "fileMatch": ["config*.json"], "url": "./config.schema.json" }
              ]
            }
          }
        }
      }
    }
    ```

3. **VS Code**：在 VS Code 的 `settings.json` 中配置 `json.schemas`（fileMatch 可按你的实际配置文件名收窄）：

    ```json
    {
      "json.schemas": [
        { "fileMatch": ["config*.json"], "url": "./config.schema.json" }
      ]
    }
    ```

## 使用方式

```bash
updater.exe <config.json>
```

### 命令行选项

| 选项                    | 说明              |
|-----------------------|-----------------|
| `<config.json>`       | JSON 配置文件路径     |
| `-v`                  | 输出版本号           |
| `-b` / `--build-info` | 输出构建信息（JSON 格式） |
| `-h` / `--help`       | 显示帮助信息          |

### 退出码

| 退出码 | 含义                    |
|-----|-----------------------|
| 0   | 更新成功                  |
| 2   | wait 阶段失败             |
| 3   | update 阶段失败           |
| 4   | launch 阶段失败（含回滚成功的情况） |
| 5   | rollback 阶段失败         |

## 构建

### 本地构建

需要 Go 1.27+（参考 `go.mod`）。

```bash
# 默认架构
go build -o updater.exe -ldflags="-X main.Version=v1.0.0" ./cmd/updater

# 指定架构
GOOS=windows GOARCH=arm64 go build -o updater.exe -ldflags="-X main.Version=v1.0.0" ./cmd/updater
```

### 使用构建脚本

```bash
# 本地构建（带构建信息的快照版本，产物在 release/Local/<完整版本>/）
uv run python scripts/build.py 1.0.0 --target all
```

`scripts/` 下的入口统一用 `uv run python scripts/<入口>.py` 调用：

| 入口              | 作用                                                                                    |
|-----------------|---------------------------------------------------------------------------------------|
| `build.py`      | 本地构建：版本号后追加 `<分支>.<提交数>.<短哈希>`，产物名与 CI 一致但带构建信息                                 |
| `release.py`    | CI 专用：`validate` 校验发布版本、`build --target <目标>` 构建单个目标、`publish` 发布 GitHub + CNB Release |
| `check.py`      | 静态检查（go vet / gofmt / ruff / basedpyright）+ 三条契约核对（配置版本、清单样例、JSON 合法性）                 |
| `test.py`       | `go test ./...`，参数直通                                                                 |
| `format.py`     | gofmt + ruff format + ruff check --fix；`--check` 只检查不写盘                                |

开发辅助工具（不属于发布链）：`scripts/tool/download_actions_logs.py`（下载 Actions 日志）、
`scripts/tool/generate_commit_message.py`（按范围生成变更日志）。

## 自动更新清单

发布时自动生成 `latest.json`，供客户端检查更新。清单的字段结构以根目录 [`latest-example.json`](./latest-example.json) 为准。

## 项目结构

```
updater/
├── cmd/updater/          # CLI 入口
├── internal/
│   ├── config/           # JSON 配置解析与校验
│   ├── logger/           # 日志（控制台/文件双路，级别各自独立，含子进程输出捕获）
│   ├── runner/           # 核心流程编排
│   │   ├── orchestrator.go   # wait → update → launch →（rollback | 清理备份）
│   │   ├── wait.go           # 等待旧进程退出
│   │   ├── update.go         # 备份、清理、复制、备份清理
│   │   ├── launch.go         # 启动新进程
│   │   └── rollback.go       # 回滚还原
│   └── ui/               # 进度条与控制台输出
├── pkg/winutil/          # Windows 系统工具（进程操作等）
├── scripts/              # 构建与发布脚本（Python）
│   ├── build.py          # 本地构建入口
│   ├── release.py        # CI 构建与发布入口
│   ├── check.py          # 静态检查与契约核对入口
│   ├── test.py           # go test 入口
│   ├── format.py         # 格式化入口
│   ├── build/            # 构建层：元数据、产物命名、构建
│   ├── release/          # 发布层：产物收集、清单、发布说明、GitHub / CNB
│   ├── cli/              # 外部命令封装：git / gh / cnb / go / uv
│   ├── common/           # 目标矩阵、版本、常量、清单与产物实体
│   └── tool/             # 开发辅助工具（日志下载、变更日志）
├── .github/workflows/    # GitHub Actions
│   ├── release.yaml      # 发布流水线
│   └── sync-mirrors.yaml # CNB 镜像同步
└── go.mod
```

## 平台支持

| 平台      | 架构     | 状态   |
|---------|--------|------|
| Windows | x86_64 | ✅ 支持 |
| Windows | arm64  | ✅ 支持 |

> `updater` 仅在 Windows 上运行，因为其核心逻辑依赖 Windows 系统调用（进程操作、文件锁释放等）。

## 许可证

[MIT](LICENSE)
