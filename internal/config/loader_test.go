package config

import (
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

// TestLoadVersionAndWaitNormalize 覆盖 config version 1/2 的 wait 字段归一化与互斥校验。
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

		{"version as string 2", `"2"`, `{ "pids": [7] }`, "", []int{7}, 0},
		{"version 3 unsupported", `3`, ``, "unsupported config version 3", nil, 0},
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
