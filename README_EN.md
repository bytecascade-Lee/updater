# Updater

[![Quality Gate](https://github.com/bytecascade-Lee/updater/actions/workflows/quality-gate.yaml/badge.svg?branch=develop)](https://github.com/bytecascade-Lee/updater/actions/workflows/quality-gate.yaml)
[![Release](https://img.shields.io/github/v/release/bytecascade-Lee/updater?display_name=tag)](https://github.com/bytecascade-Lee/updater/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows%20x86__64%20%7C%20arm64-0078D6.svg)](#platform-support)

[简体中文](README.md) | [English](README_EN.md)

`updater` is a standalone, configuration-driven automatic updater for portable Windows applications. It is not tied to any application framework or runtime. For any portable Windows app that needs to "stop the old process → back up / replace files → start the new process", the caller only needs to prepare a new version directory and a JSON configuration, and `updater` handles orchestration and failure recovery.

## Highlights

- **Single executable**: no runtime dependencies; the target app does not need to be built with any particular framework.
- **Configuration-driven**: one JSON file defines wait, replace, backup, launch, and recovery behavior; a JSON Schema is provided.
- **Preserve-aware portable layout**: `source` may live inside `target` (e.g. `target/data/temp/...`); `preserve` protects data, logs, and staging directories.
- **Failure recovery**: when `update` or `launch` fails, the backup can be cleaned and restored, and the previous app can be relaunched independently.
- **Flexible launching**: run an executable directly or through an interpreter; configure working directory, arguments, environment overlays, detached/wait/timed-guard lifecycle, and output capture.
- **Strict validation**: version gate, rejection of unknown fields, absolute-path checks, and dangerous layout checks fail early before touching files.

## Workflow

```text
wait  ─▶  update  ─▶  launch  ─▶  (on failure) recovery
```

1. **wait**: wait for the old PIDs in the configuration to exit; on timeout, force-kill or fail according to `force_kill`. Empty `pids` skips the stage.
2. **update**: preflight the `source` directory → back up the current target (if enabled) → clean the target while skipping preserved paths (`replace`) or merge directly (`overlay`) → copy the new version.
3. **launch**: start the new version using `launch.execution` and `launch.context`, then follow `lifecycle.stay_alive` for detached, wait-until-exit, or timed-guard behavior.
4. **recovery** (only when `update` or `launch` fails): clean and restore the backup when `recovery.restore` is enabled, and relaunch the previous app when `recovery.launch` is configured. A `wait` failure does not trigger recovery.

Exit codes on failure:

- `update` failure returns `3`; with recovery enabled and successful, it still returns `3`.
- `launch` failure returns `4`; with recovery enabled and successful, it still returns `4`.
- Any error in the recovery stage returns `5`.
- `wait` failure returns `2`.
- Usage, configuration, or log-initialization errors return `1`; full success returns `0`.

Even if `recovery.restore` fails, `recovery.launch` is still attempted; all recovery actions run before errors are aggregated.

## Quick Start

`updater.exe` takes the path to a configuration file. The caller generates the configuration and starts `updater` after downloading and extracting the new version:

```powershell
updater.exe D:\Apps\MyApp\data\temp\update\config\update.json
```

Minimal configuration (see [examples/config.json](examples/config.json) for the full example):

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

In the example above, `source` is inside `target/data`, so it must be covered by `preserve`; otherwise the cleaning stage would delete the new version before copying.

## Command Line

```text
updater <config.json>
updater <command> [--json]
```

| Command / option | Description |
|------------------|-------------|
| `<config.json>` | Path to the update configuration file |
| `-h`, `--help` | Show usage, commands, and options |
| `-v`, `--version` | Print the version, e.g. `0.4.0` |
| `--pubkey` | Print the public key used for 'tauri cli' signature |
| `--build-info` | Print build metadata (version, commit, build time, target platform) |
| `--json` | Emit a single JSON object for command output; no effect on `--help` |
| `--` | Stop parsing options; remaining arguments are treated as the configuration path |

Exit codes:

| Exit code | Meaning |
|-----------|---------|
| `0` | Update succeeded, or command succeeded |
| `1` | Usage error, configuration error, log initialization error, or command failure |
| `2` | `wait` stage failed |
| `3` | `update` stage failed (including successful recovery) |
| `4` | `launch` stage failed (including successful recovery) |
| `5` | `recovery` stage failed |

## Configuration

- Schema version: `4`. A mismatched version fails before strict parsing, distinguishing "configuration is too old" from "upgrade the updater".
- JSON Schema: [resources/config.schema.json](resources/config.schema.json) (Draft 2020-12)
- Full example: [examples/config.json](examples/config.json)
- Configuration is parsed as UTF-8 and **rejects unknown fields**. Every path field except `update.preserve` must be absolute.

### Top-level fields

| Field | Required | Description |
|-------|----------|-------------|
| `$schema` | No | JSON Schema association for editors |
| `version` | Yes | Configuration schema version; currently must be `4` |
| `runtime` | No | UI and logging settings for the updater itself |
| `wait` | No | Strategy for waiting for old processes |
| `update` | Yes | Core file replacement settings |
| `backup` | No | Pre-update backup settings |
| `launch` | Yes | New process launch settings |
| `recovery` | No | Failure recovery strategy |

### `runtime`

| Field | Default | Description |
|-------|---------|-------------|
| `headless` | `false` | When `true`, disables the progress line and console logs and never creates a console window; when `false` and no output channel exists, a console window is created after configuration is loaded |
| `log.file` | none | Absolute path to a log file or directory; omitted / `null` / empty string disables file logging. A directory or trailing separator generates a timestamped `.log` name in UTC |
| `log.level.console` | `"info"` | Minimum console log level |
| `log.level.file` | `"info"` | Minimum file log level |

Log levels accept `trace`, `debug`, `info`, `warn`, `error`, and `off` (also `warning` and numeric `0..5`, case-insensitive; an empty string means `info`).

### `wait`

| Field | Default | Description |
|-------|---------|-------------|
| `pids` | `[]` | Old PIDs to wait for; an empty array skips waiting; PIDs must be positive integers |
| `timeout` | `5000` | Wait timeout in milliseconds |
| `force_kill` | `false` | Whether to force-kill surviving processes on timeout; when `false`, timeout fails the stage |
| `interval` | `250` | Polling interval in milliseconds; `0` uses the default |

### `update`

| Field | Required / default | Description |
|-------|--------------------|-------------|
| `source` | Required | Absolute path to the new version directory; must exist and be a directory at runtime |
| `target` | Required | Absolute path to the directory to update; cannot be a volume root |
| `mode` | `"replace"` | `replace`: clean non-preserved contents before copying; `overlay`: copy over existing files without cleaning |
| `preserve` | `[]` | Paths relative to `target`, e.g. `"data"`, `"data/logs"`; non-empty, not absolute, and no `.` / `..` segments |

`preserve` semantics: cleaning and backup skip these paths; restore never overwrites them; copying does not overwrite existing preserved files (new files under a preserved directory may still be written if they do not exist in the target).

### `backup`

| Field | Default | Description |
|-------|---------|-------------|
| `enabled` | `false` | Whether to back up `target` before updating |
| `location` | generated | Absolute backup directory; when omitted, generated next to `target` as `<target-name>.bak-<UTC timestamp>` |
| `cleanup_on_success` | `false` | Whether to delete this backup after a successful `launch`; backups are always kept on failure |

### `launch`

| Field | Required / default | Description |
|-------|--------------------|-------------|
| `execution.mode` | `"direct"` | `direct`: run `execution.path`; `interpreted`: run it through an interpreter |
| `execution.path` | Required | Absolute path to the executable or script |
| `execution.interpreter` | `[]` | Interpreter command and leading arguments; must be non-empty for `interpreted`; the actual command is `interpreter[0]` + `interpreter[1..]` + `path` + `context.args` |
| `context.workspace` | none | Absolute working directory for the child; defaults to the parent directory of `execution.path` |
| `context.args` | none | Extra arguments; omitted / `null` means no arguments |
| `context.env` | none | Environment overlay on top of the updater's inherited environment; same-name keys overwrite |
| `lifecycle.stay_alive` | `0` | `0`: detach and return immediately; `-1`: wait indefinitely for the child and treat a non-zero exit as failure; `>0`: guard for at most that many milliseconds, fail on an early non-zero exit, and leave the child running after the timeout |
| `lifecycle.capture.enabled` | `false` | Capture child output; effective only when `stay_alive != 0` |
| `lifecycle.capture.format` | `"log"` | `log`: timestamped, leveled log lines; `raw`: pass bytes through unchanged |
| `lifecycle.capture.to_file` | `true` | Also write captured output to the log file (bypasses the file log level threshold) |

### `recovery`

| Field | Default | Description |
|-------|---------|-------------|
| `restore` | `false` | Clean `target` and restore the backup on failure; requires `backup.enabled: true` |
| `launch` | `null` | App to relaunch on failure; omitted / `null` means restore only |
| `recovery.launch.execution` | Required when `launch` is set | Executable/interpreter settings for recovery; same rules as `launch.execution` |
| `recovery.launch.context` | inherited | Each field may be omitted / `null` to inherit from top-level `launch.context`; explicit `args: []` or `env: {}` overrides to an empty array/object instead of inheriting |
| `max_attempts` | `1` | Maximum relaunch attempts; must be at least `1` |

Recovery always launches detached and does not inherit `lifecycle.stay_alive` / `capture`. `env` always means "inherit the updater's current environment + overwrite the listed keys"; there is no separate environment-clearing switch.

### Path and layout validation

- `update.source`, `update.target`, `backup.location`, `launch.execution.path`, `launch.context.workspace`, `recovery.launch.execution.path`, `recovery.launch.context.workspace`, and `runtime.log.file` must be absolute paths.
- `update.target` cannot be a volume root.
- `update.source` and `update.target` cannot be equal; `update.target` cannot be inside `update.source` (copying would recurse).
- `update.source` may be inside `update.target`, but must be under a `preserve` entry; otherwise cleaning would delete the source.
- `backup.location` cannot be `update.target` itself or an ancestor of it; when inside `update.target`, it must be under `preserve`; when backup is enabled, it cannot equal or contain/be contained by `update.source`.
- `recovery.restore: true` requires `backup.enabled: true`.
- The updater executable and the current log file are skipped by backup, cleaning, and restore even when they are inside `target`.

## Recovery Behavior

1. When the `update` stage fails, only a **fully completed** backup path is passed to recovery; a partially written backup is never used.
2. When `launch` fails, the backup created by this update is used if available.
3. `recovery.restore`: verifies that the backup exists, cleans `target` (preserving `preserve`, the updater itself, and the log file), then copies the backup back. New files added by the failed update cannot remain as leftovers.
4. `recovery.launch`: builds the command from `execution` and the resolved `context`, launches detached, and retries up to `max_attempts` times.
5. Restore and relaunch are independent: if either fails, the other is still attempted; any error makes recovery return exit code `5`.

## Console and Logging

- The updater is built as a Windows GUI-subsystem executable: when started from a terminal it attaches to the parent console; when stdout is redirected, redirected output is preserved.
- With `headless: false` and no output channel, a console window is created after the configuration is loaded; with `headless: true`, no console is ever created and the progress line and console logs stay disabled.
- Child processes launched by the updater always use `CREATE_NO_WINDOW`, so a missing parent console never causes a new black console window to flash; GUI apps are unaffected.
- Log files are opened in append mode; captured output is always written to the file log when `to_file: true`.

## Building and Releasing

Requires the Rust toolchain, uv, just, PowerShell (`justfile` uses `pwsh`), and Node.js / pnpm (used to install the signing CLI for release artifacts).

Common commands are provided by the root `justfile`; run `just --list` to see every recipe:

```bash
just setup                                       # prepare the local development environment
just doctor                                      # check the environment without modifying it

just check x86_64-pc-windows-msvc                # Rust format / lint and script checks
just test x86_64-pc-windows-msvc                 # refresh generated files and run tests
just format                                      # format script code

just build 0.4.0 x86_64-pc-windows-msvc          # local build; artifacts go to release/Local/<full-version>/
just release 0.4.0                               # write local release manifests

just code                                        # generate build-time code (build_info, etc.)
```

Script tools:

```bash
just msg [options]         # generate the commit changelog under docs/changes/
just diff [options]        # export git change snapshots under docs/diff/
just logs [options]        # download GitHub Actions workflow logs to release/CI-CD/logs
just bump patch            # create a release tag, e.g. just bump patch / just bump prerelease --serial
```

Release artifacts are archives named `updater-<version>-<os>-<arch>.zip` containing `updater.exe`, `README.md`, and `LICENSE` at the root, together with matching `.sig` and `.sha256` files and `latest-*.json` manifests. Manifests include the verification public key `pubkey` at the top level. The GitHub/CNB release body is rendered from the matching version section in `RELEASE_NOTES.md`, including artifact and manifest links plus build metadata; `CHANGELOG.md` records the developer-facing change history.

## Platform Support

| Platform | Architecture | Status |
|----------|--------------|--------|
| Windows | x86_64 | Supported |
| Windows | arm64 | Supported |

The updater currently supports Windows only.

## License

[MIT](LICENSE)
