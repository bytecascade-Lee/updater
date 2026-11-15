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
	body := fmt.Sprintf("{\n\"version\": %d,\n\"update\": %s,\n", SupportedConfigVersion, update) +
		`"launch": { "execution": { "path": "C:/app/app.exe" } }` + "\n}"
	return loadBody(t, body)
}

// loadRuntimeBody 以当前配置版本装载给定 runtime 字面量，供日志字段用例复用。
func loadRuntimeBody(t *testing.T, runtime string) (*Config, error) {
	t.Helper()
	body := fmt.Sprintf("{\n\"version\": %d,\n\"runtime\": %s,\n%s\n}", SupportedConfigVersion, runtime, updBase)
	return loadBody(t, body)
}

// loadWaitBody 以当前配置版本装载给定 wait 字面量（空串 = 省略 wait）。
func loadWaitBody(t *testing.T, wait string) (*Config, error) {
	t.Helper()
	waitPart := ""
	if wait != "" {
		waitPart = `"wait": ` + wait + ",\n"
	}
	body := fmt.Sprintf("{\n\"version\": %d,\n%s%s\n}", SupportedConfigVersion, waitPart, updBase)
	return loadBody(t, body)
}

// loadLifecycleBody 以给定 lifecycle 字面量装载配置，供捕获输出用例复用。
func loadLifecycleBody(t *testing.T, lifecycle string) (*Config, error) {
	t.Helper()
	body := fmt.Sprintf("{\n\"version\": %d,\n", SupportedConfigVersion) +
		`"update": { "source": "C:/src", "target": "C:/app" },` + "\n" +
		`"launch": { "execution": { "path": "C:/app/app.exe" }, "lifecycle": ` + lifecycle + " }\n}"
	return loadBody(t, body)
}

// TestConfigVersionGate 覆盖版本门：只接受 SupportedConfigVersion，且过新 / 过旧
// 给出方向相反、处置动作不同的报错。
func TestConfigVersionGate(t *testing.T) {
	cases := []struct {
		name     string
		version  string // 顶层 version 字面量（含 JSON 类型）
		wantErr  string // 期望报错子串；空串 = 加载成功
		wantHint string // 额外断言：报错必须包含的处置提示
	}{
		{name: "当前版本", version: fmt.Sprint(SupportedConfigVersion)},
		{
			name: "过旧 v1", version: `1`,
			wantErr:  "unsupported config version 1",
			wantHint: "the config is outdated, please upgrade the program that generates it",
		},
		{
			name: "过旧 v2", version: `2`,
			wantErr:  "unsupported config version 2",
			wantHint: "the config is outdated, please upgrade the program that generates it",
		},
		{
			name: "过新", version: fmt.Sprint(SupportedConfigVersion + 1),
			wantErr:  "unsupported config version 4",
			wantHint: "please upgrade the updater tool",
		},
		{
			name: "非法 0", version: `0`,
			wantErr:  "unsupported config version 0",
			wantHint: "the config is outdated",
		},
		{
			name: "版本号写成字符串", version: `"3"`,
			wantErr: "cannot unmarshal string",
		},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			body := "{\n\"version\": " + c.version + ",\n" + updBase + "\n}"
			_, err := loadBody(t, body)
			if c.wantErr == "" {
				if err != nil {
					t.Fatalf("unexpected error: %v", err)
				}
				return
			}
			if err == nil {
				t.Fatalf("want error containing %q, got nil", c.wantErr)
			}
			if !strings.Contains(err.Error(), c.wantErr) {
				t.Fatalf("want error containing %q, got %q", c.wantErr, err)
			}
			if c.wantHint != "" && !strings.Contains(err.Error(), c.wantHint) {
				t.Fatalf("want error containing hint %q, got %q", c.wantHint, err)
			}
		})
	}
}

// TestWaitPIDs 覆盖 wait.pids 的取值：省略 / 空数组跳过等待，正整数放行，
// 非正整数直接报错（不再"告警后忽略"，避免等待阶段被静默跳过）。
func TestWaitPIDs(t *testing.T) {
	cases := []struct {
		name     string
		wait     string
		wantErr  string
		wantPIDs []int
	}{
		{name: "省略 wait", wait: ""},
		{name: "空对象", wait: `{}`},
		{name: "空数组", wait: `{ "pids": [] }`},
		{name: "多个 PID", wait: `{ "pids": [100, 200] }`, wantPIDs: []int{100, 200}},
		{name: "零值报错", wait: `{ "pids": [100, 0] }`, wantErr: "wait.pids[1] = 0: pid must be a positive integer"},
		{name: "负值报错", wait: `{ "pids": [-5] }`, wantErr: "wait.pids[0] = -5: pid must be a positive integer"},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			cfg, err := loadWaitBody(t, c.wait)
			if c.wantErr != "" {
				if err == nil || !strings.Contains(err.Error(), c.wantErr) {
					t.Fatalf("want error containing %q, got %v", c.wantErr, err)
				}
				return
			}
			if err != nil {
				t.Fatalf("unexpected error: %v", err)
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
		})
	}
}

// TestBackupLocationPlacement 覆盖 backup.location 与 target 的落点规则：
// target 之外一律放行；target 之内必须同时落在某个 backup.exclude 与某个 update.preserve
// 条目之下（前者保证备份遍历不会自拷贝，后者保证不会被随后的 clean 删掉）。
func TestBackupLocationPlacement(t *testing.T) {
	cases := []struct {
		name    string
		update  string
		wantErr string // 期望报错子串；空串 = 加载成功
	}{
		{
			"outside target",
			`{ "source": "C:/src", "target": "C:/app", "preserve": [], "backup": { "enabled": true, "location": "C:/bak/app_bak", "exclude": [] } }`,
			"",
		},
		{
			"inside target, under exclude and preserve",
			`{ "source": "C:/src", "target": "C:/app", "preserve": ["C:/app/temp"], "backup": { "enabled": true, "location": "C:/app/temp/upd/backup/portable-backup-1", "exclude": ["C:/app/temp"] } }`,
			"",
		},
		{
			"inside target, missing exclude coverage",
			`{ "source": "C:/src", "target": "C:/app", "preserve": ["C:/app/temp"], "backup": { "enabled": true, "location": "C:/app/temp/upd/backup", "exclude": [] } }`,
			"not inside any update.backup.exclude entry",
		},
		{
			"inside target, missing preserve coverage",
			`{ "source": "C:/src", "target": "C:/app", "preserve": [], "backup": { "enabled": true, "location": "C:/app/temp/upd/backup", "exclude": ["C:/app/temp"] } }`,
			"not inside any update.preserve entry",
		},
		{
			"inside target, no coverage at all",
			`{ "source": "C:/src", "target": "C:/app", "preserve": [], "backup": { "enabled": true, "location": "C:/app/backup", "exclude": [] } }`,
			"not inside any update.backup.exclude entry",
		},
		{
			"inside target, exclude entry is a sibling not an ancestor",
			`{ "source": "C:/src", "target": "C:/app", "preserve": ["C:/app/temp"], "backup": { "enabled": true, "location": "C:/app/other/backup", "exclude": ["C:/app/temp"] } }`,
			"not inside any update.backup.exclude entry",
		},
		{
			"relative location",
			`{ "source": "C:/src", "target": "C:/app", "backup": { "enabled": true, "location": "app_bak" } }`,
			"must be an absolute path",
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
			// 默认值不受影响
			if cfg.Update.Backup.CleanupOnSuccess {
				t.Fatalf("cleanupOnSuccess should default to false")
			}
		})
	}
}

// TestLogLevelNormalize 覆盖 runtime.log.level 两路的默认值、大小写归一化与非法值报错。
func TestLogLevelNormalize(t *testing.T) {
	cases := []struct {
		name        string
		runtime     string
		wantConsole string
		wantFile    string
		wantErr     string
	}{
		{name: "省略 log 对象", runtime: `{ "headless": false }`, wantConsole: DefaultConsoleLevel, wantFile: DefaultFileLevel},
		{name: "空 log 对象", runtime: `{ "log": {} }`, wantConsole: DefaultConsoleLevel, wantFile: DefaultFileLevel},
		{name: "空 level 对象", runtime: `{ "log": { "file": "" } }`, wantConsole: DefaultConsoleLevel, wantFile: DefaultFileLevel},
		{name: "两路显式且大小写混合", runtime: `{ "log": { "level": { "console": "DEBUG", "file": "Warn" } } }`, wantConsole: "debug", wantFile: "warn"},
		{name: "warning 别名", runtime: `{ "log": { "level": { "console": "warning" } } }`, wantConsole: "warning", wantFile: DefaultFileLevel},
		{name: "空串走默认", runtime: `{ "log": { "level": { "console": "", "file": "" } } }`, wantConsole: DefaultConsoleLevel, wantFile: DefaultFileLevel},
		{name: "控制台非法报错", runtime: `{ "log": { "level": { "console": "verbose" } } }`, wantErr: `runtime.log.level.console: invalid log level "verbose"`},
		{name: "文件非法报错", runtime: `{ "log": { "level": { "file": "loud" } } }`, wantErr: `runtime.log.level.file: invalid log level "loud"`},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			cfg, err := loadRuntimeBody(t, c.runtime)
			if c.wantErr != "" {
				if err == nil || !strings.Contains(err.Error(), c.wantErr) {
					t.Fatalf("want error containing %q, got %v", c.wantErr, err)
				}
				return
			}
			if err != nil {
				t.Fatalf("unexpected error: %v", err)
			}
			if cfg.Runtime.Log.Level.Console != c.wantConsole {
				t.Fatalf("console = %q, want %q", cfg.Runtime.Log.Level.Console, c.wantConsole)
			}
			if cfg.Runtime.Log.Level.File != c.wantFile {
				t.Fatalf("file = %q, want %q", cfg.Runtime.Log.Level.File, c.wantFile)
			}
		})
	}
}

// TestRuntimeLogFileAbsolutePath 覆盖 runtime.log.file 的绝对路径约束。
func TestRuntimeLogFileAbsolutePath(t *testing.T) {
	if _, err := loadRuntimeBody(t, `{ "log": { "file": "logs/n.log" } }`); err == nil ||
		!strings.Contains(err.Error(), "runtime.log.file must be an absolute path") {
		t.Fatalf("want absolute path error, got %v", err)
	}
	if cfg, err := loadRuntimeBody(t, `{ "log": { "file": "C:/logs/n.log" } }`); err != nil {
		t.Fatalf("unexpected error: %v", err)
	} else if cfg.Runtime.Log.File != "C:/logs/n.log" {
		t.Fatalf("log.file = %q, want %q", cfg.Runtime.Log.File, "C:/logs/n.log")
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
		if !cfg.Launch.Lifecycle.CaptureToFile {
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
		if cfg.Launch.Lifecycle.CaptureToFile {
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

// TestDefaultsResolution 覆盖"省略即默认值"的字段：省略时由解析期填好默认值，
// 显式给出的零值（false / 0）必须原样保留，不被默认值覆盖。
func TestDefaultsResolution(t *testing.T) {
	t.Run("全部省略", func(t *testing.T) {
		cfg, err := loadBody(t, fmt.Sprintf("{\n\"version\": %d,\n%s\n}", SupportedConfigVersion, updBase))
		if err != nil {
			t.Fatalf("unexpected error: %v", err)
		}
		if cfg.Wait.Timeout != DefaultWaitTimeout {
			t.Fatalf("wait.timeout = %d, want %d", cfg.Wait.Timeout, DefaultWaitTimeout)
		}
		if cfg.Wait.Interval != DefaultWaitInterval {
			t.Fatalf("wait.interval = %d, want %d", cfg.Wait.Interval, DefaultWaitInterval)
		}
		if !cfg.Update.CleanBeforeCopy {
			t.Fatalf("cleanBeforeCopy should default to true")
		}
		if !cfg.Launch.Lifecycle.CaptureToFile {
			t.Fatalf("captureToFile should default to true")
		}
		if cfg.Rollback.MaxAttempts != DefaultMaxAttempts {
			t.Fatalf("rollback.maxAttempts = %d, want %d", cfg.Rollback.MaxAttempts, DefaultMaxAttempts)
		}
	})

	t.Run("显式零值保留", func(t *testing.T) {
		body := fmt.Sprintf(`{
"version": %d,
"wait": { "timeout": 0, "interval": 0 },
"update": { "source": "C:/src", "target": "C:/app", "cleanBeforeCopy": false },
"launch": { "execution": { "path": "C:/app/app.exe" }, "lifecycle": { "captureToFile": false } },
"rollback": { "maxAttempts": 3 }
}`, SupportedConfigVersion)
		cfg, err := loadBody(t, body)
		if err != nil {
			t.Fatalf("unexpected error: %v", err)
		}
		if cfg.Wait.Timeout != 0 || cfg.Wait.Interval != 0 {
			t.Fatalf("timeout/interval = %d/%d, want 0/0", cfg.Wait.Timeout, cfg.Wait.Interval)
		}
		if cfg.Update.CleanBeforeCopy {
			t.Fatalf("cleanBeforeCopy should stay false")
		}
		if cfg.Launch.Lifecycle.CaptureToFile {
			t.Fatalf("captureToFile should stay false")
		}
		if cfg.Rollback.MaxAttempts != 3 {
			t.Fatalf("rollback.maxAttempts = %d, want 3", cfg.Rollback.MaxAttempts)
		}
	})

	t.Run("maxAttempts 小于 1 报错", func(t *testing.T) {
		body := fmt.Sprintf(`{
"version": %d,
"update": { "source": "C:/src", "target": "C:/app" },
"launch": { "execution": { "path": "C:/app/app.exe" } },
"rollback": { "maxAttempts": 0 }
}`, SupportedConfigVersion)
		_, err := loadBody(t, body)
		if err == nil || !strings.Contains(err.Error(), "rollback.maxAttempts must be at least 1") {
			t.Fatalf("want maxAttempts validation error, got %v", err)
		}
	})
}

// TestRejectUnknownFields 覆盖严格解析：任何更新器不认识的键都必须报错，
// 包括拼写错误（timeoutt）与被删除的旧版字段（runtime.logFile / wait.pid），
// 以及编辑器关联指令 "$schema" 必须被放行。
func TestRejectUnknownFields(t *testing.T) {
	cases := []struct {
		name    string
		body    string
		wantErr string
	}{
		{
			name:    "顶层未知字段",
			body:    fmt.Sprintf("{\n\"version\": %d,\n%s,\n\"unknown\": 1\n}", SupportedConfigVersion, updBase),
			wantErr: `unknown field "unknown"`,
		},
		{
			name:    "嵌套拼写错误",
			body:    fmt.Sprintf("{\n\"version\": %d,\n\"wait\": { \"timeoutt\": 1 },\n%s\n}", SupportedConfigVersion, updBase),
			wantErr: `unknown field "timeoutt"`,
		},
		{
			name:    "旧版 logFile 被拒",
			body:    fmt.Sprintf("{\n\"version\": %d,\n\"runtime\": { \"logFile\": \"C:/logs/a.log\" },\n%s\n}", SupportedConfigVersion, updBase),
			wantErr: `unknown field "logFile"`,
		},
		{
			name:    "旧版 wait.pid 被拒",
			body:    fmt.Sprintf("{\n\"version\": %d,\n\"wait\": { \"pid\": 1234 },\n%s\n}", SupportedConfigVersion, updBase),
			wantErr: `unknown field "pid"`,
		},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			_, err := loadBody(t, c.body)
			if err == nil || !strings.Contains(err.Error(), c.wantErr) {
				t.Fatalf("want error containing %q, got %v", c.wantErr, err)
			}
		})
	}

	t.Run("$schema 放行", func(t *testing.T) {
		body := fmt.Sprintf("{\n\"$schema\": \"./config.schema.json\",\n\"version\": %d,\n%s\n}", SupportedConfigVersion, updBase)
		if _, err := loadBody(t, body); err != nil {
			t.Fatalf("$schema should be accepted, got %v", err)
		}
	})
}

// TestLegacyConfigReportsVersionFirst 旧版配置通常同时带着已删除的字段
// （runtime.logFile / wait.pid）。版本门必须先于严格解析生效，否则报错会指向
// "未知字段 logFile"，把用户引向错误的处置方向。
func TestLegacyConfigReportsVersionFirst(t *testing.T) {
	body := `{
"version": 1,
"runtime": { "logFile": "C:/logs/a.log" },
"wait": { "pid": 1234 },
"update": { "source": "C:/src", "target": "C:/app" },
"launch": { "execution": { "path": "C:/app/app.exe" } }
}`
	_, err := loadBody(t, body)
	if err == nil || !strings.Contains(err.Error(), "unsupported config version 1") {
		t.Fatalf("want version gate error first, got %v", err)
	}
}
