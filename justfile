set windows-shell := ["pwsh", "-NoLogo", "-NoProfile", "-Command"]

# 变量
uv := "uv"
scripts_dir := "scripts"

# 列出所有可用命令
default:
    @just --list

# 环境

# 初始化开发环境
setup:
    {{ uv }} run python {{ scripts_dir }}/setup.py

# 检查开发环境，不修改任何东西
doctor:
    {{ uv }} run python {{ scripts_dir }}/setup.py --check

# 构建

# 本地构建，用法: just build 0.4.0 x86_64-pc-windows-msvc
build ver target:
    {{ uv }} run python {{ scripts_dir }}/build.py -v {{ ver }} -t {{ target }} -m local

# 本地发布，用法: just release 0.4.0
release ver:
    {{ uv }} run python {{ scripts_dir }}/release.py -v {{ ver }} -m local

# 测试

# 运行 Rust 测试，用法: just test x86_64-pc-windows-msvc
test target:
    {{ uv }} run python {{ scripts_dir }}/test.py -t {{ target }}

# 检查 & 格式化

# 运行所有检查，用法: just check x86_64-pc-windows-msvc
check target:
    {{ uv }} run python {{ scripts_dir }}/check.py -t {{ target }}

# 格式化脚本代码
format:
    {{ uv }} run python {{ scripts_dir }}/format.py

# 脚本工具

# 打发布 tag，用法: just bump patch / just bump prerelease --serial
bump *args:
    {{ uv }} run python {{ scripts_dir }}/bump.py {{ args }}

# 生成代码
code:
    {{ uv }} run python {{ scripts_dir }}/codegen.py

# 生成提交日志到 docs/changes，用法: just msg [-a] [-s TAG] [-e TAG]
msg *args:
    {{ uv }} run python {{ scripts_dir }}/tool/generate_commit_message.py {{ args }}

# 导出 git 变更到 docs/diff，用法: just diff [选择器 ...] [选项]
diff *args:
    {{ uv }} run python {{ scripts_dir }}/tool/export_git_diff.py {{ args }}

# 下载 GitHub Actions workflow 日志到 release/CI-CD/logs，用法: just logs [选项]
logs *args:
    {{ uv }} run python {{ scripts_dir }}/tool/download_actions_logs.py {{ args }}

# 清理

# 清理 Rust 构建产物
clean:
    cargo clean
