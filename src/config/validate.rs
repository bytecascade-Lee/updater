//! 配置校验：取值约束、必填字段、绝对路径与备份落点

use super::{Config, Error, Execution, ExecutionMode, check_version};
use crate::util::path::{is_inside, path_in_set};
use std::path::{Component, Path};

impl Config {
    /// 校验版本号、必填字段、PID 列表、路径布局、启动枚举与恢复策略
    pub fn validate(&self) -> Result<(), Error> {
        check_version(i64::from(self.version))?;

        for (index, pid) in self.wait.pids.iter().enumerate() {
            if *pid == 0 {
                return Err(Error::Invalid(format!("wait.pids[{index}] = 0：pid 必须为正整数")));
            }
        }

        if self.recovery.max_attempts < 1 {
            return Err(Error::Invalid(format!(
                "recovery.max_attempts 至少为 1，实际为 {}",
                self.recovery.max_attempts
            )));
        }

        require_absolute("update.source", &self.update.source)?;
        require_absolute("update.target", &self.update.target)?;
        for entry in &self.update.preserve {
            validate_preserve_entry(entry)?;
        }
        if self.update.target.parent().is_none() {
            return Err(Error::Invalid(format!(
                "update.target（{}）不能是卷根目录",
                self.update.target.display()
            )));
        }

        let preserve = self.update.preserve_paths();
        if is_inside(&self.update.source, &self.update.target) && is_inside(&self.update.target, &self.update.source) {
            return Err(Error::Invalid(format!(
                "update.source（{}）与 update.target（{}）不能相同",
                self.update.source.display(),
                self.update.target.display()
            )));
        }
        if is_inside(&self.update.target, &self.update.source) {
            return Err(Error::Invalid(format!(
                "update.target（{}）不能位于 update.source（{}）内部：拷贝会递归覆盖自身",
                self.update.target.display(),
                self.update.source.display()
            )));
        }
        if is_inside(&self.update.source, &self.update.target) && !path_in_set(&self.update.source, &preserve) {
            return Err(Error::Invalid(format!(
                "update.source（{}）位于 update.target（{}）内部，但未落在任何 update.preserve 条目之下：清理会删除源",
                self.update.source.display(),
                self.update.target.display()
            )));
        }

        if let Some(location) = &self.backup.location {
            require_absolute("backup.location", location)?;
            if is_inside(&self.update.target, location) {
                return Err(Error::Invalid(format!(
                    "backup.location（{}）不能是 update.target（{}）自身或其祖先目录",
                    location.display(),
                    self.update.target.display()
                )));
            }
            if is_inside(location, &self.update.target) && !path_in_set(location, &preserve) {
                return Err(Error::Invalid(format!(
                    "backup.location（{}）位于 update.target（{}）内部，但未落在任何 update.preserve 条目之下：清理与备份都会破坏备份落点",
                    location.display(),
                    self.update.target.display()
                )));
            }
        }
        if self.backup.enabled
            && let Some(location) = &self.backup.location
            && (is_inside(location, &self.update.source) || is_inside(&self.update.source, location))
        {
            return Err(Error::Invalid(format!(
                "backup.location（{}）与 update.source（{}）不能相同或互为父子目录",
                location.display(),
                self.update.source.display()
            )));
        }

        if self.recovery.restore && !self.backup.enabled {
            return Err(Error::Invalid(
                "recovery.restore 为 true 时要求 backup.enabled 为 true".to_owned(),
            ));
        }

        validate_execution("launch.execution", &self.launch.execution)?;
        if let Some(workspace) = &self.launch.context.workspace {
            require_absolute("launch.context.workspace", workspace)?;
        }
        if let Some(launch) = &self.recovery.launch {
            validate_execution("recovery.launch.execution", &launch.execution)?;
            if let Some(workspace) = &launch.context.workspace {
                require_absolute("recovery.launch.context.workspace", workspace)?;
            }
        }
        if let Some(log_file) = &self.runtime.log.file {
            require_absolute("runtime.log.file", log_file)?;
        }

        Ok(())
    }
}

fn validate_execution(name: &str, execution: &Execution) -> Result<(), Error> {
    require_absolute(&format!("{name}.path"), &execution.path)?;
    if execution.mode == ExecutionMode::Interpreted && execution.interpreter.is_empty() {
        return Err(Error::Invalid(format!(
            "{name}.interpreter 不能为空（mode 为 interpreted 时必填）"
        )));
    }
    Ok(())
}

fn validate_preserve_entry(entry: &Path) -> Result<(), Error> {
    if entry.as_os_str().is_empty() {
        return Err(Error::Invalid("update.preserve 条目不能为空".to_owned()));
    }
    if entry.is_absolute() {
        return Err(Error::Invalid(format!(
            "update.preserve 条目必须是相对 update.target 的路径：{}",
            entry.display()
        )));
    }
    if entry.components().any(|component| !matches!(component, Component::Normal(_))) {
        return Err(Error::Invalid(format!(
            "update.preserve 条目只能包含普通路径段（不能含 .、..、根或前缀）：{}",
            entry.display()
        )));
    }
    Ok(())
}

fn require_absolute(name: &str, path: &Path) -> Result<(), Error> {
    if path.as_os_str().is_empty() {
        return Err(Error::Invalid(format!("{name} 为必填项")));
    }
    if !path.is_absolute() {
        return Err(Error::Invalid(format!("{name} 必须是绝对路径：{}", path.display())));
    }
    Ok(())
}
