//! 路径归一化与包含判定

use std::path::{Component, Path, PathBuf};

/// 归一化路径：清理冗余分隔符与 `.`/`..`，折叠大小写（Windows 路径大小写不敏感）
pub fn normalize(path: &Path) -> String {
    let mut prefix = String::new();
    let mut rooted = false;
    let mut parts: Vec<String> = Vec::new();

    for component in path.components() {
        match component {
            Component::Prefix(prefix_component) => {
                prefix = prefix_component
                    .as_os_str()
                    // [TODO]: 为 Unix 同样实现一套 normalize，但是保留大小写
                    .to_string_lossy()
                    .replace('\\', "/")
                    .to_lowercase();
            }
            Component::RootDir => rooted = true,
            Component::CurDir => {}
            Component::ParentDir => {
                if parts.pop().is_none() && !rooted {
                    parts.push("..".to_owned());
                }
            }
            Component::Normal(part) => parts.push(part.to_string_lossy().to_lowercase()),
        }
    }

    let mut out = prefix;
    if rooted {
        out.push('/');
    }
    out.push_str(&parts.join("/"));
    out
}

/// 判断 `path` 是否位于 `dir` 内部（含二者相等）
pub fn is_inside(path: &Path, dir: &Path) -> bool {
    let path = normalize(path);
    let dir = normalize(dir);
    if path.is_empty() || dir.is_empty() {
        return false;
    }
    with_trailing_separator(&path).starts_with(&with_trailing_separator(&dir))
}

/// 判断 `path` 是否命中集合中的某条目：精确相等，或位于某条目（目录）之下
///
/// 集合条目内部按 [`normalize`] 归一化，调用方无需预处理。
pub fn path_in_set(path: &Path, entries: &[PathBuf]) -> bool {
    entries.iter().any(|entry| is_inside(path, entry))
}

fn with_trailing_separator(norm: &str) -> String {
    if norm.ends_with('/') {
        norm.to_owned()
    } else {
        format!("{norm}/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_separators_case_and_components() {
        assert_eq!(normalize(Path::new("C:/App/Temp")), "c:/app/temp");
        assert_eq!(normalize(Path::new("C:\\App\\")), "c:/app");
        assert_eq!(normalize(Path::new("C:\\App\\.\\Temp\\..\\Data")), "c:/app/data");
        assert_eq!(normalize(Path::new("C:\\")), "c:/");
        assert_eq!(normalize(Path::new("C:\\App/Temp")), "c:/app/temp");
    }

    #[test]
    fn normalizes_unc_paths() {
        assert_eq!(
            normalize(Path::new(r"\\Server\Share\Dir")),
            "//server/share/dir"
        );
        assert_eq!(normalize(Path::new(r"\\Server\Share")), "//server/share/");
    }

    #[test]
    fn containment_handles_equality_nesting_and_siblings() {
        let app = Path::new("C:/App");
        assert!(is_inside(Path::new("C:/App"), app));
        assert!(is_inside(Path::new("c:\\app\\temp"), app));
        assert!(is_inside(Path::new("C:/App/Temp/upd/backup"), app));
        assert!(!is_inside(Path::new("C:/App2/temp"), app));
        assert!(!is_inside(Path::new("C:/Other"), app));
    }

    #[test]
    fn set_membership_hits_exact_or_descendant_entries() {
        let entries = vec![PathBuf::from("C:/App/Temp"), PathBuf::from("C:/Logs")];
        assert!(path_in_set(Path::new("c:\\app\\temp"), &entries));
        assert!(path_in_set(Path::new(r"C:\App\Temp\upd\backup"), &entries));
        assert!(path_in_set(Path::new(r"C:\Logs\a.log"), &entries));
        assert!(!path_in_set(Path::new(r"C:\App\Temp2"), &entries));
        assert!(!path_in_set(Path::new(r"C:\App"), &entries));
        assert!(!path_in_set(Path::new(r"C:\App\Temp"), &[]));
    }
}
