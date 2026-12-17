//! update 阶段：自检警报 → 备份 → 清理 → 拷贝（顺序不可颠倒）

use crate::config::{Backup, Update, UpdateMode};
use crate::progress::Progress;
use crate::util::path::{is_inside, normalize, path_in_set};
use anyhow::{Context, Result, bail};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// update 阶段失败：若备份已完成，携带备份目录供恢复使用
#[derive(Debug)]
pub(crate) struct UpdateFailure {
    pub error: anyhow::Error,
    pub backup: Option<PathBuf>,
}

impl std::fmt::Display for UpdateFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#}", self.error)
    }
}

/// 执行更新阶段，返回实际使用的备份目录（备份未启用时 `None`）
pub(crate) fn execute(
    update: &Update,
    backup: &Backup,
    log_file: Option<&Path>,
    progress: &Progress,
) -> Result<Option<PathBuf>, UpdateFailure> {
    tracing::info!(
        "update stage started: source={} target={} mode={:?} backup_enabled={}",
        update.source.display(),
        update.target.display(),
        update.mode,
        backup.enabled
    );
    let self_path = std::env::current_exe().ok();
    let preserve = update.preserve_paths();

    // 0. 预检：source 必须存在且为目录，避免清理 target 后才发现无文件可复制
    let source_metadata = fs::metadata(&update.source)
        .with_context(|| format!("读取 {}", update.source.display()))
        .map_err(|error| UpdateFailure { error, backup: None })?;
    if !source_metadata.is_dir() {
        return Err(UpdateFailure {
            error: anyhow::anyhow!("update.source {} 不是目录", update.source.display()),
            backup: None,
        });
    }

    // 1. 自检：updater 自身 / 日志文件位于 target 内时仅记录警告，不阻塞流程
    if let Some(self_path) = &self_path
        && is_inside(self_path, &update.target)
    {
        tracing::warn!(
            "updater executable {} is inside target {}; it will be skipped in backup and clean",
            self_path.display(),
            update.target.display()
        );
    }
    if let Some(log_file) = log_file
        && is_inside(log_file, &update.target)
    {
        tracing::warn!(
            "updater log file {} is inside target {}; it will be skipped in backup and clean",
            log_file.display(),
            update.target.display()
        );
    }

    // 2. 备份：保留路径（含嵌套 source）与 updater 自身、日志一并排除
    // 备份未完成时失败不携带路径，避免拿半成品备份还原
    let backup_location = (|| -> Result<Option<PathBuf>> {
        if !backup.enabled {
            return Ok(None);
        }
        let location = match &backup.location {
            Some(location) => location.clone(),
            None => {
                let location = default_backup_location(&update.target);
                tracing::info!("backup location not set, using {}", location.display());
                location
            }
        };
        let mut exclude = preserve.clone();
        if let Some(self_path) = &self_path {
            exclude.push(self_path.clone());
        }
        if let Some(log_file) = log_file {
            exclude.push(log_file.to_path_buf());
        }
        tracing::info!("backing up {} -> {}", update.target.display(), location.display());
        progress.update(format!(
            "[update] backing up {} -> {}",
            update.target.display(),
            location.display()
        ));
        copy_dir(&update.target, &location, &exclude)
            .with_context(|| format!("backup {} -> {}", update.target.display(), location.display()))?;
        tracing::info!("backup completed: {} -> {}", update.target.display(), location.display());
        progress.update(format!("[update] backup done: {}", base_name(&location)));
        Ok(Some(location))
    })()
    .map_err(|error| UpdateFailure { error, backup: None })?;

    // 3. 清理
    if update.mode == UpdateMode::Replace {
        tracing::info!(
            "cleaning {} (preserving {} entries)",
            update.target.display(),
            update.preserve.len()
        );
        progress.update(format!(
            "[update] cleaning {} (preserving {} entries)",
            update.target.display(),
            update.preserve.len()
        ));
        clean_target(&update.target, &preserve, self_path.as_deref(), log_file)
            .with_context(|| format!("clean {}", update.target.display()))
            .map_err(|error| UpdateFailure {
                error,
                backup: backup_location.clone(),
            })?;
        tracing::info!("clean completed: {}", update.target.display());
    }

    // 4. 拷贝
    tracing::info!("copying {} -> {}", update.source.display(), update.target.display());
    progress.update(format!(
        "[update] copying {} -> {}",
        update.source.display(),
        update.target.display()
    ));
    sync_source_to_target(&update.source, &update.target, &preserve, log_file)
        .with_context(|| format!("copy {} -> {}", update.source.display(), update.target.display()))
        .map_err(|error| UpdateFailure {
            error,
            backup: backup_location.clone(),
        })?;
    tracing::info!("copy completed: {} -> {}", update.source.display(), update.target.display());
    Ok(backup_location)
}

/// 删除本次备份目录（best-effort）
///
/// 仅在 launch 阶段成功返回之后调用；失败只记警告、不影响成功结论。
pub(crate) fn cleanup_backup(update: &Update, backup: Option<&Path>, progress: &Progress) {
    let Some(backup) = backup else {
        return;
    };
    if backup.parent().is_none_or(|parent| parent == backup) {
        tracing::warn!("skip backup cleanup: {} looks like a volume root", backup.display());
        return;
    }
    if is_inside(&update.target, backup) {
        tracing::warn!(
            "skip backup cleanup: {} contains update.target {}",
            backup.display(),
            update.target.display()
        );
        return;
    }
    if fs::metadata(backup).is_err() {
        tracing::info!("backup cleanup skipped: {} is not accessible", backup.display());
        return;
    }
    progress.update(format!("[cleanup] removing backup {}", backup.display()));
    match fs::remove_dir_all(backup) {
        Ok(()) => {
            tracing::info!("backup cleanup completed: {} removed", backup.display());
            progress.update(format!("[cleanup] backup removed: {}", base_name(backup)));
        }
        Err(error) => {
            tracing::warn!("backup cleanup failed for {}: {error}", backup.display());
            progress.update(format!("[cleanup] backup removal failed: {}", backup.display()));
        }
    }
}

fn base_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// 未指定备份落点时的默认位置：`<target 父目录>/<target 名>.bak-<UTC 时间戳>`
fn default_backup_location(target: &Path) -> PathBuf {
    let parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let base = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "target".to_owned());
    let stamp = jiff::Timestamp::now().strftime("%Y%m%d%H%M%S").to_string();
    parent.join(format!("{base}.bak-{stamp}"))
}

/// 递归复制 `src` 到 `dst`；命中 `exclude` 的源路径被跳过（目录整树跳过）
pub(crate) fn copy_dir(src: &Path, dst: &Path, exclude: &[PathBuf]) -> Result<()> {
    copy_tree(src, dst, &|source, _target| path_in_set(source, exclude))
}

/// 递归复制 `src` 到 `dst`；命中 `exclude` 的目标路径被跳过（用于还原时保护 preserve）
pub(crate) fn copy_dir_skipping_dst(src: &Path, dst: &Path, exclude: &[PathBuf]) -> Result<()> {
    copy_tree(src, dst, &|_source, target| path_in_set(target, exclude))
}

fn copy_tree(src: &Path, dst: &Path, skip: &dyn Fn(&Path, &Path) -> bool) -> Result<()> {
    if skip(src, dst) {
        return Ok(());
    }
    let metadata = fs::metadata(src).with_context(|| format!("读取 {}", src.display()))?;
    if metadata.is_dir() {
        fs::create_dir_all(dst).with_context(|| format!("创建目录 {}", dst.display()))?;
        for entry in fs::read_dir(src).with_context(|| format!("读取目录 {}", src.display()))? {
            let entry = entry.with_context(|| format!("读取目录项 {}", src.display()))?;
            let path = entry.path();
            let target = dst.join(entry.file_name());
            if skip(&path, &target) {
                continue;
            }
            let file_type = entry
                .file_type()
                .with_context(|| format!("读取文件类型 {}", path.display()))?;
            if file_type.is_dir() {
                copy_tree(&path, &target, skip)?;
            } else {
                copy_file(&path, &target)?;
            }
        }
        Ok(())
    } else {
        copy_file(src, dst)
    }
}

fn copy_file(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).with_context(|| format!("创建目录 {}", parent.display()))?;
    }
    fs::copy(src, dst).with_context(|| format!("复制 {} -> {}", src.display(), dst.display()))?;
    Ok(())
}

pub(super) fn clean_target(
    target: &Path,
    preserve: &[PathBuf],
    self_path: Option<&Path>,
    log_file: Option<&Path>,
) -> Result<()> {
    let self_norm = self_path.map(normalize);
    let log_norm = log_file.map(normalize);
    remove_tree(target, preserve, self_norm.as_deref(), log_norm.as_deref())
}

/// 递归删除 `dir` 下的内容；命中保留集合、updater 自身或日志文件的路径不删除
/// （目录保留整树）。`dir` 自身不删除；仅当被清空后由父级删除。
fn remove_tree(dir: &Path, preserve: &[PathBuf], self_norm: Option<&str>, log_norm: Option<&str>) -> Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).with_context(|| format!("读取目录 {}", dir.display())),
    };
    for entry in entries {
        let entry = entry.with_context(|| format!("读取目录项 {}", dir.display()))?;
        let path = entry.path();
        let norm = normalize(&path);
        if self_norm == Some(norm.as_str()) || path_in_set(&path, preserve) || log_norm == Some(norm.as_str()) {
            continue;
        }
        let file_type = entry
            .file_type()
            .with_context(|| format!("读取文件类型 {}", path.display()))?;
        if file_type.is_dir() {
            remove_tree(&path, preserve, self_norm, log_norm)?;
            let empty = fs::read_dir(&path)
                .with_context(|| format!("读取目录 {}", path.display()))?
                .next()
                .is_none();
            if empty {
                fs::remove_dir(&path).with_context(|| format!("删除目录 {}", path.display()))?;
            }
        } else {
            fs::remove_file(&path).with_context(|| format!("删除文件 {}", path.display()))?;
        }
    }
    Ok(())
}

/// 将 source 同步到 target；目标路径命中 preserve 且已存在时跳过写入，
/// 命中 updater 日志文件的路径不写入。
fn sync_source_to_target(source: &Path, target: &Path, preserve: &[PathBuf], log_file: Option<&Path>) -> Result<()> {
    let log_norm = log_file.map(normalize);
    sync_dir(source, target, source, preserve, log_norm.as_deref())
}

fn sync_dir(source: &Path, target: &Path, source_root: &Path, preserve: &[PathBuf], log_norm: Option<&str>) -> Result<()> {
    let metadata = fs::metadata(source).with_context(|| format!("读取 {}", source.display()))?;
    if !metadata.is_dir() {
        bail!("update.source {} 不是目录", source.display());
    }
    fs::create_dir_all(target).with_context(|| format!("创建目录 {}", target.display()))?;
    for entry in fs::read_dir(source).with_context(|| format!("读取目录 {}", source.display()))? {
        let entry = entry.with_context(|| format!("读取目录项 {}", source.display()))?;
        let source_path = entry.path();
        let target_path = target.join(entry.file_name());
        if is_inside(&target_path, source_root) {
            tracing::warn!(
                "skip writing {}: it is inside update.source {}",
                target_path.display(),
                source_root.display()
            );
            continue;
        }
        let file_type = entry
            .file_type()
            .with_context(|| format!("读取文件类型 {}", source_path.display()))?;
        if file_type.is_dir() {
            sync_dir(&source_path, &target_path, source_root, preserve, log_norm)?;
            continue;
        }
        let target_norm = normalize(&target_path);
        if log_norm == Some(target_norm.as_str()) {
            tracing::warn!("skip writing {}: it is the updater log file", target_path.display());
            continue;
        }
        if path_in_set(&target_path, preserve) && target_path.exists() {
            tracing::warn!("skip writing {}: preserved and already exists", target_path.display());
            continue;
        }
        copy_file(&source_path, &target_path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::paths::TEST_DATA_PATH;
    use crate::config::{Backup, Update};
    use crate::progress::Progress;

    fn scratch(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let root = std::path::PathBuf::from(TEST_DATA_PATH).join(format!("updater-update-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let dir = root.join("x");
        (root, dir)
    }

    fn update(source: &Path, target: &Path) -> Update {
        Update {
            source: source.to_path_buf(),
            target: target.to_path_buf(),
            mode: UpdateMode::Replace,
            preserve: Vec::new(),
        }
    }

    /// 备份 → 清理 → 拷贝顺序与隐式跳过（日志文件 / 排除集合 / 保留集合）
    #[test]
    fn execute_backs_up_cleans_and_copies() {
        let root = scratch("execute").0;
        let source = root.join("src");
        let target = root.join("app");
        let backup = root.join("backup");
        fs::create_dir_all(source.join("temp")).unwrap();
        fs::create_dir_all(target.join("temp")).unwrap();
        fs::write(source.join("app.exe"), "new").unwrap();
        fs::write(source.join("temp/new.txt"), "new temp").unwrap();
        fs::write(source.join("updater.log"), "source log").unwrap();
        fs::write(target.join("app.exe"), "old").unwrap();
        fs::write(target.join("keep.txt"), "keep").unwrap();
        fs::write(target.join("temp/old.txt"), "old temp").unwrap();
        fs::write(target.join("updater.log"), "live log").unwrap();

        let mut config = update(&source, &target);
        config.preserve = vec![PathBuf::from("temp")];
        let backup_config = Backup {
            enabled: true,
            location: Some(backup.clone()),
            cleanup_on_success: false,
        };
        let log_file = target.join("updater.log");

        let location = execute(&config, &backup_config, Some(&log_file), &Progress::new(false))
            .unwrap()
            .unwrap();
        assert_eq!(location, backup);
        assert_eq!(fs::read_to_string(backup.join("app.exe")).unwrap(), "old");
        assert_eq!(fs::read_to_string(backup.join("keep.txt")).unwrap(), "keep");
        assert!(!backup.join("temp").exists(), "preserve 子树应被备份跳过");
        assert!(!backup.join("updater.log").exists(), "运行中的更新器日志文件应被隐式排除");

        assert_eq!(fs::read_to_string(target.join("app.exe")).unwrap(), "new");
        assert!(!target.join("keep.txt").exists(), "未保留的旧文件应被清理");
        assert_eq!(fs::read_to_string(target.join("temp/old.txt")).unwrap(), "old temp");
        assert_eq!(fs::read_to_string(target.join("temp/new.txt")).unwrap(), "new temp");
        assert_eq!(fs::read_to_string(target.join("updater.log")).unwrap(), "live log");
        let _ = fs::remove_dir_all(root);
    }

    /// source 缺失或不是目录时，在清理 target 之前失败
    #[test]
    fn missing_source_does_not_touch_target() {
        let root = scratch("preflight").0;
        let target = root.join("app");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("app.exe"), "old").unwrap();

        let mut config = update(&root.join("missing"), &target);
        let backup = Backup::default();
        let error = execute(&config, &backup, None, &Progress::new(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("missing"), "{error}");
        assert_eq!(fs::read_to_string(target.join("app.exe")).unwrap(), "old");

        config.source = target.join("app.exe");
        let error = execute(&config, &backup, None, &Progress::new(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("不是目录"), "{error}");
        assert_eq!(fs::read_to_string(target.join("app.exe")).unwrap(), "old");
        let _ = fs::remove_dir_all(root);
    }

    /// source 位于 target 的 preserve 目录内：清理不删源，同步不写进 source 自身
    #[test]
    fn nested_source_inside_target_is_safe() {
        let root = scratch("nested").0;
        let target = root.join("app");
        let source = target.join("data/temp/update/staging/portable-source-0.9.0");
        let backup = target.join("data/temp/update/backup/bak");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&backup).unwrap();
        fs::create_dir_all(target.join("data/logs")).unwrap();
        fs::write(target.join("app.exe"), "old").unwrap();
        fs::write(target.join("data/logs/live.log"), "live").unwrap();
        fs::write(source.join("app.exe"), "new").unwrap();
        // 模拟新包带 data 树且目标路径正好映射回 source 自身
        let nested = source.join("data/temp/update/staging/portable-source-0.9.0");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("self.txt"), "must not be copied").unwrap();
        fs::write(source.join("data/new.txt"), "new data").unwrap();

        let mut config = update(&source, &target);
        config.preserve = vec![PathBuf::from("data")];
        let backup_config = Backup {
            enabled: true,
            location: Some(backup.clone()),
            cleanup_on_success: false,
        };

        let location = execute(&config, &backup_config, None, &Progress::new(false))
            .unwrap()
            .unwrap();
        assert_eq!(location, backup);
        assert_eq!(fs::read_to_string(target.join("app.exe")).unwrap(), "new");
        assert_eq!(
            fs::read_to_string(source.join("app.exe")).unwrap(),
            "new",
            "清理不得删除 source"
        );
        assert_eq!(fs::read_to_string(target.join("data/logs/live.log")).unwrap(), "live");
        assert_eq!(fs::read_to_string(source.join("data/new.txt")).unwrap(), "new data");
        assert!(!source.join("self.txt").exists(), "同步不得写入 update.source 自身");
        assert_eq!(fs::read_to_string(backup.join("app.exe")).unwrap(), "old");
        assert!(!backup.join("data").exists(), "备份应排除 preserve 目录");
        let _ = fs::remove_dir_all(root);
    }

    /// update.backup.location 省略时自动生成；cleanup_backup 删除其树
    #[test]
    fn default_backup_location_and_cleanup() {
        let root = scratch("cleanup").0;
        let source = root.join("src");
        let target = root.join("app");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(source.join("a.txt"), "new").unwrap();
        fs::write(target.join("a.txt"), "old").unwrap();
        let config = update(&source, &target);
        let backup_config = Backup {
            enabled: true,
            location: None,
            cleanup_on_success: true,
        };

        let backup = execute(&config, &backup_config, None, &Progress::new(false))
            .unwrap()
            .unwrap();
        assert!(backup.exists());
        cleanup_backup(&config, Some(&backup), &Progress::new(false));
        assert!(!backup.exists());
        assert!(target.exists());
        let _ = fs::remove_dir_all(root);
    }

    /// cleanup 拒绝删除 target 自身与其祖先
    #[test]
    fn cleanup_refuses_ancestor_and_target() {
        let root = scratch("ancestor").0;
        let target = root.join("app");
        fs::create_dir_all(&target).unwrap();
        let config = update(&root.join("src"), &target);

        cleanup_backup(&config, Some(&root), &Progress::new(false));
        assert!(target.exists(), "祖先目录不能被删");

        cleanup_backup(&config, Some(&target), &Progress::new(false));
        assert!(target.exists(), "target 自身不能被删");

        // 空备份位置与不存在的备份都静默跳过
        cleanup_backup(&config, None, &Progress::new(false));
        cleanup_backup(&config, Some(&root.join("missing")), &Progress::new(false));
        let _ = fs::remove_dir_all(root);
    }
}
