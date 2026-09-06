package config

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"

	"updater/pkg/winutil"
)

// Load 读取配置文件，应用默认值并执行校验。
func Load(path string) (*Config, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return nil, fmt.Errorf("read config %q: %w", path, err)
	}
	var cfg Config
	if err := json.Unmarshal(data, &cfg); err != nil {
		return nil, fmt.Errorf("parse config %q: %w", path, err)
	}
	cfg.applyDefaults()
	if err := cfg.normalize(); err != nil {
		return nil, err
	}
	if err := cfg.Validate(); err != nil {
		return nil, err
	}
	return &cfg, nil
}

// normalize 按配置 version 把 wait 归一化为统一的 PIDs 内部表示。
//
// version 1（旧产家兼容）：仅认 wait.pid，pid > 0 时折入 PIDs；出现非空
// wait.pids 视为产家把 version 写错，直接报错以免等待被静默跳过。
// version 2（推荐结构）：仅认 wait.pids；出现 wait.pid 直接报错，避免未知
// 字段被 Go 静默忽略导致 wait 阶段被跳过。pids 中的非正整数元素不阻断流程，
// 记入 Config.Warnings 后内部忽略，避免产家配置瑕疵导致无法更新与重启。
func (c *Config) normalize() error {
	w := &c.Wait
	switch v := int(c.Version); v {
	case 1:
		if len(w.PIDs) > 0 {
			return errors.New("wait.pids requires config version 2: version 1 only supports wait.pid")
		}
		if w.PID != nil && *w.PID > 0 {
			w.PIDs = []int{*w.PID}
		}
		w.PID = nil
	case 2:
		if w.PID != nil {
			return errors.New("wait.pid is not supported in config version 2: use wait.pids instead")
		}
		valid := w.PIDs[:0]
		for i, p := range w.PIDs {
			if p <= 0 {
				c.Warnings = append(c.Warnings, fmt.Sprintf("ignoring invalid wait.pids[%d]=%d: pid must be a positive integer", i, p))
				continue
			}
			valid = append(valid, p)
		}
		w.PIDs = valid
	}
	return nil
}

// applyDefaults 填充文档规定的默认值。
func (c *Config) applyDefaults() {
	if c.Wait.Timeout == nil {
		c.Wait.Timeout = new(5000)
	}
	if c.Wait.Interval == nil {
		c.Wait.Interval = new(250)
	}
	if c.Update.CleanBeforeCopy == nil {
		c.Update.CleanBeforeCopy = new(true)
	}
	if c.Launch.Execution.Mode == "" {
		c.Launch.Execution.Mode = "direct"
	}
	if c.Rollback.MaxAttempts == nil {
		c.Rollback.MaxAttempts = new(1)
	}
}

// Validate 校验版本号、必填字段、绝对路径与 backup.location 位置。
func (c *Config) Validate() error {
	switch v := int(c.Version); {
	case v == 1 || v == 2:
		// 当前支持版本：1 = 旧产家兼容路径（wait.pid），2 = 推荐结构（wait.pids）
	case v > 2:
		return fmt.Errorf("unsupported config version %d: please upgrade the updater tool", v)
	default:
		return fmt.Errorf("invalid config version %d: expected 1 or 2", v)
	}

	if c.Update.Source == "" {
		return errors.New("update.source is required")
	}
	if c.Update.Target == "" {
		return errors.New("update.target is required")
	}
	if c.Launch.Execution.Path == "" {
		return errors.New("launch.execution.path is required")
	}
	if m := c.Launch.Execution.Mode; m != "direct" && m != "interpreted" {
		return fmt.Errorf("launch.execution.mode must be \"direct\" or \"interpreted\", got %q", m)
	}

	// 绝对路径强制
	for _, f := range []struct {
		name string
		path string
	}{
		{"update.source", c.Update.Source},
		{"update.target", c.Update.Target},
		{"launch.execution.path", c.Launch.Execution.Path},
	} {
		if !filepath.IsAbs(f.path) {
			return fmt.Errorf("%s must be an absolute path: %q", f.name, f.path)
		}
	}
	for _, p := range c.Update.Preserve {
		if !filepath.IsAbs(p) {
			return fmt.Errorf("update.preserve entries must be absolute paths: %q", p)
		}
	}
	if c.Update.Backup.Location != "" {
		if !filepath.IsAbs(c.Update.Backup.Location) {
			return fmt.Errorf("update.backup.location must be an absolute path: %q", c.Update.Backup.Location)
		}
		if winutil.IsPathInside(c.Update.Backup.Location, c.Update.Target) {
			return errors.New("update.backup.location cannot be inside target")
		}
	}
	if c.Rollback.FallbackExecutable != "" && !filepath.IsAbs(c.Rollback.FallbackExecutable) {
		return fmt.Errorf("rollback.fallbackExecutable must be an absolute path: %q", c.Rollback.FallbackExecutable)
	}
	if c.Runtime.LogFile != "" && !filepath.IsAbs(c.Runtime.LogFile) {
		return fmt.Errorf("runtime.logFile must be an absolute path: %q", c.Runtime.LogFile)
	}
	// workspace 为空时由 launch 阶段填充默认值（path 的父目录）；非空则必须为绝对路径
	if c.Launch.Context.Workspace != "" && !filepath.IsAbs(c.Launch.Context.Workspace) {
		return fmt.Errorf("launch.context.workspace must be an absolute path: %q", c.Launch.Context.Workspace)
	}
	return nil
}
