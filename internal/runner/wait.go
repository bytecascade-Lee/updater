package runner

import (
	"fmt"
	"time"

	"updater/internal/logger"
	"updater/internal/ui"
	"updater/pkg/winutil"
)

// WaitForExit 轮询一组进程直到全部退出；超时后按 forceKill 决定强制终止或失败。
// pids 为空（或没有存活进程）时直接返回 nil（跳过等待阶段）。
func WaitForExit(pids []int, timeoutMs, intervalMs int, forceKill bool, prog *ui.Progress) error {
	alive := alivePIDs(pids)
	if len(alive) == 0 {
		logger.Infof("wait stage skipped: no live process to wait (pids=%v)", pids)
		return nil
	}
	if timeoutMs < 0 {
		timeoutMs = 0
	}
	if intervalMs <= 0 {
		intervalMs = 250
	}
	logger.Infof("waiting for %d process(es) to exit: %v (timeout=%dms, interval=%dms, forceKill=%v)", len(alive), alive, timeoutMs, intervalMs, forceKill)

	deadline := time.Now().Add(time.Duration(timeoutMs) * time.Millisecond)
	for len(alive) > 0 {
		if time.Now().After(deadline) {
			logger.Warnf("wait timeout after %dms: process(es) %v still alive", timeoutMs, alive)
			if !forceKill {
				return fmt.Errorf("wait timeout: process(es) %v still alive after %dms", alive, timeoutMs)
			}
			logger.Infof("force killing process(es): %v", alive)
			prog.Update("[wait] force killing %d process(es)", len(alive))
			for _, p := range alive {
				if err := winutil.KillProcess(p); err != nil {
					return fmt.Errorf("wait timeout and force kill failed: %w", err)
				}
			}
			logger.Infof("kill signal sent, waiting for all target process(es) to fully exit")
			prog.Update("[wait] kill signal sent, waiting to fully exit")
			// 等待所有进程彻底退出，确保文件锁释放
			killDeadline := time.Now().Add(5 * time.Second)
			for still := alivePIDs(pids); len(still) > 0; still = alivePIDs(pids) {
				prog.Update("[wait] %d process(es) still reported alive after kill (%dms remaining)", len(still), time.Until(killDeadline).Milliseconds())
				if time.Now().After(killDeadline) {
					return fmt.Errorf("process(es) %v terminated but still reported alive", still)
				}
				time.Sleep(100 * time.Millisecond)
			}
			logger.Infof("all target process(es) fully exited")
			prog.Update("[wait] all target processes fully exited")
			return nil
		}
		remaining := time.Until(deadline).Milliseconds()
		prog.Update("[wait] %d process(es) still alive (%v), %dms remaining", len(alive), alive, remaining)
		logger.Infof("process(es) %v still alive, keep waiting (remaining %dms)", alive, remaining)
		time.Sleep(time.Duration(intervalMs) * time.Millisecond)
		alive = alivePIDs(pids)
	}
	logger.Infof("all target process(es) already exited, wait stage done")
	prog.Update("[wait] all target processes exited")
	return nil
}

// alivePIDs 返回 pids 中当前仍然存活的进程列表，跳过非正数与重复项，保持输入顺序。
func alivePIDs(pids []int) []int {
	seen := make(map[int]bool, len(pids))
	alive := make([]int, 0, len(pids))
	for _, p := range pids {
		if p <= 0 || seen[p] {
			continue
		}
		seen[p] = true
		if winutil.ProcessExists(p) {
			alive = append(alive, p)
		}
	}
	return alive
}
