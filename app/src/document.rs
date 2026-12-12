//! 文稿读写：源文本 `*.txt` 与侧车 `*.tenglu.json` 成对保存。
//!
//! 纯 Rust，不依赖 NSH。侧车里除 `overlays` 以外的字段（版式、预设…）在另存时尽量原样保留；
//! 印章位置写入侧车的 `overlays`，不另写 `*.overlays.json`。

use std::path::{Path, PathBuf};

use guji_engine::StampSpec;
use guji_svg::{SidecarError, parse_overlays};

use crate::model::{json_str, overlays_array_json};

/// 打开一份用户文稿后的内容。
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedDocument {
    pub source: String,
    pub stamps: Vec<StampSpec>,
    /// 源文本路径（一律落到 `.txt`）
    pub source_path: PathBuf,
    /// 侧车原文（没有侧车则为 `None`）；保存时用来保留非 overlays 字段
    pub sidecar_text: Option<String>,
    pub title: String,
}

/// 与源文本同目录、同主名的侧车路径：`foo.txt` → `foo.tenglu.json`。
pub fn sidecar_path_for(source_path: &Path) -> PathBuf {
    let parent = source_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("untitled");
    parent.join(format!("{stem}.tenglu.json"))
}

/// 源文本路径：传入 `.txt` 原样返回；传入 `.tenglu.json` 则换成同主名 `.txt`。
pub fn source_path_for(path: &Path) -> PathBuf {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "json" {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("untitled.tenglu.json");
        let stem = name
            .strip_suffix(".tenglu.json")
            .or_else(|| name.strip_suffix(".json"))
            .unwrap_or(name);
        path.with_file_name(format!("{stem}.txt"))
    } else if ext == "txt" {
        path.to_path_buf()
    } else {
        // 无扩展名或其他：当作源文本，另加 .txt
        if path.extension().is_none() {
            path.with_extension("txt")
        } else {
            path.to_path_buf()
        }
    }
}

/// 从路径打开：可传 `.txt` 或 `.tenglu.json`。
pub fn load_document(path: &Path) -> Result<LoadedDocument, String> {
    let source_path = source_path_for(path);
    let sidecar_path = sidecar_path_for(&source_path);

    let source = if source_path.exists() {
        std::fs::read_to_string(&source_path).map_err(|e| format!("读源文本失败：{e}"))?
    } else if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    {
        // 只有侧车：试着从侧车 `source` 字段找，否则空文
        String::new()
    } else {
        return Err(format!("找不到源文本：{}", source_path.display()));
    };

    let (sidecar_text, stamps) = if sidecar_path.exists() {
        let text =
            std::fs::read_to_string(&sidecar_path).map_err(|e| format!("读侧车失败：{e}"))?;
        let stamps = parse_overlays(&text).map_err(|e: SidecarError| e.0)?;
        (Some(text), stamps)
    } else {
        (None, Vec::new())
    };

    let title = title_from_source(&source).unwrap_or_else(|| {
        source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("未命名")
            .to_owned()
    });

    Ok(LoadedDocument {
        source,
        stamps,
        source_path,
        sidecar_text,
        title,
    })
}

/// 写入源文本与侧车；印章进侧车 `overlays`。
pub fn save_document(
    source_path: &Path,
    source: &str,
    stamps: &[StampSpec],
    base_sidecar: Option<&str>,
) -> Result<PathBuf, String> {
    let source_path = source_path_for(source_path);
    if let Some(parent) = source_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    std::fs::write(&source_path, source).map_err(|e| format!("写源文本失败：{e}"))?;

    let file_name = source_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("untitled.txt");
    let sidecar = sidecar_with_overlays(base_sidecar, file_name, source, stamps);
    let sidecar_path = sidecar_path_for(&source_path);
    std::fs::write(&sidecar_path, sidecar).map_err(|e| format!("写侧车失败：{e}"))?;
    Ok(source_path)
}

/// 把当前印章写进侧车 JSON：有底稿就替换 `overlays`（并更新 `source`），否则写一份最小侧车。
pub fn sidecar_with_overlays(
    base: Option<&str>,
    source_file: &str,
    source_text: &str,
    stamps: &[StampSpec],
) -> String {
    let overlays = overlays_array_json(stamps);
    if let Some(base) = base
        && let Some(mut merged) = replace_json_array_field(base, "overlays", &overlays)
    {
        if let Some(next) = replace_json_string_field(&merged, "source", source_file) {
            merged = next;
        }
        // 保证以换行结尾
        if !merged.ends_with('\n') {
            merged.push('\n');
        }
        return merged;
    }
    let title = title_from_source(source_text).unwrap_or_else(|| {
        source_file
            .strip_suffix(".txt")
            .unwrap_or(source_file)
            .to_owned()
    });
    format!(
        "{{\n  \"tenglu\": 1,\n  \"source\": {},\n  \"meta\": {{\n    \"title\": {}\n  }},\n  \"overlays\": {}\n}}\n",
        json_str(source_file),
        json_str(&title),
        overlays
    )
}

/// 源文本首个 `# 篇名` 行。
pub fn title_from_source(source: &str) -> Option<String> {
    for line in source.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix('#') {
            // 不是 ##
            if rest.starts_with('#') {
                continue;
            }
            let title = rest.trim();
            if !title.is_empty() {
                return Some(title.to_owned());
            }
        }
    }
    None
}

/// 替换 JSON 对象顶层的字符串字段 `"key": "..."`；找不到则返回 `None`。
fn replace_json_string_field(json: &str, key: &str, value: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let bytes = json.as_bytes();
    let mut i = 0;
    let needle_bytes = needle.as_bytes();
    while i + needle_bytes.len() <= bytes.len() {
        if &bytes[i..i + needle_bytes.len()] == needle_bytes {
            let mut j = i + needle_bytes.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b':' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'"' {
                    let start = j;
                    j += 1;
                    while j < bytes.len() {
                        if bytes[j] == b'\\' {
                            j += 2;
                            continue;
                        }
                        if bytes[j] == b'"' {
                            let end = j + 1;
                            let mut out = String::with_capacity(json.len() + value.len());
                            out.push_str(&json[..start]);
                            out.push_str(&json_str(value));
                            out.push_str(&json[end..]);
                            return Some(out);
                        }
                        j += 1;
                    }
                }
            }
        }
        i += 1;
    }
    None
}

/// 替换 JSON 对象顶层的数组字段 `"key": [ … ]`；找不到则返回 `None`。
fn replace_json_array_field(json: &str, key: &str, array_json: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let bytes = json.as_bytes();
    let mut i = 0;
    let needle_bytes = needle.as_bytes();
    while i + needle_bytes.len() <= bytes.len() {
        if &bytes[i..i + needle_bytes.len()] == needle_bytes {
            let mut j = i + needle_bytes.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b':' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'[' {
                    let start = j;
                    let end = match_bracket(bytes, start)?;
                    let mut out = String::with_capacity(json.len() + array_json.len());
                    out.push_str(&json[..start]);
                    out.push_str(array_json);
                    out.push_str(&json[end..]);
                    return Some(out);
                }
            }
        }
        i += 1;
    }
    None
}

/// `bytes[start] == b'['`，返回匹配 `]` 之后的下标。
fn match_bracket(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape = false;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use guji_engine::{Color, StampAnchor, StampBlend, StampSpec};

    fn stamp(id: &str, x: f32, y: f32) -> StampSpec {
        StampSpec {
            id: id.into(),
            asset: "stamps/luokuan.svg".into(),
            width_em: 1.2,
            height_em: 1.2,
            rotation_deg: 0.0,
            opacity: 0.9,
            color: Color::Vermilion,
            blend: StampBlend::Multiply,
            z: 1,
            anchor: StampAnchor::Page { page: 1, x, y },
            visible_in: vec!["keben".into()],
        }
    }

    #[test]
    fn sidecar_and_source_paths_pair() {
        let src = Path::new("/tmp/demo/heart.txt");
        assert_eq!(
            sidecar_path_for(src),
            PathBuf::from("/tmp/demo/heart.tenglu.json")
        );
        assert_eq!(
            source_path_for(Path::new("/tmp/demo/heart.tenglu.json")),
            PathBuf::from("/tmp/demo/heart.txt")
        );
    }

    #[test]
    fn save_load_round_trips_source_and_stamp_positions() {
        let dir = std::env::temp_dir().join(format!(
            "tenglu-doc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mine.txt");
        let source = "# 試篇\n\n色即是空。\n";
        let stamps = vec![stamp("a", 0.2, 0.3), stamp("b", 0.8, 0.7)];
        save_document(&path, source, &stamps, None).unwrap();

        assert!(dir.join("mine.tenglu.json").exists());
        let loaded = load_document(&path).unwrap();
        assert_eq!(loaded.source, source);
        assert_eq!(loaded.stamps.len(), 2);
        assert_eq!(loaded.stamps[0].id, "a");
        match &loaded.stamps[0].anchor {
            StampAnchor::Page { x, y, .. } => {
                assert!((*x - 0.2).abs() < 1e-4);
                assert!((*y - 0.3).abs() < 1e-4);
            }
            _ => panic!("expected page anchor"),
        }
        assert_eq!(loaded.title, "試篇");
        // 再改印章位置写回：侧车应更新 overlays，其它字段仍在
        let mut moved = loaded.stamps.clone();
        if let StampAnchor::Page { x, y, .. } = &mut moved[0].anchor {
            *x = 0.55;
            *y = 0.44;
        }
        save_document(
            &loaded.source_path,
            &loaded.source,
            &moved,
            loaded.sidecar_text.as_deref(),
        )
        .unwrap();
        let again = load_document(&path).unwrap();
        match &again.stamps[0].anchor {
            StampAnchor::Page { x, y, .. } => {
                assert!((*x - 0.55).abs() < 1e-4);
                assert!((*y - 0.44).abs() < 1e-4);
            }
            _ => panic!("expected page anchor"),
        }
        let sc = std::fs::read_to_string(dir.join("mine.tenglu.json")).unwrap();
        assert!(sc.contains("\"tenglu\": 1"));
        assert!(sc.contains("\"source\": \"mine.txt\""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn merge_keeps_non_overlay_fields_from_base_sidecar() {
        let base = r#"{
  "tenglu": 1,
  "source": "old.txt",
  "meta": { "title": "舊題" },
  "page": { "grid": { "columns": 9 } },
  "overlays": [
    { "id": "old", "kind": "stamp", "asset": "stamps/a.svg",
      "size_em": { "width": 1, "height": 1 },
      "anchor": { "type": "page", "page": 1, "origin": "frame", "x": 0.1, "y": 0.1 },
      "rotation_deg": 0, "opacity": 1, "blend": "multiply", "z": 1, "visible_in": [] }
  ]
}
"#;
        let out = sidecar_with_overlays(Some(base), "new.txt", "# 新\n", &[stamp("n", 0.5, 0.5)]);
        assert!(out.contains("\"page\""));
        assert!(out.contains("\"columns\": 9"));
        assert!(out.contains("\"source\": \"new.txt\""));
        assert!(out.contains("\"id\": \"n\""));
        assert!(!out.contains("\"id\": \"old\""));
        let back = parse_overlays(&out).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].id, "n");
    }

    #[test]
    fn title_from_hash_heading() {
        assert_eq!(title_from_source("# 心經\n正文"), Some("心經".into()));
        assert_eq!(title_from_source("## 篇题\n# 卷首\n"), Some("卷首".into()));
        assert_eq!(title_from_source("无篇名"), None);
    }
}
