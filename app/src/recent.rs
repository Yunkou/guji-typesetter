//! 最近打开的用户文稿路径（存在应用数据目录，不进仓库）。
//!
//! `TENGLU_RECENT_FILE` 可覆盖存储路径。单元测试（`cfg(test)`）以及 `nsh test`
//! 的无头运行器默认写到临时文件，不依赖调用者设置该变量，避免污染用户真实列表。

use std::fs;
use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 12;

fn recent_path() -> PathBuf {
    if let Some(p) = std::env::var_os("TENGLU_RECENT_FILE")
        && !p.is_empty()
    {
        return PathBuf::from(p);
    }
    // 单元测试编译进 cfg(test)。nsh test 把本库当普通依赖链进无头运行器，
    // 那里没有 cfg(test)，所以再按运行器可执行文件名识别。
    if cfg!(test) || nsh_test_runner() {
        return std::env::temp_dir()
            .join(format!("tenglu-recent-test-{}.json", std::process::id()));
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Library/Application Support/dev.tenglu.app/recent.json")
}

/// nsh test 无头运行器：nsh-app-nsh-app-app-test，或 deps 下带哈希的同名文件。
fn nsh_test_runner() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(name) = exe.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    name == "nsh-app-nsh-app-app-test" || name.starts_with("nsh_app_nsh_app_app_test-")
}

pub fn load_recent() -> Vec<PathBuf> {
    let path = recent_path();
    let Ok(text) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    parse_recent(&text)
}

fn parse_recent(text: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            i += 1;
            let start = i;
            let mut s = String::new();
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    s.push(bytes[i + 1] as char);
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    if !s.is_empty() || start < i {
                        if s.is_empty() {
                            out.push(PathBuf::from(&text[start..i]));
                        } else {
                            out.push(PathBuf::from(s));
                        }
                    }
                    i += 1;
                    break;
                }
                s.push(bytes[i] as char);
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}

pub fn remember_recent(path: &Path) {
    let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut list = load_recent();
    list.retain(|p| p != &abs);
    list.insert(0, abs);
    list.truncate(MAX_RECENT);
    save_recent(&list);
}

fn save_recent(list: &[PathBuf]) {
    let path = recent_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut body = String::from("[\n");
    for (i, p) in list.iter().enumerate() {
        let s = p.to_string_lossy();
        let esc = s.replace('\\', "\\\\").replace('"', "\\\"");
        if i > 0 {
            body.push_str(",\n");
        }
        body.push_str("  \"");
        body.push_str(&esc);
        body.push('"');
    }
    body.push_str("\n]\n");
    let _ = fs::write(path, body);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_recent_reads_paths() {
        let text = "[\n  \"/tmp/a.txt\",\n  \"/tmp/b.txt\"\n]\n";
        let list = parse_recent(text);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0], PathBuf::from("/tmp/a.txt"));
    }

    #[test]
    fn recent_path_honors_tenglu_recent_file_env() {
        let dir = std::env::temp_dir().join(format!(
            "tenglu-recent-env-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("recent.json");
        let prev = std::env::var_os("TENGLU_RECENT_FILE");
        // 测试进程内临时覆盖；跑整仓测试时也应在外壳设好 TENGLU_RECENT_FILE
        // SAFETY: 单测临时改路径；测完恢复。
        unsafe {
            std::env::set_var("TENGLU_RECENT_FILE", &path);
        }
        assert_eq!(recent_path(), path);
        let demo = dir.join("demo.txt");
        fs::write(&demo, "hi\n").unwrap();
        remember_recent(&demo);
        let list = load_recent();
        assert!(
            list.iter().any(|p| p.ends_with("demo.txt")),
            "should write into overridden file: {list:?}"
        );
        unsafe {
            match prev {
                Some(v) => std::env::set_var("TENGLU_RECENT_FILE", v),
                None => std::env::remove_var("TENGLU_RECENT_FILE"),
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
