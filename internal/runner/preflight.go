package runner

import (
	"fmt"
	"os"
	"path/filepath"

	"updater/internal/config"
	"updater/pkg/winutil"
)

// PreflightResult 汇总 --check 静态环境预检的结论。
// Errors 表示真实运行几乎必然失败的项；Warnings 为运行可继续但应知情的提示。
type PreflightResult struct {
	Errors   []string
	Warnings []string
}

// Preflight 只读环境预检（--check 用）：在 config.Load 已完成结构校验的基础上，
// 检查真实运行会触碰的关键路径是否存在、类型是否正确，以及会在运行时被隐式
// 跳过的路径（updater 自身 / 日志文件位于 target 内）。本函数不修改文件系统。
func Preflight(cfg *config.Config) PreflightResult {
	var res PreflightResult

	// source 与 target 都必须是已存在的目录：
	// source 缺失会在真实流程“clean 已删除 target 之后”的拷贝阶段才报错，
	// 因此存在性是 --check 最有价值的检查项。
	requireDir(&res, "update.source", cfg.Update.Source)
	requireDir(&res, "update.target", cfg.Update.Target)

	if _, err := os.Stat(cfg.Launch.Execution.Path); err != nil {
		res.Errors = append(res.Errors, fmt.Sprintf("launch.execution.path %q: %v", cfg.Launch.Execution.Path, err))
	}

	// runtime.log.file 非空时其父目录若已存在则必须是目录（logger 会自行 MkdirAll，这里只做可静态判断的部分）
	if lf := cfg.Runtime.Log.File; lf != "" {
		if info, err := os.Stat(filepath.Dir(lf)); err == nil && !info.IsDir() {
			res.Errors = append(res.Errors, fmt.Sprintf("runtime.log.file parent %q: not a directory", filepath.Dir(lf)))
		}
		if winutil.IsPathInside(lf, cfg.Update.Target) {
			res.Warnings = append(res.Warnings, fmt.Sprintf("runtime.log.file %q is inside target %q: it will be skipped during update", lf, cfg.Update.Target))
		}
	}

	if self, err := os.Executable(); err == nil && winutil.IsPathInside(self, cfg.Update.Target) {
		res.Warnings = append(res.Warnings, fmt.Sprintf("updater executable %q is inside target %q: it will be skipped during update", self, cfg.Update.Target))
	}

	// backup.location 位于 target 内部：config 层已要求它同时落在某个 backup.exclude 与
	// update.preserve 条目之下才放行，此处只提示该放行结论，便于排查备份/清理行为。
	if loc := cfg.Update.Backup.Location; loc != "" && winutil.IsPathInside(loc, cfg.Update.Target) {
		res.Warnings = append(res.Warnings, fmt.Sprintf(
			"update.backup.location %q is inside update.target %q: allowed because it is under both update.backup.exclude and update.preserve",
			loc, cfg.Update.Target,
		))
	}

	return res
}

// requireDir 校验路径存在且为目录，失败记入 Errors。
func requireDir(res *PreflightResult, field, path string) {
	info, err := os.Stat(path)
	switch {
	case err != nil:
		res.Errors = append(res.Errors, fmt.Sprintf("%s %q: %v", field, path, err))
	case !info.IsDir():
		res.Errors = append(res.Errors, fmt.Sprintf("%s %q: not a directory", field, path))
	}
}
