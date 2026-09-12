package config

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// updBase 提供除 version/wait 外的必填字段（Windows 绝对路径），供各用例复用。
const updBase = `
  "update": { "source": "C:/src", "target": "C:/app" },
  "launch": { "execution": { "path": "C:/app/app.exe" } }
`

func loadBody(t *testing.T, body string) (*Config, error) {
	t.Helper()
	p := filepath.Join(t.TempDir(), "config.json")
	if err := os.WriteFile(p, []byte(body), 0o644); err != nil {
		t.Fatalf("write config: %v", err)
	}
	return Load(p)
}

// loadUpdateBody 以给定 update 字面量装载配置（其余用最小必填集），供备份落点用例复用。
func loadUpdateBody(t *testing.T, update string) (*Config, error) {
	t.Helper()
	body := "{\n\"version\": 2,\n\"update\": " + update + ",\n" +
		`"launch": { "execution": { "path": "C:/app/app.exe" } }` + "\n}"
	return loadBody(t, body)
}

// loadRuntimeBody 以 config version 3（runtime.log 的当前原生形态）装载给定 runtime 字面量。
func loadRuntimeBody(t *testing.T, runtime string) (*Config, error) {
	t.Helper()
	return loadRuntimeBodyV(t, 3, runtime)
}

// loadRuntimeBodyV 以指定 config version 装载给定 runtime 字面量，供跨版本日志字段用例复用。
func loadRuntimeBodyV(t *testing.T, version int, runtime string) (*Config, error) {
	t.Helper()
	body := fmt.Sprintf("{\n\"version\": %d,\n\"runtime\": %s,\n%s\n}", version, runtime, updBase)
	return loadBody(t, body)
}

// loadLifecycleBody 以给定 lifecycle 字面量装载配置，供捕获输出用例复用。
func loadLifecycleBody(t *testing.T, lifecycle string) (*Config, error) {
	t.Helper()
	body := "{\n\"version\": 2,\n\"update\": { \"source\": \"C:/src\", \"target\": \"C:/app\" },\n" +
		`"launch": { "execution": { "path": "C:/app/app.exe" }, "lifecycle": ` + lifecycle + " }\n}"
	return loadBody(t, body)
}

// TestLoadVersionAndWaitNormalize 覆盖 config version 1/2/3 的 wait 字段归一化与互斥校验。
// wait 的形态自 version 2 起未变，故 2 与 3 走同一条路径，1 走 wait.pid 路径。
func TestLoadVersionAndWaitNormalize(t *testing.T) {
	cases := []struct {
		name     string
		version  string // 顶层 version 字面量（含 JSON 类型）
		wait     string // wait 对象 JSON 字面量；空串 = 省略 wait
		wantErr  string // 期望报错子串；空串 = 加载成功
		wantPIDs []int  // 归一化后的 PIDs（仅加载成功时断言）
		wantWarn int    // 期望的非致命告警条数（仅加载成功时断言）
	}{
		{"v1 pid valid", `1`, `{ "pid": 1234 }`, "", []int{1234}, 0},
		{"v1 pid zero", `1`, `{ "pid": 0 }`, "", nil, 0},
		{"v1 pid negative", `1`, `{ "pid": -1 }`, "", nil, 0},
		{"v1 no wait", `1`, ``, "", nil, 0},
		{"v1 pids rejected", `1`, `{ "pids": [1234] }`, "wait.pids requires config version 2", nil, 0},

		{"v2 pids valid", `2`, `{ "pids": [100, 200] }`, "", []int{100, 200}, 0},
		{"v2 pids empty", `2`, `{ "pids": [] }`, "", nil, 0},
		{"v2 no wait", `2`, ``, "", nil, 0},
		{"v2 pids invalid ignored", `2`, `{ "pids": [100, 0, -5] }`, "", []int{100}, 2},
		{"v2 pids all invalid ignored", `2`, `{ "pids": [0, -1] }`, "", nil, 2},
		{"v2 pid rejected", `2`, `{ "pid": 1234 }`, "wait.pid is not supported in config version 2", nil, 0},

		{"v3 pids valid", `3`, `{ "pids": [9] }`, "", []int{9}, 0},
		{"v3 no wait", `3`, ``, "", nil, 0},
		{"v3 pids invalid ignored", `3`, `{ "pids": [9, 0] }`, "", []int{9}, 1},
		{"v3 pid rejected", `3`, `{ "pid": 1234 }`, "wait.pid is not supported in config version 3", nil, 0},

		{"version as string 2", `"2"`, `{ "pids": [7] }`, "", []int{7}, 0},
		{"version as string 3", `"3"`, `{ "pids": [7] }`, "", []int{7}, 0},
		{"version 4 unsupported", `4`, ``, "unsupported config version 4", nil, 0},
		{"version 0 invalid", `0`, ``, "invalid config version 0", nil, 0},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			waitPart := ""
			if c.wait != "" {
				waitPart = `"wait": ` + c.wait + ",\n"
			}
			body := "{\n\"version\": " + c.version + ",\n" + waitPart + updBase + "\n}"
			cfg, err := loadBody(t, body)
			if c.wantErr != "" {
				if err == nil {
					t.Fatalf("want error containing %q, got nil", c.wantErr)
				}
				if !strings.Contains(err.Error(), c.wantErr) {
					t.Fatalf("want error containing %q, got %q", c.wantErr, err)
				}
				return
			}
			if err != nil {
				t.Fatalf("unexpected error: %v", err)
			}
			if len(cfg.Warnings) != c.wantWarn {
				t.Fatalf("warnings = %v, want %d", cfg.Warnings, c.wantWarn)
			}
			if c.wantWarn > 0 && !strings.Contains(cfg.Warnings[0], "ignoring invalid wait.pids") {
				t.Fatalf("unexpected warning text: %v", cfg.Warnings)
			}
			got := cfg.Wait.PIDs
			if len(got) != len(c.wantPIDs) {
				t.Fatalf("PIDs = %v, want %v", got, c.wantPIDs)
			}
			for i := range got {
				if got[i] != c.wantPIDs[i] {
					t.Fatalf("PIDs = %v, want %v", got, c.wantPIDs)
				}
			}
			if cfg.Wait.PID != nil {
				t.Fatalf("PID should be nil after normalize, got %d", *cfg.Wait.PID)
			}
		})
	}
}

// TestBackupLocationPlacement 覆盖 backup.location 与 target 的落点规则：
// target 之外一律放行；target 之内必须同时落在某个 backup.exclude 与某个 update.preserve
// 条目之下（前者保证备份遍历不会自拷贝，后者保证不会被随后的 clean 删掉）。
func TestBackupLocationPlacement(t *testing.T) {
	cases := []struct {
		name     string
		update   string
		wantErr  string // 期望报错子串；空串 = 加载成功
		wantWarn int    // 加载成功时的告警条数
	}{
		{
			"outside target",
			`{ "source": "C:/src", "target": "C:/app", "preserve": [], "backup": { "enabled": true, "location": "C:/bak/app_bak", "exclude": [] } }`,
			"", 0,
		},
		{
			"inside target, under exclude and preserve",
			`{ "source": "C:/src", "target": "C:/app", "preserve": ["C:/app/temp"], "backup": { "enabled": true, "location": "C:/app/temp/upd/backup/portable-backup-1", "exclude": ["C:/app/temp"] } }`,
			"", 1,
		},
		{
			"inside target, missing exclude coverage",
			`{ "source": "C:/src", "target": "C:/app", "preserve": ["C:/app/temp"], "backup": { "enabled": true, "location": "C:/app/temp/upd/backup", "exclude": [] } }`,
			"not inside any update.backup.exclude entry", 0,
		},
		{
			"inside target, missing preserve coverage",
			`{ "source": "C:/src", "target": "C:/app", "preserve": [], "backup": { "enabled": true, "location": "C:/app/temp/upd/backup", "exclude": ["C:/app/temp"] } }`,
			"not inside any update.preserve entry", 0,
		},
		{
			"inside target, no coverage at all",
			`{ "source": "C:/src", "target": "C:/app", "preserve": [], "backup": { "enabled": true, "location": "C:/app/backup", "exclude": [] } }`,
			"not inside any update.backup.exclude entry", 0,
		},
		{
			"inside target, exclude entry is a sibling not an ancestor",
			`{ "source": "C:/src", "target": "C:/app", "preserve": ["C:/app/temp"], "backup": { "enabled": true, "location": "C:/app/other/backup", "exclude": ["C:/app/temp"] } }`,
			"not inside any update.backup.exclude entry", 0,
		},
		{
			"relative location",
			`{ "source": "C:/src", "target": "C:/app", "backup": { "enabled": true, "location": "app_bak" } }`,
			"must be an absolute path", 0,
		},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			cfg, err := loadUpdateBody(t, c.update)
			if c.wantErr != "" {
				if err == nil {
					t.Fatalf("want error containing %q, got nil", c.wantErr)
				}
				if !strings.Contains(err.Error(), c.wantErr) {
					t.Fatalf("want error containing %q, got %q", c.wantErr, err)
				}
				return
			}
			if err != nil {
				t.Fatalf("unexpected error: %v", err)
			}
			if len(cfg.Warnings) != c.wantWarn {
				t.Fatalf("warnings = %v, want %d", cfg.Warnings, c.wantWarn)
			}
			if c.wantWarn > 0 && !strings.Contains(cfg.Warnings[0], "allowed because it is under both") {
				t.Fatalf("unexpected warning text: %v", cfg.Warnings)
			}
			// 默认值不受影响
			if cfg.Update.Backup.CleanupOnSuccess {
				t.Fatalf("cleanupOnSuccess should default to false")
			}
		})
	}
}

// TestLogLevelNormalize 覆盖 config version 3 下 runtime.log 两路级别的默认值与非法值回退
// （v3 的原生级别字段是 runtime.log.level.{console,file}，故本用例不产生跨版本告警）。
func TestLogLevelNormalize(t *testing.T) {
	cases := []struct {
		name        string
		runtime     string
		wantConsole string
		wantFile    string
		wantWarn    int
	}{
		{"省略 log 对象", `{ "headless": false }`, DefaultConsoleLevel, DefaultFileLevel, 0},
		{"空 log 对象", `{ "log": {} }`, DefaultConsoleLevel, DefaultFileLevel, 0},
		{"空 level 对象", `{ "log": { "file": "" } }`, DefaultConsoleLevel, DefaultFileLevel, 0},
		{"两路显式且大小写混合", `{ "log": { "level": { "console": "DEBUG", "file": "Warn" } } }`, "debug", "warn", 0},
		{"warning 别名", `{ "log": { "level": { "console": "warning" } } }`, "warning", DefaultFileLevel, 0},
		{"空串走默认", `{ "log": { "level": { "console": "", "file": "" } } }`, DefaultConsoleLevel, DefaultFileLevel, 0},
		{"控制台非法回退", `{ "log": { "level": { "console": "verbose" } } }`, DefaultConsoleLevel, DefaultFileLevel, 1},
		{"文件非法回退", `{ "log": { "level": { "file": "loud" } } }`, DefaultConsoleLevel, DefaultFileLevel, 1},
		{"两路都非法各记一条", `{ "log": { "level": { "console": "x", "file": "y" } } }`, DefaultConsoleLevel, DefaultFileLevel, 2},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			cfg, err := loadRuntimeBody(t, c.runtime)
			if err != nil {
				t.Fatalf("unexpected error: %v", err)
			}
			if cfg.Runtime.Log.Level.Console != c.wantConsole {
				t.Fatalf("console = %q, want %q", cfg.Runtime.Log.Level.Console, c.wantConsole)
			}
			if cfg.Runtime.Log.Level.File != c.wantFile {
				t.Fatalf("file = %q, want %q", cfg.Runtime.Log.Level.File, c.wantFile)
			}
			if len(cfg.Warnings) != c.wantWarn {
				t.Fatalf("warnings = %v, want %d", cfg.Warnings, c.wantWarn)
			}
			for _, w := range cfg.Warnings {
				if !strings.Contains(w, "falling back to") {
					t.Fatalf("unexpected warning text: %v", cfg.Warnings)
				}
			}
		})
	}
}

// TestLogFieldVersionCompat 覆盖日志字段的跨版本兼容矩阵。
//
// 日志字段形态在 version 3 发生归位：v1/v2 原生 runtime.logFile + 扁平
// runtime.log.consoleLevel / fileLevel，v3 原生 runtime.log.file + runtime.log.level.*。
// 每个版本优先取自己的原生形态，另一形态兜底；被采用的字段若不是该版本的原生字段，
// 记一条告警说明其归属版本。旧字段一律在归一化后清空。
func TestLogFieldVersionCompat(t *testing.T) {
	cases := []struct {
		name        string
		version     int
		runtime     string
		wantErr     string
		wantFile    string
		wantConsole string
		wantFileLvl string
		wantWarn    []string // 逐条 contains 断言，数量亦须一致
	}{
		{
			name: "v1 原生 logFile", version: 1, runtime: `{ "logFile": "C:/logs/a.log" }`,
			wantFile: "C:/logs/a.log", wantConsole: DefaultConsoleLevel, wantFileLvl: DefaultFileLevel,
		},
		{
			name: "v1 取 v2 扁平级别并告警", version: 1,
			runtime:     `{ "log": { "consoleLevel": "debug" } }`,
			wantConsole: "debug", wantFileLvl: DefaultFileLevel,
			wantWarn: []string{
				"runtime.log.consoleLevel requires config version 2: declared version 1",
			},
		},
		{
			name: "v2 原生 logFile + 扁平级别", version: 2,
			runtime:  `{ "logFile": "C:/logs/a.log", "log": { "consoleLevel": "DEBUG", "fileLevel": "warn" } }`,
			wantFile: "C:/logs/a.log", wantConsole: "debug", wantFileLvl: "warn",
		},
		{
			name: "v2 双写时旧字段优先", version: 2,
			runtime:  `{ "logFile": "C:/logs/old.log", "log": { "file": "C:/logs/new.log" } }`,
			wantFile: "C:/logs/old.log", wantConsole: DefaultConsoleLevel, wantFileLvl: DefaultFileLevel,
		},
		{
			name: "v2 取 v3 字段作兜底并告警", version: 2,
			runtime:  `{ "log": { "file": "C:/logs/new.log", "level": { "console": "trace" } } }`,
			wantFile: "C:/logs/new.log", wantConsole: "trace", wantFileLvl: DefaultFileLevel,
			wantWarn: []string{
				"runtime.log.file requires config version 3: declared version 2",
				"runtime.log.level.console requires config version 3: declared version 2",
			},
		},
		{
			name: "v3 原生新字段", version: 3,
			runtime:  `{ "log": { "file": "C:/logs/n.log", "level": { "console": "error", "file": "debug" } } }`,
			wantFile: "C:/logs/n.log", wantConsole: "error", wantFileLvl: "debug",
		},
		{
			name: "v3 双写时新字段优先", version: 3,
			runtime:  `{ "logFile": "C:/logs/old.log", "log": { "file": "C:/logs/new.log" } }`,
			wantFile: "C:/logs/new.log", wantConsole: DefaultConsoleLevel, wantFileLvl: DefaultFileLevel,
		},
		{
			name: "v3 仅旧字段走兜底并告警", version: 3,
			runtime:  `{ "logFile": "C:/logs/old.log", "log": { "consoleLevel": "debug", "fileLevel": "warn" } }`,
			wantFile: "C:/logs/old.log", wantConsole: "debug", wantFileLvl: "warn",
			wantWarn: []string{
				"runtime.logFile is deprecated since config version 3: use runtime.log.file instead",
				"runtime.log.consoleLevel is deprecated since config version 3: use runtime.log.level.console instead",
				"runtime.log.fileLevel is deprecated since config version 3: use runtime.log.level.file instead",
			},
		},
		{
			name: "v3 新旧级别并存时新字段优先且不告警", version: 3,
			runtime:     `{ "log": { "consoleLevel": "debug", "level": { "console": "warn" } } }`,
			wantConsole: "warn", wantFileLvl: DefaultFileLevel,
		},
		{
			name: "v1 兜底迁移后仍校验绝对路径", version: 1,
			runtime: `{ "logFile": "logs/a.log" }`, wantErr: "runtime.log.file must be an absolute path",
		},
		{
			name: "v3 新字段相对路径", version: 3,
			runtime: `{ "log": { "file": "logs/n.log" } }`, wantErr: "runtime.log.file must be an absolute path",
		},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			cfg, err := loadRuntimeBodyV(t, c.version, c.runtime)
			if c.wantErr != "" {
				if err == nil || !strings.Contains(err.Error(), c.wantErr) {
					t.Fatalf("want error containing %q, got %v", c.wantErr, err)
				}
				return
			}
			if err != nil {
				t.Fatalf("unexpected error: %v", err)
			}
			if got := cfg.Runtime.Log.File; got != c.wantFile {
				t.Fatalf("log.file = %q, want %q", got, c.wantFile)
			}
			if got := cfg.Runtime.Log.Level.Console; got != c.wantConsole {
				t.Fatalf("log.level.console = %q, want %q", got, c.wantConsole)
			}
			if got := cfg.Runtime.Log.Level.File; got != c.wantFileLvl {
				t.Fatalf("log.level.file = %q, want %q", got, c.wantFileLvl)
			}
			// 归一化完成后旧字段必须被清空，避免"写入哪个字段"存在歧义
			if cfg.Runtime.LogFile != "" || cfg.Runtime.Log.ConsoleLevel != "" || cfg.Runtime.Log.FileLevel != "" {
				t.Fatalf("legacy log fields should be cleared, got %q / %q / %q",
					cfg.Runtime.LogFile, cfg.Runtime.Log.ConsoleLevel, cfg.Runtime.Log.FileLevel)
			}
			if len(cfg.Warnings) != len(c.wantWarn) {
				t.Fatalf("warnings = %v, want %v", cfg.Warnings, c.wantWarn)
			}
			for i, want := range c.wantWarn {
				if !strings.Contains(cfg.Warnings[i], want) {
					t.Fatalf("warning[%d] = %q, want containing %q", i, cfg.Warnings[i], want)
				}
			}
		})
	}
}

// TestCaptureFields 覆盖 launch.lifecycle 的捕获形态与落盘开关：默认值、显式值与非法枚举。
func TestCaptureFields(t *testing.T) {
	t.Run("默认值", func(t *testing.T) {
		cfg, err := loadLifecycleBody(t, `{ "stayAlive": -1, "captureOutput": true }`)
		if err != nil {
			t.Fatalf("unexpected error: %v", err)
		}
		if got := cfg.Launch.Lifecycle.CaptureFormat; got != CaptureFormatLog {
			t.Fatalf("captureFormat = %q, want %q", got, CaptureFormatLog)
		}
		if !cfg.Launch.Lifecycle.CaptureToFileEnabled() {
			t.Fatalf("captureToFile should default to true")
		}
	})
	t.Run("显式 raw 且不落盘", func(t *testing.T) {
		cfg, err := loadLifecycleBody(t, `{ "stayAlive": -1, "captureOutput": true, "captureFormat": "raw", "captureToFile": false }`)
		if err != nil {
			t.Fatalf("unexpected error: %v", err)
		}
		if got := cfg.Launch.Lifecycle.CaptureFormat; got != CaptureFormatRaw {
			t.Fatalf("captureFormat = %q, want %q", got, CaptureFormatRaw)
		}
		if cfg.Launch.Lifecycle.CaptureToFileEnabled() {
			t.Fatalf("captureToFile should be false")
		}
	})
	t.Run("非法枚举报错", func(t *testing.T) {
		_, err := loadLifecycleBody(t, `{ "captureFormat": "nested" }`)
		if err == nil || !strings.Contains(err.Error(), "launch.lifecycle.captureFormat must be") {
			t.Fatalf("want captureFormat enum error, got %v", err)
		}
	})
}
