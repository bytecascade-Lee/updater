package runner

import (
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"syscall"
	"time"

	"updater/internal/config"
	"updater/internal/logger"
	"updater/internal/ui"
	"updater/pkg/winutil"
)

// ExecuteUpdate 执行 update 阶段：自检警报 → 备份 → 清理 → 拷贝（顺序不可颠倒）。
// 返回实际使用的备份目录（备份未启用时为空字符串）。
// logFile 为更新器自身的日志文件路径（可为空）；当它位于 target 内时，会与
// updater 自身一样被隐式跳过（备份/清理/写入），避免运行中的文件句柄影响替换。
func ExecuteUpdate(upd *config.Update, logFile string, prog *ui.Progress) (string, error) {
	logger.Infof("update stage started: source=%s target=%s cleanBeforeCopy=%v backupEnabled=%v", upd.Source, upd.Target, *upd.CleanBeforeCopy, upd.Backup.Enabled)
	self, _ := os.Executable()

	// 1. 自检：updater 自身/日志文件位于 target 内时仅记录警告，不阻塞流程
	if winutil.IsPathInside(self, upd.Target) {
		logger.Warnf("updater executable %q is inside target %q; it will be skipped in backup and clean", self, upd.Target)
	}
	if logFile != "" && winutil.IsPathInside(logFile, upd.Target) {
		logger.Warnf("updater log file %q is inside target %q; it will be skipped in backup and clean", logFile, upd.Target)
	}

	// 2. 备份
	backupLocation := ""
	if upd.Backup.Enabled {
		backupLocation = upd.Backup.Location
		if backupLocation == "" {
			backupLocation = filepath.Join(filepath.Dir(upd.Target), filepath.Base(upd.Target)+".bak-"+time.Now().Format("20060102150405"))
			logger.Infof("backup location not set, using %q", backupLocation)
		}
		prog.Update("[update] backing up %s -> %s", upd.Target, backupLocation)
		if err := copyDir(upd.Target, backupLocation, buildExcludeSet(upd.Backup.Exclude, self, logFile)); err != nil {
			return "", fmt.Errorf("backup %s -> %s: %w", upd.Target, backupLocation, err)
		}
		logger.Infof("backup completed: %s -> %s", upd.Target, backupLocation)
		prog.Update("[update] backup done: %s", filepath.Base(backupLocation))
	}

	// 3. 清理
	if upd.CleanBeforeCopy == nil || *upd.CleanBeforeCopy {
		prog.Update("[update] cleaning %s (preserving %d entries)", upd.Target, len(upd.Preserve))
		if err := cleanTarget(upd.Target, upd.Preserve, self, logFile); err != nil {
			return backupLocation, fmt.Errorf("clean %s: %w", upd.Target, err)
		}
		logger.Infof("clean completed: %s", upd.Target)
	}

	// 4. 拷贝
	prog.Update("[update] copying %s -> %s", upd.Source, upd.Target)
	if err := syncSourceToTarget(upd.Source, upd.Target, upd.Preserve, logFile); err != nil {
		return backupLocation, fmt.Errorf("copy %s -> %s: %w", upd.Source, upd.Target, err)
	}
	logger.Infof("copy completed: %s -> %s", upd.Source, upd.Target)
	return backupLocation, nil
}

// CleanupBackup 删除本次备份目录（best-effort）。
//
// 调用时机：**仅在 launch 阶段成功返回之后**（见 orchestrator.Run）。此刻更新已确认完成、
// 回滚不再可能，备份不再有用途；反过来，只要 launch 仍有失败可能就必须留着备份。
//
// 失败只记警告、不影响流程（更新本身已成功）：Windows 下备份内若仍有被占用的文件，
// 删除会失败，此时保留备份目录（日志给出路径，待人工清理）。
func CleanupBackup(upd *config.Update, backupLocation string, prog *ui.Progress) {
	if backupLocation == "" {
		return
	}
	// 防呆 1：盘根等"自身即父目录"的路径拒绝删除（location 由配置给定，可能被写错）
	if parent := filepath.Dir(backupLocation); parent == backupLocation {
		logger.Warnf("skip backup cleanup: %q looks like a volume root", backupLocation)
		return
	}
	// 防呆 2：备份目录若是 target 自身或其祖先，删掉等于连程序一起删
	if winutil.IsPathInside(upd.Target, backupLocation) {
		logger.Warnf("skip backup cleanup: %q contains update.target %q", backupLocation, upd.Target)
		return
	}
	if _, err := os.Stat(backupLocation); err != nil {
		logger.Infof("backup cleanup skipped: %q is not accessible (%v)", backupLocation, err)
		return
	}
	prog.Update("[cleanup] removing backup %s", backupLocation)
	if err := os.RemoveAll(backupLocation); err != nil {
		logger.Warnf("backup cleanup failed for %q: %v", backupLocation, err)
		prog.Update("[cleanup] backup removal failed: %s", backupLocation)
		return
	}
	logger.Infof("backup cleanup completed: %s removed", backupLocation)
	prog.Update("[cleanup] backup removed: %s", filepath.Base(backupLocation))
}

// buildExcludeSet 构建备份排除集合：用户 exclude 列表 + updater 自身与
// 更新器日志文件（隐式注入，均为可空项）。
func buildExcludeSet(exclude []string, implicit ...string) map[string]struct{} {
	set := make(map[string]struct{}, len(exclude)+len(implicit))
	for _, e := range exclude {
		set[winutil.NormPath(e)] = struct{}{}
	}
	for _, s := range implicit {
		if s != "" {
			set[winutil.NormPath(s)] = struct{}{}
		}
	}
	return set
}

// copyDir 递归复制 src 到 dst；命中 excludeSet 的路径被跳过（目录整树跳过）。
func copyDir(src, dst string, excludeSet map[string]struct{}) error {
	return filepath.WalkDir(src, func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if winutil.PathInSet(path, excludeSet) {
			if d.IsDir() {
				return filepath.SkipDir
			}
			return nil
		}
		rel, err := filepath.Rel(src, path)
		if err != nil {
			return err
		}
		target := filepath.Join(dst, rel)
		if d.IsDir() {
			return os.MkdirAll(target, 0755)
		}
		return copyFile(path, target)
	})
}

// copyFile 复制单个文件。
func copyFile(src, dst string) error {
	in, err := os.Open(src)
	if err != nil {
		return err
	}
	defer in.Close()
	out, err := os.Create(dst)
	if err != nil {
		return err
	}
	defer out.Close()
	_, err = io.Copy(out, in)
	return err
}

// cleanTarget 删除 target 下的全部内容，保留命中 preserve 的路径、updater 自身与日志文件。
func cleanTarget(target string, preserve []string, self, logFile string) error {
	preserveSet := make(map[string]struct{}, len(preserve))
	for _, p := range preserve {
		preserveSet[winutil.NormPath(p)] = struct{}{}
	}
	return removeTree(target, preserveSet, self, logFile)
}

// removeTree 递归删除 dir 下的内容；命中保留集合、updater 自身或日志文件的路径不删除
// （目录保留整树）。dir 自身不删除；仅当其被清空后由父级删除。
func removeTree(dir string, preserveSet map[string]struct{}, self, logFile string) error {
	entries, err := os.ReadDir(dir)
	if err != nil {
		if os.IsNotExist(err) {
			return nil
		}
		return err
	}
	for _, e := range entries {
		p := filepath.Join(dir, e.Name())
		if winutil.NormPath(p) == self || winutil.PathInSet(p, preserveSet) {
			continue
		}
		if logFile != "" && winutil.NormPath(p) == winutil.NormPath(logFile) {
			continue
		}
		if e.IsDir() {
			if err := removeTree(p, preserveSet, self, logFile); err != nil {
				return err
			}
			// 递归后目录为空则删除；非空（含保留子项）则保留
			if err := os.Remove(p); err != nil && !errors.Is(err, syscall.ERROR_DIR_NOT_EMPTY) {
				return err
			}
		} else {
			if err := os.Remove(p); err != nil {
				return err
			}
		}
	}
	return nil
}

// syncSourceToTarget 将 source 同步到 target；目标路径命中 preserve 且已存在时跳过写入，
// 命中 updater 日志文件的路径不写入（该文件由运行中的更新器持有）。
func syncSourceToTarget(source, target string, preserve []string, logFile string) error {
	preserveSet := make(map[string]struct{}, len(preserve))
	for _, p := range preserve {
		preserveSet[winutil.NormPath(p)] = struct{}{}
	}
	logNorm := ""
	if logFile != "" {
		logNorm = winutil.NormPath(logFile)
	}
	return filepath.WalkDir(source, func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		rel, err := filepath.Rel(source, path)
		if err != nil {
			return err
		}
		dst := filepath.Join(target, rel)
		if d.IsDir() {
			return os.MkdirAll(dst, 0755)
		}
		if logNorm != "" && winutil.NormPath(dst) == logNorm {
			logger.Warnf("skip writing %s: it is the updater log file", dst)
			return nil
		}
		if winutil.PathInSet(dst, preserveSet) {
			if _, err := os.Stat(dst); err == nil {
				logger.Warnf("skip writing %s: preserved and already exists", dst)
				return nil
			}
		}
		return copyFile(path, dst)
	})
}
