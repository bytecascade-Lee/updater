//! 集成测试公共设施：每个测试独占 `data/tests/e2e-<name>-<id>/` 目录

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub struct TestRoot {
    pub root: PathBuf,
}

impl TestRoot {
    pub fn new(name: &str) -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("data").join("tests");
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let root = base.join(format!("e2e-{name}-{}-{nanos}-{sequence}", std::process::id()));
        fs::create_dir_all(&root).expect("创建测试目录失败");
        Self { root }
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    pub fn write(&self, relative: &str, content: &str) -> PathBuf {
        let path = self.path(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("创建父目录失败");
        }
        fs::write(&path, content).expect("写入测试文件失败");
        path
    }

    /// 渲染 `resources/tests/configs/<template>` 并写入当前测试目录的 `config.json`
    pub fn config(&self, template: &str) -> PathBuf {
        let template_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("tests")
            .join("configs")
            .join(template);
        let template = fs::read_to_string(&template_path)
            .unwrap_or_else(|error| panic!("读取配置模板 {} 失败：{error}", template_path.display()));
        let rendered = template
            .replace("{{ROOT}}", &json_fragment(&self.root))
            .replace("{{CMD}}", &json_fragment(&cmd_exe()));
        serde_json::from_str::<serde_json::Value>(&rendered).expect("渲染后的配置必须是合法 JSON");
        self.write("config.json", &rendered)
    }

    pub fn run(&self, config: &Path) -> Output {
        Command::new(env!("CARGO_BIN_EXE_updater"))
            .arg(config)
            .output()
            .expect("启动 updater 失败")
    }

    /// 轮询等待异步子进程写出的非空文件
    pub fn wait_for_non_empty(&self, path: &Path, timeout: Duration) -> String {
        let deadline = Instant::now() + timeout;
        loop {
            if let Ok(text) = fs::read_to_string(path)
                && !text.trim().is_empty()
            {
                return text;
            }
            if Instant::now() >= deadline {
                panic!("等待文件超时：{}\nupdater 日志：\n{}", path.display(), self.log_text());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    pub fn log_text(&self) -> String {
        fs::read_to_string(self.path("logs/updater.log")).unwrap_or_else(|error| format!("<读取 updater 日志失败：{error}>"))
    }
}

impl Drop for TestRoot {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("保留失败用例目录：{}", self.root.display());
            return;
        }
        // 异步拉起的子进程退出后可能短暂占用工作目录，清理时重试
        for attempt in 0..10 {
            match fs::remove_dir_all(&self.root) {
                Ok(()) => return,
                Err(error) if attempt == 9 => {
                    eprintln!("清理测试目录失败 {}：{error}", self.root.display());
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }
}

/// 转成可直接嵌入 JSON 字符串字面量内部的路径文本（保留 Windows 原生分隔符）
fn json_fragment(path: &Path) -> String {
    let text = path.to_string_lossy();
    let encoded = serde_json::to_string(text.as_ref()).expect("路径转 JSON 字符串失败");
    encoded[1..encoded.len() - 1].to_owned()
}

fn cmd_exe() -> PathBuf {
    std::env::var_os("ComSpec")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"))
}
