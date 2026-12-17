//! 配置校验：取值约束、必填字段、绝对路径与备份落点

use super::{Config, Error, check_version};
use crate::config::model::ExecutionMode;
use crate::util::path::{is_inside, path_in_set};
use std::path::Path;

impl Config {
    /// 校验版本号、必填字段、PID 列表、绝对路径、启动枚举与备份落点
    pub fn validate(&self) -> Result<(), Error> {
        check_version(i64::from(self.version))?;

        for (index, pid) in self.wait.pids.iter().enumerate() {
            if *pid == 0 {
                return Err(Error::Invalid(format!("wait.pids[{index}] = 0：pid 必须为正整数")));
            }
        }

        if self.rollback.max_attempts < 1 {
            return Err(Error::Invalid(format!(
                "rollback.max_attempts 至少为 1，实际为 {}",
                self.rollback.max_attempts
            )));
        }

        require_absolute("update.source", &self.update.source)?;
        require_absolute("update.target", &self.update.target)?;
        for entry in &self.update.preserve {
            require_absolute("update.preserve 条目", entry)?;
        }
        if self.update.target.parent().is_none() {
            return Err(Error::Invalid(format!(
                "update.target（{}）不能是卷根目录",
                self.update.target.display()
            )));
        }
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
        if is_inside(&self.update.source, &self.update.target) {
            if !path_in_set(&self.update.source, &self.update.preserve) {
                return Err(Error::Invalid(format!(
                    "update.source（{}）位于 update.target（{}）内部，但未落在任何 update.preserve 条目之下：清理会删除源",
                    self.update.source.display(),
                    self.update.target.display()
                )));
            }
            if self.update.backup.enabled {
                if !path_in_set(&self.update.source, &self.update.backup.exclude) {
                    return Err(Error::Invalid(format!(
                        "update.source（{}）位于 update.target（{}）内部，但未落在任何 update.backup.exclude 条目之下：备份会包含源，回滚还原时会把源拷回自身",
                        self.update.source.display(),
                        self.update.target.display()
                    )));
                }
                if let Some(location) = &self.update.backup.location
                    && (is_inside(location, &self.update.source) || is_inside(&self.update.source, location))
                {
                    return Err(Error::Invalid(format!(
                        "update.backup.location（{}）与 update.source（{}）不能相同或互为父子目录",
                        location.display(),
                        self.update.source.display()
                    )));
                }
            }
        }

        if let Some(location) = &self.update.backup.location {
            require_absolute("update.backup.location", location)?;
            if is_inside(&self.update.target, location) {
                return Err(Error::Invalid(format!(
                    "update.backup.location（{}）不能是 update.target（{}）自身或其祖先目录",
                    location.display(),
                    self.update.target.display()
                )));
            }
            if is_inside(location, &self.update.target) {
                if !path_in_set(location, &self.update.backup.exclude) {
                    return Err(Error::Invalid(format!(
                        "update.backup.location（{}）位于 update.target（{}）内部，但未落在任何 update.backup.exclude 条目之下：备份会把 target 拷贝进自身",
                        location.display(),
                        self.update.target.display()
                    )));
                }
                if !path_in_set(location, &self.update.preserve) {
                    return Err(Error::Invalid(format!(
                        "update.backup.location（{}）位于 update.target（{}）内部，但未落在任何 update.preserve 条目之下：备份会被随后的 clean 阶段删除",
                        location.display(),
                        self.update.target.display()
                    )));
                }
            }
        }

        require_absolute("launch.execution.path", &self.launch.execution.path)?;
        if self.launch.execution.mode == ExecutionMode::Interpreted && self.launch.execution.interpreter.is_empty() {
            return Err(Error::Invalid(
                "launch.execution.mode 为 interpreted 时，launch.execution.interpreter 不能为空".to_owned(),
            ));
        }

        if let Some(workspace) = &self.launch.context.workspace {
            require_absolute("launch.context.workspace", workspace)?;
        }
        if let Some(fallback) = &self.rollback.fallback_executable {
            require_absolute("rollback.fallback_executable", fallback)?;
        }
        if let Some(log_file) = &self.runtime.log.file {
            require_absolute("runtime.log.file", log_file)?;
        }

        Ok(())
    }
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
