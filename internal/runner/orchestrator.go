// Package runner 编排更新流程：wait → update → launch →（可选 rollback）。
package runner

import (
	"updater/internal/config"
	"updater/internal/logger"
	"updater/internal/ui"
)

// Run 按序执行更新流程并返回进程退出码。
// 0=成功；2=wait 失败；3=update 失败；4=launch 失败（含回滚成功的情况）；5=rollback 失败。
//
// 备份清理（update.backup.cleanupOnSuccess）绑定在"launch 阶段成功返回"之后，而不是
// cmd.Start() 成功之时——备份存在 ⟺ 仍可能需要回滚：
//   - stayAlive = 0：launch 阶段在分离启动后立即成功返回，清理紧跟其后；
//   - stayAlive > 0：子进程成功退出，或守护超时后清理；守护窗口内子进程带错退出仍会回滚，
//     故这段时间备份必须留着；
//   - stayAlive < 0：launch 阶段要等子进程退出（即应用关闭）才算成功，**清理时机即应用
//     退出时**，备份会在整个应用会话期间保留；若更新器被强杀或断电则清理不会发生、备份残留。
//
// 清理失败只记警告，不影响成功结论（更新本身已完成）。
func Run(cfg *config.Config, prog *ui.Progress) int {
	// 进度条在流程结束时统一终止
	defer prog.Finish()

	// 1. wait
	if err := WaitForExit(cfg.Wait.PIDs, *cfg.Wait.Timeout, *cfg.Wait.Interval, cfg.Wait.ForceKill, prog); err != nil {
		logger.Errorf("wait stage failed: %v", err)
		return 2
	}

	// 2. update
	backupLocation, err := ExecuteUpdate(&cfg.Update, cfg.Runtime.Log.File, prog)
	if err != nil {
		logger.Errorf("update stage failed: %v", err)
		return 3
	}

	// 3. launch
	if err := ExecuteLaunch(&cfg.Launch, prog); err != nil {
		logger.Errorf("launch stage failed: %v", err)
		// 4. rollback（launch 失败，且启用了备份与回滚）
		if cfg.Rollback.Enabled && cfg.Update.Backup.Enabled {
			logger.Warn("launch failed; attempting rollback")
			if rbErr := ExecuteRollback(cfg, backupLocation, prog); rbErr != nil {
				logger.Errorf("rollback stage failed: %v", rbErr)
				return 5
			}
			logger.Warn("rollback completed; new process was not started")
			return 4
		}
		return 4
	}

	// 5. launch 成功 → 更新已确认完成，按需删除本次备份（best-effort）
	if cfg.Update.Backup.Enabled && cfg.Update.Backup.CleanupOnSuccess {
		CleanupBackup(&cfg.Update, backupLocation, prog)
	}

	logger.Infof("updater finished successfully")
	return 0
}
