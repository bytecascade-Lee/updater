package runner

import (
	"os"
	"path/filepath"
	"testing"

	"updater/internal/config"
	"updater/internal/ui"
)

// newBackupDir 造一个含子目录与文件的备份目录，返回其路径。
func newBackupDir(t *testing.T, parent string) string {
	t.Helper()
	dir := filepath.Join(parent, "app.bak-20260912123456")
	if err := os.MkdirAll(filepath.Join(dir, "nested"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "app.exe"), []byte("x"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "nested", "data.bin"), []byte("y"), 0o644); err != nil {
		t.Fatal(err)
	}
	return dir
}

// TestCleanupBackupRemovesTree 备份目录连内容一起删除。
func TestCleanupBackupRemovesTree(t *testing.T) {
	root := t.TempDir()
	target := filepath.Join(root, "app")
	if err := os.MkdirAll(target, 0o755); err != nil {
		t.Fatal(err)
	}
	backup := newBackupDir(t, root)

	CleanupBackup(&config.Update{Target: target}, backup, ui.NewProgress(false))

	if _, err := os.Stat(backup); !os.IsNotExist(err) {
		t.Fatalf("backup dir should be removed, stat err = %v", err)
	}
	if _, err := os.Stat(target); err != nil {
		t.Fatalf("target must not be touched: %v", err)
	}
}

// TestCleanupBackupEmptyLocation 未备份（location 为空）时不做任何事。
func TestCleanupBackupEmptyLocation(t *testing.T) {
	root := t.TempDir()
	CleanupBackup(&config.Update{Target: filepath.Join(root, "app")}, "", ui.NewProgress(false))
}

// TestCleanupBackupMissingLocation 备份目录已不存在时静默跳过。
func TestCleanupBackupMissingLocation(t *testing.T) {
	root := t.TempDir()
	CleanupBackup(&config.Update{Target: filepath.Join(root, "app")}, filepath.Join(root, "nope"), ui.NewProgress(false))
}

// TestCleanupBackupRefusesAncestorOfTarget 备份目录若是 target 的祖先（含自身），
// 删除等于连程序一起删 —— 必须拒绝。
func TestCleanupBackupRefusesAncestorOfTarget(t *testing.T) {
	root := t.TempDir()
	target := filepath.Join(root, "app")
	if err := os.MkdirAll(target, 0o755); err != nil {
		t.Fatal(err)
	}
	// location == target 的父目录：整棵 root 都在它的范围内
	CleanupBackup(&config.Update{Target: target}, root, ui.NewProgress(false))

	if _, err := os.Stat(target); err != nil {
		t.Fatalf("target must survive, stat err = %v", err)
	}
	// location == target 自身
	CleanupBackup(&config.Update{Target: target}, target, ui.NewProgress(false))
	if _, err := os.Stat(target); err != nil {
		t.Fatalf("target must survive, stat err = %v", err)
	}
}
