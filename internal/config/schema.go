// Package config 定义更新器 JSON 配置的结构与校验。
package config

// SupportedConfigVersion 是更新器唯一接受的配置结构版本。
//
// 它与其 minor 强绑定（0.3.x ↔ version 3）：配置结构不变就不发新的 minor，因此
// 更新器只需认识这一版，不再为历史版本保留解析分支或兜底字段。读到别的版本号一律
// 报错并区分方向——过新说明更新器自己落后，过旧说明写配置的一方落后，两者的处置
// 动作完全相反。
const SupportedConfigVersion = 3

// Config 顶层配置结构。
type Config struct {
	Version  int      `json:"version"`
	Runtime  Runtime  `json:"runtime"`
	Wait     Wait     `json:"wait"`
	Update   Update   `json:"update"`
	Launch   Launch   `json:"launch"`
	Rollback Rollback `json:"rollback"`
}

// Runtime 更新器进程自身的 UI 与日志行为。
type Runtime struct {
	Headless bool `json:"headless"`
	Log      Log  `json:"log"`
}

// Log 日志的落盘与分级控制。
type Log struct {
	// File 日志文件路径；空串（或省略）表示不写日志文件，非空必须是 Windows 绝对路径。
	File string `json:"file"`
	// Level 两路输出各自的最低级别。
	Level LogLevel `json:"level"`
}

// LogLevel 控制台与日志文件各自的最低级别。
//
// 级别名取 logrus 的级别名（panic / fatal / error / warn / warning / info / debug / trace）。
// 省略或空串在解析期填为默认级别；无法识别的名称在 Validate 中直接报错——级别写成
// 什么样是产家的确定意图，静默回退只会把笔误藏起来。
type LogLevel struct {
	Console string `json:"console"` // 控制台最低级别；省略 → DefaultConsoleLevel
	File    string `json:"file"`    // 日志文件最低级别；省略 → DefaultFileLevel
}

// Wait 等待旧进程退出的策略。
type Wait struct {
	// PIDs 等待退出的旧进程 PID 列表：等其中所有进程都退出后才继续；
	// 省略或空数组表示跳过等待阶段。元素必须为正整数，否则直接报错——
	// 容忍非法 PID 只会让等待阶段被静默跳过，从而在文件仍被占用时开始替换。
	PIDs      []int `json:"pids"`
	Timeout   *int  `json:"timeout"`   // 默认 5000 ms
	ForceKill bool  `json:"forceKill"` // 超时后是否强制终止
	Interval  *int  `json:"interval"`  // 默认 250 ms
}

// Update 文件替换核心操作。
type Update struct {
	Source          string   `json:"source"`
	Target          string   `json:"target"`
	Preserve        []string `json:"preserve"`
	CleanBeforeCopy *bool    `json:"cleanBeforeCopy"` // 默认 true
	Backup          Backup   `json:"backup"`
}

// Backup 备份配置。
type Backup struct {
	Enabled  bool     `json:"enabled"`
	Location string   `json:"location"` // 为空时自动生成
	Exclude  []string `json:"exclude"`
	// CleanupOnSuccess：launch 阶段成功结束后删除本次备份目录（best-effort，失败仅告警）。
	//
	// 备份存在 ⟺ 仍可能需要回滚，故清理时机绑定"launch 阶段成功返回"而非 cmd.Start() 成功：
	// stayAlive != 0 时 launch 阶段要等子进程成功退出（stayAlive < 0 即应用关闭时）或守护超时
	// 才算成功，期间子进程带错退出仍会触发回滚。详见 runner.Run 的说明。
	CleanupOnSuccess bool `json:"cleanupOnSuccess"`
}

// Launch 新进程启动配置。
type Launch struct {
	Execution Execution `json:"execution"`
	Context   Context   `json:"context"`
	Lifecycle Lifecycle `json:"lifecycle"`
}

// Execution 执行机制。
type Execution struct {
	Mode        string   `json:"mode"` // "direct" | "interpreted"，默认 direct
	Path        string   `json:"path"`
	Interpreter []string `json:"interpreter"`
}

// Context 运行时环境。
type Context struct {
	Workspace string            `json:"workspace"`
	Args      []string          `json:"args"`
	Env       map[string]string `json:"env"`
}

// 捕获输出（Lifecycle.CaptureOutput）的落地形态。
const (
	// CaptureFormatLog 经 logrus 格式化：带时间戳与级别，与更新器自身日志同形（默认）。
	CaptureFormatLog = "log"
	// CaptureFormatRaw 原样透传子进程字节，不附加任何日志信息。
	CaptureFormatRaw = "raw"
)

// Lifecycle 更新器驻留行为。
type Lifecycle struct {
	StayAlive     int  `json:"stayAlive"`     // 0 分离退出；-1 无限等待；>0 守护毫秒数
	CaptureOutput bool `json:"captureOutput"` // 仅 stayAlive != 0 时有效
	// CaptureFormat 捕获输出的形态：[`CaptureFormatLog`]（默认）或 [`CaptureFormatRaw`]。
	// 仅 CaptureOutput 为 true 时生效。
	CaptureFormat string `json:"captureFormat"`
	// CaptureToFile 捕获输出是否写入日志文件：false = 只上控制台；true（省略时的默认值）=
	// 也写入日志文件，且 CaptureFormat 为 log 时忽略文件级别阈值，保证捕获内容全部落盘。
	// 用指针区分"省略"（默认 true）与显式 false。
	CaptureToFile *bool `json:"captureToFile"`
}

// CaptureFormatOrDefault 返回有效的捕获形态，空值视为 [`CaptureFormatLog`]。
func (l Lifecycle) CaptureFormatOrDefault() string {
	if l.CaptureFormat == "" {
		return CaptureFormatLog
	}
	return l.CaptureFormat
}

// CaptureToFileEnabled 报告捕获输出是否写入日志文件，省略（nil）时默认 true。
func (l Lifecycle) CaptureToFileEnabled() bool {
	if l.CaptureToFile == nil {
		return true
	}
	return *l.CaptureToFile
}

// Rollback 失败恢复策略。
type Rollback struct {
	Enabled            bool   `json:"enabled"`
	FallbackExecutable string `json:"fallbackExecutable"`
	MaxAttempts        *int   `json:"maxAttempts"` // 默认 1
}
