// Package logger 封装 logrus：控制台与日志文件各自独立的输出与级别。
//
// 两路输出由同一组日志函数驱动（Info / Infof / Warn / Warnf / Error / Errorf），
// 每路按自己的级别过滤；某一路未启用时（headless 无控制台 / logFile 为空）该路静默。
// 此外提供 CaptureWriter 接管子进程 stdout/stderr，见其文档。
package logger

import (
	"bytes"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/sirupsen/logrus"
)

// Levels 控制台与日志文件各自的最低级别名
// （panic / fatal / error / warn / warning / info / debug / trace）。
//
// 正常路径由 config 的归一化保证名称合法；此处对空值与无法识别的名称做
// 防御性回退（info），使日志初始化永不因配置瑕疵而失败。
type Levels struct {
	Console string
	File    string
}

// CaptureOptions 描述捕获子进程输出时的投递方式（对应 launch.lifecycle 的两个字段）。
type CaptureOptions struct {
	// LogFormat=true：经 logrus 格式化，带时间戳与级别，与更新器自身日志同形；
	// false：原样透传子进程字节，不附加任何日志信息。
	LogFormat bool
	// ToFile=true：捕获内容写入日志文件。LogFormat=true 时忽略文件级别阈值，
	// 保证捕获内容全部落盘；LogFormat=false 时字节原样写入，与级别无关。
	// ToFile=false：捕获内容只上控制台。
	ToFile bool
}

// Flusher 由 CaptureWriter 返回的 writer 实现：
// 把尚未成行的残留字节刷出（子进程退出或守护超时后调用）。
type Flusher interface{ Flush() }

var (
	consoleLog *logrus.Logger // 控制台一路；headless 时为 nil
	consoleOut *lockedWriter  // 控制台写入串行化器，同时作为 consoleLog 的输出
	fileLog    *logrus.Logger // 文件一路；logFile 为空时为 nil
	fileOut    *lockedWriter  // 文件写入串行化器，同时作为 fileLog 的输出
)

// lockedWriter 串行化对同一底层 writer 的写入。
//
// logrus 只保证自身写入之间互斥；而捕获输出（子进程 stdout/stderr 由两个协程并发写入）
// 与"忽略级别强制落盘"的直接写入都必须与 logrus 的写入互斥，否则同一行内容会被撕裂。
// 锁序恒为 logrus 内部锁 → 本锁（直写路径只取本锁），不存在反向获取。
type lockedWriter struct {
	mu sync.Mutex
	w  io.Writer
}

// Write 加锁写入底层 writer。
func (l *lockedWriter) Write(p []byte) (int, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.w.Write(p)
}

// Init 初始化日志输出并重置全局状态。
//
//   - logFile 非空才创建文件一路；headless=false 才创建控制台一路；
//     两者都不成立时全部日志函数静默（空操作，且对未 Init 的调用同样安全）。
//   - levels 为两路各自的最低级别名，空值/非法值回退 info。
//   - clearLine 非空时挂在控制台一路：每条日志写出前清除进度条所在行
//     （文件一路不挂——文件里没有进度条）。
//
// 返回日志文件（调用方负责关闭），未打开文件时返回 nil。
func Init(logFile string, headless bool, levels Levels, clearLine func()) (io.Closer, error) {
	consoleLog, consoleOut, fileLog, fileOut = nil, nil, nil, nil

	var closer io.Closer
	if logFile != "" {
		// 确保日志文件所在的目录存在
		dir := filepath.Dir(logFile)
		if dir != "" && dir != "." {
			if err := os.MkdirAll(dir, 0755); err != nil {
				return nil, fmt.Errorf("create log directory %q: %w", dir, err)
			}
		}

		f, err := os.OpenFile(logFile, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0644)
		if err != nil {
			return nil, fmt.Errorf("open log file %q: %w", logFile, err)
		}
		closer = f
		fileOut = &lockedWriter{w: f}
		fileLog = newLogger(fileOut, parseLevel(levels.File), nil)
	}
	if !headless {
		consoleOut = &lockedWriter{w: os.Stdout}
		consoleLog = newLogger(consoleOut, parseLevel(levels.Console), clearLine)
	}
	return closer, nil
}

// newLogger 构建与更新器风格一致的 logrus 实例（文本格式、带完整时间戳、无色）。
func newLogger(out io.Writer, level logrus.Level, clearLine func()) *logrus.Logger {
	l := logrus.New()
	l.SetFormatter(&logrus.TextFormatter{
		FullTimestamp: true,
		DisableColors: true,
	})
	l.SetOutput(out)
	l.SetLevel(level)
	if clearLine != nil {
		l.AddHook(&lineHook{clear: clearLine})
	}
	return l
}

// parseLevel 解析级别名；空值或无法识别的名称回退 info。
func parseLevel(name string) logrus.Level {
	lvl, err := logrus.ParseLevel(strings.TrimSpace(name))
	if err != nil {
		return logrus.InfoLevel
	}
	return lvl
}

// CaptureWriter 返回接管子进程 stdout/stderr 的 writer，按 opt 投递到控制台与/或日志文件。
//
// 投递规则：
//   - 控制台一路按控制台级别过滤（LogFormat=true 时；raw 原样写出，不受级别约束）；
//   - 日志文件一路仅在 opt.ToFile 为 true 时写入，且 LogFormat=true 时**忽略文件级别阈值**，
//     保证捕获内容全部落盘（opt.ToFile=false 且无控制台时，捕获内容无处可去、直接丢弃）。
//
// 调用方在子进程退出或守护超时后应调用其 Flush（LogFormat 下最后一行可能没有换行符）。
func CaptureWriter(opt CaptureOptions) io.Writer {
	return &captureWriter{opt: opt}
}

// captureWriter 实现 io.Writer，把子进程输出投递到控制台/日志文件。
type captureWriter struct {
	opt CaptureOptions
	mu  sync.Mutex
	buf []byte // LogFormat 下的行缓冲：子进程的写入会被任意分片
}

// Write 接收子进程输出片段。
// raw：原样写出，不附加任何日志信息；LogFormat：按行切分，逐行投递。
func (c *captureWriter) Write(p []byte) (int, error) {
	if len(p) == 0 {
		return 0, nil
	}
	c.mu.Lock()
	defer c.mu.Unlock()

	if !c.opt.LogFormat {
		if consoleOut != nil {
			consoleOut.Write(p)
		}
		if c.opt.ToFile && fileOut != nil {
			fileOut.Write(p)
		}
		return len(p), nil
	}

	c.buf = append(c.buf, p...)
	for {
		i := bytes.IndexByte(c.buf, '\n')
		if i < 0 {
			break
		}
		line := strings.TrimRight(string(c.buf[:i]), "\r")
		c.buf = c.buf[i+1:]
		c.emitLine(line)
	}
	return len(p), nil
}

// Flush 把 LogFormat 下尚未成行的残留字节作为一行投出（raw 模式无缓冲，空操作）。
func (c *captureWriter) Flush() {
	if !c.opt.LogFormat {
		return
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if len(c.buf) == 0 {
		return
	}
	line := strings.TrimRight(string(c.buf), "\r\n")
	c.buf = nil
	c.emitLine(line)
}

// emitLine 投递单行捕获内容：控制台按级别过滤（与普通日志一致），
// 文件一路忽略级别阈值强制落盘（ToFile=true 时）。
// 空行与 logrus 自身的 Writer 行为一致，照常投递。
func (c *captureWriter) emitLine(line string) {
	if consoleLog != nil {
		consoleLog.Log(logrus.InfoLevel, line)
	}
	if c.opt.ToFile {
		writeForced(fileLog, logrus.InfoLevel, line)
	}
}

// writeForced 以指定级别写入文件日志，**绕过级别阈值**。
//
// logrus 的 Hook 只在级别通过后触发，无法用来"忽略级别"；这里用其 Formatter 现场格式化
// 一条 Entry 后直接写 Out（经 lockedWriter 与 logrus 自身写入互斥），形态与普通日志行一致。
// 只写文件一路，不重复写控制台（控制台由 emitLine 单独按控制台级别投递）。
func writeForced(l *logrus.Logger, level logrus.Level, msg string) {
	if l == nil || fileOut == nil {
		return
	}
	entry := &logrus.Entry{
		Logger:  l,
		Time:    time.Now(),
		Level:   level,
		Message: msg,
	}
	serialized, err := l.Formatter.Format(entry)
	if err != nil {
		return
	}
	fileOut.Write(serialized)
}

// Info 记录 Info 级别日志。
func Info(args ...interface{}) { emit(logrus.InfoLevel, args...) }

// Infof 记录 Info 级别日志（格式化）。
func Infof(format string, args ...interface{}) { emitf(logrus.InfoLevel, format, args...) }

// Warn 记录 Warn 级别日志。
func Warn(args ...interface{}) { emit(logrus.WarnLevel, args...) }

// Warnf 记录 Warn 级别日志（格式化）。
func Warnf(format string, args ...interface{}) { emitf(logrus.WarnLevel, format, args...) }

// Error 记录 Error 级别日志。
func Error(args ...interface{}) { emit(logrus.ErrorLevel, args...) }

// Errorf 记录 Error 级别日志（格式化）。
func Errorf(format string, args ...interface{}) { emitf(logrus.ErrorLevel, format, args...) }

// emit 把一条日志投递给已启用的每一路（各路自行过滤级别）。
func emit(level logrus.Level, args ...interface{}) {
	if consoleLog != nil {
		consoleLog.Log(level, args...)
	}
	if fileLog != nil {
		fileLog.Log(level, args...)
	}
}

// emitf 把一条格式化日志投递给已启用的每一路（各路自行过滤级别）。
func emitf(level logrus.Level, format string, args ...interface{}) {
	if consoleLog != nil {
		consoleLog.Logf(level, format, args...)
	}
	if fileLog != nil {
		fileLog.Logf(level, format, args...)
	}
}

// lineHook 在每条日志输出前调用清行回调，使进度条与日志不交错。
type lineHook struct {
	clear func()
}

// Levels 返回所有日志级别。
func (h *lineHook) Levels() []logrus.Level { return logrus.AllLevels }

// Fire 在日志写出前清除进度条所在行。
func (h *lineHook) Fire(*logrus.Entry) error {
	if h.clear != nil {
		h.clear()
	}
	return nil
}
