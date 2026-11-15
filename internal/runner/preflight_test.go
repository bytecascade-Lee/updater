package runner

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"updater/internal/config"
)

func TestPreflightOK(t *testing.T) {
	dir := t.TempDir()
	src := filepath.Join(dir, "src")
	tgt := filepath.Join(dir, "app")
	exe := filepath.Join(dir, "app.exe")
	if err := os.MkdirAll(src, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(tgt, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(exe, []byte("x"), 0o755); err != nil {
		t.Fatal(err)
	}
	cfg := &config.Config{
		Update: config.Update{Source: src, Target: tgt},
		Launch: config.Launch{Execution: config.Execution{Path: exe}},
	}
	res := Preflight(cfg)
	if len(res.Errors) != 0 {
		t.Fatalf("unexpected errors: %v", res.Errors)
	}
	if len(res.Warnings) != 0 {
		t.Fatalf("unexpected warnings: %v", res.Warnings)
	}
}

func TestPreflightMissingSource(t *testing.T) {
	dir := t.TempDir()
	cfg := &config.Config{
		Update: config.Update{Source: filepath.Join(dir, "no-src"), Target: dir},
		Launch: config.Launch{Execution: config.Execution{Path: filepath.Join(dir, "app.exe")}},
	}
	res := Preflight(cfg)
	if len(res.Errors) == 0 || !strings.Contains(res.Errors[0], "update.source") {
		t.Fatalf("want error about update.source, got %v", res.Errors)
	}
}

func TestPreflightSourceIsFile(t *testing.T) {
	dir := t.TempDir()
	file := filepath.Join(dir, "src.txt")
	if err := os.WriteFile(file, []byte("x"), 0o644); err != nil {
		t.Fatal(err)
	}
	cfg := &config.Config{
		Update: config.Update{Source: file, Target: dir},
		Launch: config.Launch{Execution: config.Execution{Path: file}},
	}
	res := Preflight(cfg)
	if len(res.Errors) == 0 || !strings.Contains(res.Errors[0], "not a directory") {
		t.Fatalf("want not-a-directory error, got %v", res.Errors)
	}
}

func TestPreflightLogFileWarnings(t *testing.T) {
	dir := t.TempDir()
	tgt := filepath.Join(dir, "app")
	exe := filepath.Join(dir, "app.exe")
	if err := os.MkdirAll(tgt, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(exe, []byte("x"), 0o755); err != nil {
		t.Fatal(err)
	}
	// 日志文件位于 target 内：只读预检应给出非致命警告，不阻断
	logInside := filepath.Join(tgt, "logs", "up.log")
	cfg := &config.Config{
		Runtime: config.Runtime{Log: config.Log{File: logInside}},
		Update:  config.Update{Source: dir, Target: tgt},
		Launch:  config.Launch{Execution: config.Execution{Path: exe}},
	}
	res := Preflight(cfg)
	if len(res.Errors) != 0 {
		t.Fatalf("unexpected errors: %v", res.Errors)
	}
	if len(res.Warnings) == 0 || !strings.Contains(res.Warnings[0], "runtime.log.file") {
		t.Fatalf("want warning about runtime.log.file inside target, got %v", res.Warnings)
	}
}

// TestPreflightBackupLocationInsideTarget 备份落点位于 target 内部时，config 层已强制
// 要求它同时落在 backup.exclude 与 update.preserve 之下；预检需把这一放行结论提示出来。
func TestPreflightBackupLocationInsideTarget(t *testing.T) {
	dir := t.TempDir()
	src := filepath.Join(dir, "src")
	tgt := filepath.Join(dir, "app")
	exe := filepath.Join(dir, "app.exe")
	for _, d := range []string{src, tgt} {
		if err := os.MkdirAll(d, 0o755); err != nil {
			t.Fatal(err)
		}
	}
	if err := os.WriteFile(exe, []byte("x"), 0o755); err != nil {
		t.Fatal(err)
	}
	cfg := &config.Config{
		Update: config.Update{
			Source: src,
			Target: tgt,
			Backup: config.Backup{Enabled: true, Location: filepath.Join(tgt, "temp", "backup")},
		},
		Launch: config.Launch{Execution: config.Execution{Path: exe}},
	}
	res := Preflight(cfg)
	if len(res.Errors) != 0 {
		t.Fatalf("unexpected errors: %v", res.Errors)
	}
	if len(res.Warnings) == 0 || !strings.Contains(res.Warnings[0], "update.backup.location") {
		t.Fatalf("want warning about backup location inside target, got %v", res.Warnings)
	}
}
