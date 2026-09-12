package logger

import (
	"io"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// initToFile 把日志初始化为"仅文件"形态（headless=true，无控制台一路），返回文件路径与关闭函数。
// 关闭函数在读取文件内容之前调用，确保内容落盘。
func initToFile(t *testing.T, fileLevel string) (string, func()) {
	t.Helper()
	path := filepath.Join(t.TempDir(), "u.log")
	closer, err := Init(path, true, Levels{Console: "info", File: fileLevel}, nil)
	if err != nil {
		t.Fatalf("init logger: %v", err)
	}
	return path, func() {
		if closer != nil {
			if err := closer.Close(); err != nil {
				t.Fatalf("close log: %v", err)
			}
		}
	}
}

// readLog 读取日志文件内容。
func readLog(t *testing.T, path string) string {
	t.Helper()
	b, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("read log: %v", err)
	}
	return string(b)
}

// captureFlush 强制刷出捕获 writer 的残留缓冲。
func captureFlush(t *testing.T, w io.Writer) {
	t.Helper()
	f, ok := w.(Flusher)
	if !ok {
		t.Fatalf("capture writer should implement Flusher")
	}
	f.Flush()
}

// TestCaptureLogFormatIgnoresFileLevel 捕获内容在 log 形态 + 落盘开启时忽略文件级别阈值，
// 即便文件级别是 error，捕获到的 info 行也必须全部落盘。
func TestCaptureLogFormatIgnoresFileLevel(t *testing.T) {
	path, stop := initToFile(t, "error")

	w := CaptureWriter(CaptureOptions{LogFormat: true, ToFile: true})
	if _, err := w.Write([]byte("child-a\nchild-b")); err != nil {
		t.Fatalf("write: %v", err)
	}
	captureFlush(t, w) // 末尾无换行，需刷出
	stop()

	got := readLog(t, path)
	for _, want := range []string{"child-a", "child-b"} {
		if !strings.Contains(got, want) {
			t.Fatalf("log should contain %q (level threshold must be bypassed), got:\n%s", want, got)
		}
	}
	if !strings.Contains(got, "level=info") {
		t.Fatalf("captured line should keep the updater log shape, got:\n%s", got)
	}
}

// TestCaptureNotToFile 关闭落盘时，捕获内容不写入日志文件。
func TestCaptureNotToFile(t *testing.T) {
	path, stop := initToFile(t, "info")

	w := CaptureWriter(CaptureOptions{LogFormat: true, ToFile: false})
	if _, err := w.Write([]byte("should-not-be-in-file\n")); err != nil {
		t.Fatalf("write: %v", err)
	}
	stop()

	if got := readLog(t, path); strings.Contains(got, "should-not-be-in-file") {
		t.Fatalf("captured output must not reach the log file, got:\n%s", got)
	}
}

// TestCaptureRaw 原样透传：文件里就是子进程的原始字节，不嵌套任何日志信息。
func TestCaptureRaw(t *testing.T) {
	path, stop := initToFile(t, "error")

	w := CaptureWriter(CaptureOptions{LogFormat: false, ToFile: true})
	if _, err := w.Write([]byte("raw-1\nraw-2")); err != nil {
		t.Fatalf("write: %v", err)
	}
	stop()

	got := readLog(t, path)
	if got != "raw-1\nraw-2" {
		t.Fatalf("raw capture should be written byte-for-byte, got %q", got)
	}
	if strings.Contains(got, "level=") || strings.Contains(got, "msg=") {
		t.Fatalf("raw capture must not carry logrus fields, got %q", got)
	}
}

// TestCaptureFlushTrailingPartialLine 末尾没有换行符的残留内容，在 Flush 之前不落盘，
// Flush 之后作为一行投出。
func TestCaptureFlushTrailingPartialLine(t *testing.T) {
	path, stop := initToFile(t, "info")

	w := CaptureWriter(CaptureOptions{LogFormat: true, ToFile: true})
	if _, err := w.Write([]byte("partial")); err != nil {
		t.Fatalf("write: %v", err)
	}
	if got := readLog(t, path); strings.Contains(got, "partial") {
		t.Fatalf("unterminated line should stay buffered before Flush, got:\n%s", got)
	}
	captureFlush(t, w)
	stop()

	if got := readLog(t, path); !strings.Contains(got, "partial") {
		t.Fatalf("Flush should emit the trailing partial line, got:\n%s", got)
	}
}

// TestEmitRespectsFileLevel 常规日志（非捕获）仍按文件级别过滤。
func TestEmitRespectsFileLevel(t *testing.T) {
	path, stop := initToFile(t, "warn")

	Info("info-should-be-filtered")
	Warn("warn-should-pass")
	stop()

	got := readLog(t, path)
	if strings.Contains(got, "info-should-be-filtered") {
		t.Fatalf("info line should be filtered at file level warn, got:\n%s", got)
	}
	if !strings.Contains(got, "warn-should-pass") {
		t.Fatalf("warn line should be written, got:\n%s", got)
	}
}

// TestNoopBeforeInit 未初始化（两路都未启用）时所有日志函数都是安全的空操作。
func TestNoopBeforeInit(t *testing.T) {
	consoleLog, consoleOut, fileLog, fileOut = nil, nil, nil, nil

	Info("a")
	Infof("b %d", 1)
	Warn("c")
	Warnf("d %d", 1)
	Error("e")
	Errorf("f %d", 1)
}
