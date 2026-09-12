package config

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"updater/pkg/winutil"
)

// 日志级别默认值：取 logrus 的默认级别 Info，保证不配置分级时行为与旧版一致。
const (
	DefaultConsoleLevel = "info"
	DefaultFileLevel    = "info"
)

// logLevelNames logrus 接受的级别名（logrus.ParseLevel），用于校验与归一化。
var logLevelNames = []string{"panic", "fatal", "error", "warn", "warning", "info", "debug", "trace"}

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
	cfg.normalizeLog()
	if err := cfg.Validate(); err != nil {
		return nil, err
	}
	return &cfg, nil
}

// normalize 按配置 version 把 wait 归一化为统一的 PIDs 内部表示。
//
// version 1（旧产家兼容）：仅认 wait.pid，pid > 0 时折入 PIDs；出现非空
// wait.pids 视为产家把 version 写错，直接报错以免等待被静默跳过。
// version 2 / 3（wait 形态自 version 2 起未变）：仅认 wait.pids；出现 wait.pid
// 直接报错，避免未知字段被 Go 静默忽略导致 wait 阶段被跳过。pids 中的非正整数
// 元素不阻断流程，记入 Config.Warnings 后内部忽略，避免产家配置瑕疵导致无法更新与重启。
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
	case 2, 3:
		if w.PID != nil {
			return fmt.Errorf("wait.pid is not supported in config version %d: use wait.pids instead", v)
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

// logFieldCandidate 日志字段候选，用于按"所声明 version 的原生形态优先、其余形态兜底"
// 的次序挑选字段值。min/max 描述该字段作为原生字段存在的 version 区间：
// 早于 min 或晚于 max（max 为 0 表示此后仍原生）的版本采用它都属于"跨版本使用"，
// 会记一条说明其归属版本的告警。
type logFieldCandidate struct {
	path string // 字段的规范 JSON 路径，用于告警文案
	val  string // 字段当前取值
	min  int    // 最早成为原生字段的 config version
	max  int    // 最后一个以它为原生字段的 config version；0 = 不限
}

// logFieldPair 返回 [旧形态字段, 新形态字段] 两个候选并决定先后：v1/v2 的日志形态落在
// 旧字段上，v3 落在新字段上；排在前的候选优先被采用，另一个留作兜底。
func logFieldPair(v int, legacy, newer logFieldCandidate) []logFieldCandidate {
	if v >= 3 {
		return []logFieldCandidate{newer, legacy}
	}
	return []logFieldCandidate{legacy, newer}
}

// adoptLogField 取候选中的第一个非空值作为槽位 slot 的最终取值（规范 JSON 路径）。
//
// 被采用的字段若不是所声明 version 的原生字段，记一条告警而不阻断更新：比声明版本新
// 说明该字段需要更高版本的配置（旧更新器会忽略它），比声明版本旧说明该字段已弃用。
func adoptLogField(slot string, declared int, cands []logFieldCandidate, warnings *[]string) string {
	for _, cand := range cands {
		if strings.TrimSpace(cand.val) == "" {
			continue
		}
		switch {
		case declared < cand.min:
			*warnings = append(*warnings, fmt.Sprintf(
				"%s requires config version %d: declared version %d, older updaters ignore this field",
				cand.path, cand.min, declared,
			))
		case cand.max != 0 && declared > cand.max:
			*warnings = append(*warnings, fmt.Sprintf(
				"%s is deprecated since config version %d: use %s instead",
				cand.path, cand.max+1, slot,
			))
		}
		return cand.val
	}
	return ""
}

// normalizeLog 按配置 version 把 runtime 下的日志配置归一化为统一的内部表示
// （Runtime.Log.File 与 Runtime.Log.Level.{Console,File}）。
//
// 日志字段形态随版本变化，故按"所声明 version 的原生形态优先、另一形态兜底"的次序
// 取值。三个版本的原生字段与取值次序如下（"←" 左侧优先）：
//
//	version 1   原生 runtime.logFile（级别字段此时尚不存在，属跨版本使用）
//	  file          ← runtime.logFile          ← runtime.log.file
//	  level.console ← runtime.log.consoleLevel ← runtime.log.level.console
//	  level.file    ← runtime.log.fileLevel    ← runtime.log.level.file
//	version 2   原生 runtime.logFile + 扁平 runtime.log.consoleLevel / fileLevel
//	  file          ← runtime.logFile          ← runtime.log.file
//	  level.console ← runtime.log.consoleLevel ← runtime.log.level.console
//	  level.file    ← runtime.log.fileLevel    ← runtime.log.level.file
//	version 3   原生 runtime.log.file + runtime.log.level.*
//	  file          ← runtime.log.file          ← runtime.logFile
//	  level.console ← runtime.log.level.console ← runtime.log.consoleLevel
//	  level.file    ← runtime.log.level.file    ← runtime.log.fileLevel
//
// 兜底让产家在过渡期"双写新旧两个键"时，新旧更新器都能取到值；被采用的字段若不是所声明
// version 的原生字段，记一条告警说明其归属版本（不阻断更新）。最后统一归一化级别名：
// 空值回退默认级别，非法名称记入 Warnings 后回退默认级别——日志配置瑕疵不应导致更新无法进行。
// 归一化完成后旧字段一律清空，使"写入哪个字段"不再有歧义。
func (c *Config) normalizeLog() {
	v := int(c.Version)
	log := &c.Runtime.Log

	fileCands := logFieldPair(v,
		logFieldCandidate{path: "runtime.logFile", val: c.Runtime.LogFile, min: 1, max: 2},
		logFieldCandidate{path: "runtime.log.file", val: log.File, min: 3},
	)
	consoleCands := logFieldPair(v,
		logFieldCandidate{path: "runtime.log.consoleLevel", val: log.ConsoleLevel, min: 2, max: 2},
		logFieldCandidate{path: "runtime.log.level.console", val: log.Level.Console, min: 3},
	)
	fileLevelCands := logFieldPair(v,
		logFieldCandidate{path: "runtime.log.fileLevel", val: log.FileLevel, min: 2, max: 2},
		logFieldCandidate{path: "runtime.log.level.file", val: log.Level.File, min: 3},
	)

	log.File = adoptLogField("runtime.log.file", v, fileCands, &c.Warnings)
	log.Level.Console = adoptLogField("runtime.log.level.console", v, consoleCands, &c.Warnings)
	log.Level.File = adoptLogField("runtime.log.level.file", v, fileLevelCands, &c.Warnings)

	c.Runtime.LogFile = ""
	log.ConsoleLevel = ""
	log.FileLevel = ""

	log.Level.Console = normalizeLevel("runtime.log.level.console", log.Level.Console, DefaultConsoleLevel, &c.Warnings)
	log.Level.File = normalizeLevel("runtime.log.level.file", log.Level.File, DefaultFileLevel, &c.Warnings)
}

// normalizeLevel 校验并归一化单个级别名，返回可被 logrus 直接解析的小写级别名。
func normalizeLevel(field, value, def string, warnings *[]string) string {
	v := strings.ToLower(strings.TrimSpace(value))
	if v == "" {
		return def
	}
	for _, name := range logLevelNames {
		if v == name {
			return v
		}
	}
	*warnings = append(*warnings, fmt.Sprintf("invalid %s=%q: falling back to %q", field, value, def))
	return def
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
	if c.Launch.Lifecycle.CaptureFormat == "" {
		c.Launch.Lifecycle.CaptureFormat = CaptureFormatLog
	}
	if c.Launch.Lifecycle.CaptureToFile == nil {
		c.Launch.Lifecycle.CaptureToFile = new(true)
	}
	if c.Rollback.MaxAttempts == nil {
		c.Rollback.MaxAttempts = new(1)
	}
	// 注意：runtime.log 的路径与级别**不在此处**填默认值。applyDefaults 先于
	// normalizeLog 执行，若这里就把 level.* 填成默认级别，归一化时便无法区分
	// "字段省略"与"显式给了默认值"，扁平旧字段（consoleLevel/fileLevel）会被
	// 遮蔽而取不到值。路径与级别的默认值统一由 normalizeLog 收口。
}

// Validate 校验版本号、必填字段、绝对路径、launch 枚举与 backup.location 位置。
func (c *Config) Validate() error {
	switch v := int(c.Version); {
	case v >= 1 && v <= 3:
		// 当前支持版本，三者均为独立的结构形态：
		//   1 = 旧产家：wait.pid + runtime.logFile
		//   2 = wait.pids + runtime.logFile + 扁平 runtime.log.consoleLevel / fileLevel
		//   3 = 推荐：wait.pids + runtime.log.file + runtime.log.level.*
		// 跨版本字段的取值次序与告警由 normalize / normalizeLog 负责。
	case v > 3:
		return fmt.Errorf("unsupported config version %d: please upgrade the updater tool", v)
	default:
		return fmt.Errorf("invalid config version %d: expected 1, 2 or 3", v)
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
			c.Warnings = append(c.Warnings, fmt.Sprintf(
				"update.backup.location %q is inside update.target: allowed because it is under both backup.exclude and update.preserve",
				loc,
			))
		}
	}
	if c.Rollback.FallbackExecutable != "" && !filepath.IsAbs(c.Rollback.FallbackExecutable) {
		return fmt.Errorf("rollback.fallbackExecutable must be an absolute path: %q", c.Rollback.FallbackExecutable)
	}
	// 日志配置已由 normalizeLog 按 version 归一化到 runtime.log.file（旧字段同时清空），
	// 此处只需要校验规范字段
	if c.Runtime.Log.File != "" && !filepath.IsAbs(c.Runtime.Log.File) {
		return fmt.Errorf("runtime.log.file must be an absolute path: %q", c.Runtime.Log.File)
	}
	// workspace 为空时由 launch 阶段填充默认值（path 的父目录）；非空则必须为绝对路径
	if c.Launch.Context.Workspace != "" && !filepath.IsAbs(c.Launch.Context.Workspace) {
		return fmt.Errorf("launch.context.workspace must be an absolute path: %q", c.Launch.Context.Workspace)
	}
	return nil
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
