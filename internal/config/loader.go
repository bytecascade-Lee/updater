package config

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"updater/pkg/winutil"
)

// 默认值：与 config.schema.json 中的 "default" 一一对应。
const (
	// DefaultConsoleLevel / DefaultFileLevel 取 logrus 的默认级别 Info。
	DefaultConsoleLevel = "info"
	DefaultFileLevel    = "info"
	// DefaultWaitTimeout / DefaultWaitInterval 等待旧进程退出的默认超时与轮询间隔（毫秒）。
	DefaultWaitTimeout  = 5000
	DefaultWaitInterval = 250
	// DefaultMaxAttempts 回滚时启动 fallbackExecutable 的默认尝试次数。
	DefaultMaxAttempts = 1
)

// logLevelNames logrus 接受的级别名（logrus.ParseLevel），用于校验级别字段。
var logLevelNames = []string{"panic", "fatal", "error", "warn", "warning", "info", "debug", "trace"}

// optionalFields 是"省略即取默认值"字段的影子结构。
//
// 值类型无法区分"字段省略"与"显式写了零值"（如 cleanBeforeCopy: false、maxAttempts: 0），
// 故在解析期用指针把这几个字段单独读一遍，填好默认值后即丢弃；运行期只面对值类型，
// 不再需要判空。
type optionalFields struct {
	Wait struct {
		Timeout  *int `json:"timeout"`
		Interval *int `json:"interval"`
	} `json:"wait"`
	Update struct {
		CleanBeforeCopy *bool `json:"cleanBeforeCopy"`
	} `json:"update"`
	Launch struct {
		Lifecycle struct {
			CaptureToFile *bool `json:"captureToFile"`
		} `json:"lifecycle"`
	} `json:"launch"`
	Rollback struct {
		MaxAttempts *int `json:"maxAttempts"`
	} `json:"rollback"`
}

// Load 读取配置文件，应用默认值并执行校验。
//
// 先做版本门再严格解析：旧版配置往往同时带着已被删除的字段（runtime.logFile、
// wait.pid），若先严格解析，报错会落在"未知字段"上而不是"配置过旧"，把处置方向指错。
// 解析本身是严格模式——未知字段直接报错：配置由产家程序生成，出现更新器不认识的字段
// 意味着两端版本不一致或键名拼错，静默忽略只会让"配了却没生效"在运行时才暴露。
func Load(path string) (*Config, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return nil, fmt.Errorf("read config %q: %w", path, err)
	}
	var head struct {
		Version int `json:"version"`
	}
	if err := json.Unmarshal(data, &head); err != nil {
		return nil, fmt.Errorf("parse config %q: %w", path, err)
	}
	if err := checkVersion(head.Version); err != nil {
		return nil, err
	}
	var cfg Config
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if err := dec.Decode(&cfg); err != nil {
		return nil, fmt.Errorf("parse config %q: %w", path, err)
	}
	// 第二遍只读"省略即默认"的几个字段：键集是 Config 的子集，且上一遍已做过类型校验，
	// 正常不会再失败；这里也不能开启未知字段拒绝，否则 Config 的其余键都会被判为未知。
	var opt optionalFields
	if err := json.Unmarshal(data, &opt); err != nil {
		return nil, fmt.Errorf("parse config %q: %w", path, err)
	}
	cfg.applyDefaults(opt)
	if err := cfg.Validate(); err != nil {
		return nil, err
	}
	return &cfg, nil
}

// applyDefaults 按文档规定的默认值填充省略项。
//
// 默认值一次性在解析期填好，运行期只面对取值明确的结构——包括 runtime.log 的级别：
// 只有一个配置版本，不存在"该字段属于别的版本"的歧义，因此可以直接预填。
func (c *Config) applyDefaults(opt optionalFields) {
	if c.Runtime.Log.Level.Console == "" {
		c.Runtime.Log.Level.Console = DefaultConsoleLevel
	}
	if c.Runtime.Log.Level.File == "" {
		c.Runtime.Log.Level.File = DefaultFileLevel
	}
	c.Wait.Timeout = intOr(opt.Wait.Timeout, DefaultWaitTimeout)
	c.Wait.Interval = intOr(opt.Wait.Interval, DefaultWaitInterval)
	c.Update.CleanBeforeCopy = boolOr(opt.Update.CleanBeforeCopy, true)
	if c.Launch.Execution.Mode == "" {
		c.Launch.Execution.Mode = "direct"
	}
	if c.Launch.Lifecycle.CaptureFormat == "" {
		c.Launch.Lifecycle.CaptureFormat = CaptureFormatLog
	}
	c.Launch.Lifecycle.CaptureToFile = boolOr(opt.Launch.Lifecycle.CaptureToFile, true)
	c.Rollback.MaxAttempts = intOr(opt.Rollback.MaxAttempts, DefaultMaxAttempts)
}

// intOr 返回指针所指的值，指针为空（字段省略或写 null）时返回默认值。
func intOr(p *int, def int) int {
	if p == nil {
		return def
	}
	return *p
}

// boolOr 返回指针所指的值，指针为空（字段省略或写 null）时返回默认值。
func boolOr(p *bool, def bool) bool {
	if p == nil {
		return def
	}
	return *p
}

// checkVersion 执行版本门：只认 SupportedConfigVersion。两种错误方向的处置动作相反，
// 故文案分开——过新说明更新器自己落后，过旧说明生成配置的一方落后。
func checkVersion(v int) error {
	switch {
	case v == SupportedConfigVersion:
		return nil
	case v > SupportedConfigVersion:
		return fmt.Errorf(
			"unsupported config version %d: this updater supports config version %d, please upgrade the updater tool",
			v, SupportedConfigVersion,
		)
	default:
		return fmt.Errorf(
			"unsupported config version %d: this updater only accepts config version %d, the config is outdated, please upgrade the program that generates it",
			v, SupportedConfigVersion,
		)
	}
}

// Validate 校验版本号、必填字段、PID 列表、日志级别、绝对路径、launch 枚举与备份落点。
func (c *Config) Validate() error {
	if err := checkVersion(c.Version); err != nil {
		return err
	}

	for i, p := range c.Wait.PIDs {
		if p <= 0 {
			return fmt.Errorf("wait.pids[%d] = %d: pid must be a positive integer", i, p)
		}
	}
	// 默认值在解析期填好，此处 0 只可能是显式写入——0 次尝试等于回滚必然失败。
	if c.Rollback.MaxAttempts < 1 {
		return fmt.Errorf("rollback.maxAttempts must be at least 1, got %d", c.Rollback.MaxAttempts)
	}

	// 日志级别：大小写不敏感，统一归一化为小写；非法名称直接报错而不是回退默认级别。
	for _, f := range []struct {
		name  string
		value *string
	}{
		{"runtime.log.level.console", &c.Runtime.Log.Level.Console},
		{"runtime.log.level.file", &c.Runtime.Log.Level.File},
	} {
		v, err := parseLevel(*f.value)
		if err != nil {
			return fmt.Errorf("%s: %w", f.name, err)
		}
		*f.value = v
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
	if f := c.Launch.Lifecycle.CaptureFormat; f != CaptureFormatLog && f != CaptureFormatRaw {
		return fmt.Errorf("launch.lifecycle.captureFormat must be %q or %q, got %q", CaptureFormatLog, CaptureFormatRaw, f)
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
		loc := c.Update.Backup.Location
		if !filepath.IsAbs(loc) {
			return fmt.Errorf("update.backup.location must be an absolute path: %q", loc)
		}
		if winutil.IsPathInside(loc, c.Update.Target) {
			// 位于 target 内部是允许的，但落点必须同时处于"排除"与"保留"的子树里，
			// 两个条件缺一不可（二者都是按目录前缀命中的整树短路，与运行时判定同构）：
			//   · 命中某个 backup.exclude 条目 → 备份遍历在该条目处 SkipDir，
			//     不会把备份写进自己正在遍历的源树（否则是无界自拷贝）；
			//   · 命中某个 update.preserve 条目 → clean 阶段在该条目处跳过整棵子树，
			//     备份不会在"刚做完"之后立刻被删（否则回滚必然无备份可用）。
			// 只认用户显式声明的列表：隐式注入项（updater 自身 / 日志文件）不作为放行依据。
			// 满足条件仍属反常配置，放行提示由 runner.Preflight 在 --check 时给出。
			if !winutil.PathInSet(loc, normPathSet(c.Update.Backup.Exclude)) {
				return fmt.Errorf(
					"update.backup.location %q is inside update.target %q but is not inside any update.backup.exclude entry: the backup would copy the target into itself",
					loc, c.Update.Target,
				)
			}
			if !winutil.PathInSet(loc, normPathSet(c.Update.Preserve)) {
				return fmt.Errorf(
					"update.backup.location %q is inside update.target %q but is not inside any update.preserve entry: the backup would be deleted by the clean step that runs right after it",
					loc, c.Update.Target,
				)
			}
		}
	}
	if c.Rollback.FallbackExecutable != "" && !filepath.IsAbs(c.Rollback.FallbackExecutable) {
		return fmt.Errorf("rollback.fallbackExecutable must be an absolute path: %q", c.Rollback.FallbackExecutable)
	}
	if c.Runtime.Log.File != "" && !filepath.IsAbs(c.Runtime.Log.File) {
		return fmt.Errorf("runtime.log.file must be an absolute path: %q", c.Runtime.Log.File)
	}
	// workspace 为空时由 launch 阶段填充默认值（path 的父目录）；非空则必须为绝对路径
	if c.Launch.Context.Workspace != "" && !filepath.IsAbs(c.Launch.Context.Workspace) {
		return fmt.Errorf("launch.context.workspace must be an absolute path: %q", c.Launch.Context.Workspace)
	}
	return nil
}

// parseLevel 校验并归一化单个级别名，返回可被 logrus 直接解析的小写级别名。
func parseLevel(value string) (string, error) {
	v := strings.ToLower(strings.TrimSpace(value))
	for _, name := range logLevelNames {
		if v == name {
			return v, nil
		}
	}
	return "", fmt.Errorf("invalid log level %q: expected one of %s", value, strings.Join(logLevelNames, ", "))
}

// normPathSet 把路径列表归一化为 winutil.PathInSet 可直接使用的集合，
// 与 runner 侧运行时构建的排除 / 保留集合同构（归一化形式 + 目录前缀命中）。
func normPathSet(paths []string) map[string]struct{} {
	set := make(map[string]struct{}, len(paths))
	for _, p := range paths {
		set[winutil.NormPath(p)] = struct{}{}
	}
	return set
}
