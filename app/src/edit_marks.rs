//! 左侧编辑工具栏：把选区 / 当前行变成誊录源文本标记。
//!
//! 一律改 UTF-8 源文本，再由 UI 刷新编辑器与预览；富文本模式由调用方先把
//! 展示坐标映射回源坐标。

/// 工具栏能施加的标记。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkOp {
    /// `# 篇题`（整行）
    Heading,
    /// `## 二级篇题`（整行）
    Subheading,
    /// `> 落款`（整行）
    Colophon,
    /// `% 注释`（整行）
    Comment,
    /// `{{夹注}}`
    Jiazhu,
    /// `[原>改]`；有选区时两侧都用选区文字，方便改一边
    Revision,
    /// `[>增]`
    Addition,
    /// `[删>]`
    Deletion,
    /// `{侧:…}` / `{侧N:…}`：插在选区之后；N 取选区正文字数（≥1 才写 N）
    SideNote,
    /// `{眉:…}` / `{眉N:…}`
    HeadNote,
    /// `{脚:…}` / `{脚N:…}`
    FootNote,
    /// `_专名_`
    ProperName,
    /// `《书名》`
    BookTitle,
}

/// 一次标记操作的结果：新的源文本，以及希望放回的光标字节区间（相对新文本）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkResult {
    pub source: String,
    pub caret_start: usize,
    pub caret_end: usize,
}

/// 在 `source` 的 `[start, end)`（UTF-8）上施加 `op`。
/// `start`/`end` 会夹到字符边界；`end < start` 时对调。
/// 没有选区（`start == end`）时，行内标记只插入分界符、光标落在中间，不插入占位词。
pub fn apply_mark(source: &str, start: usize, end: usize, op: MarkOp) -> MarkResult {
    let (start, end) = normalize_range(source, start, end);
    match op {
        MarkOp::Heading => prefix_line(source, start, end, "# "),
        MarkOp::Subheading => prefix_line(source, start, end, "## "),
        MarkOp::Colophon => prefix_line(source, start, end, "> "),
        MarkOp::Comment => prefix_line(source, start, end, "% "),
        MarkOp::Jiazhu => wrap_inline(source, start, end, "{{", "}}"),
        MarkOp::Revision => wrap_revision(source, start, end),
        MarkOp::Addition => wrap_inline(source, start, end, "[>", "]"),
        MarkOp::Deletion => wrap_inline(source, start, end, "[", ">]"),
        MarkOp::SideNote => insert_note(source, start, end, "侧"),
        MarkOp::HeadNote => insert_note(source, start, end, "眉"),
        MarkOp::FootNote => insert_note(source, start, end, "脚"),
        MarkOp::ProperName => wrap_inline(source, start, end, "_", "_"),
        MarkOp::BookTitle => wrap_inline(source, start, end, "《", "》"),
    }
}

fn normalize_range(source: &str, start: usize, end: usize) -> (usize, usize) {
    let mut a = start.min(source.len());
    let mut b = end.min(source.len());
    if b < a {
        std::mem::swap(&mut a, &mut b);
    }
    while a > 0 && !source.is_char_boundary(a) {
        a -= 1;
    }
    while b < source.len() && !source.is_char_boundary(b) {
        b += 1;
    }
    while b > 0 && !source.is_char_boundary(b) {
        b -= 1;
    }
    (a, b)
}

fn line_span(source: &str, start: usize, end: usize) -> (usize, usize) {
    let line_start = source[..start].rfind('\n').map_or(0, |i| i + 1);
    let after = if end > 0 && end <= source.len() && source.as_bytes()[end - 1] == b'\n' {
        end - 1
    } else {
        end
    };
    let line_end = source[after..]
        .find('\n')
        .map_or(source.len(), |i| after + i);
    (line_start, line_end)
}

fn strip_known_prefix(line: &str) -> &str {
    for p in ["## ", "# ", "> ", "% "] {
        if let Some(rest) = line.strip_prefix(p) {
            return rest;
        }
    }
    // 也认无空格的旧写法
    for p in ["##", "#", ">", "%"] {
        if let Some(rest) = line.strip_prefix(p) {
            return rest.strip_prefix(' ').unwrap_or(rest);
        }
    }
    line
}

fn prefix_line(source: &str, start: usize, end: usize, prefix: &str) -> MarkResult {
    let (ls, le) = line_span(source, start, end);
    let line = &source[ls..le];
    let core = strip_known_prefix(line);
    let new_line = format!("{prefix}{core}");
    let mut out = String::with_capacity(source.len() + prefix.len() + 2);
    out.push_str(&source[..ls]);
    out.push_str(&new_line);
    out.push_str(&source[le..]);
    let caret_start = ls + prefix.len();
    let caret_end = caret_start + core.len();
    MarkResult {
        source: out,
        caret_start,
        caret_end,
    }
}

fn wrap_inline(source: &str, start: usize, end: usize, open: &str, close: &str) -> MarkResult {
    // 无选区：只插分界符，不写占位词。光标若落在行首篇题 / 卷尾题前缀上，挪到前缀后，
    // 避免空白文稿点「专名」变成 `__# 未命名`，纸面上冒出字面 `#`。
    let (start, end) = bump_past_line_prefix(source, start, end);
    let inner = &source[start..end];
    let wrapped = format!("{open}{inner}{close}");
    let mut out = String::with_capacity(source.len() + open.len() + close.len());
    out.push_str(&source[..start]);
    out.push_str(&wrapped);
    out.push_str(&source[end..]);
    let caret_start = start + open.len();
    let caret_end = caret_start + inner.len();
    MarkResult {
        source: out,
        caret_start,
        caret_end,
    }
}

fn bump_past_line_prefix(source: &str, start: usize, end: usize) -> (usize, usize) {
    if start != end {
        return (start, end);
    }
    let line_start = source[..start].rfind('\n').map_or(0, |i| i + 1);
    let line_end = source[start..]
        .find('\n')
        .map_or(source.len(), |i| start + i);
    let line = &source[line_start..line_end];
    for prefix in ["## ", "# ", "> ", "% ", "##", "#", ">", "%"] {
        if let Some(rest) = line.strip_prefix(prefix) {
            let after = line_start + prefix.len();
            if start < after {
                return (after, after);
            }
            let _ = rest;
            break;
        }
    }
    (start, end)
}

fn wrap_revision(source: &str, start: usize, end: usize) -> MarkResult {
    if start == end {
        // 无选区：只插分界符 `[>]`，光标在 `>` 前
        let mut out = String::with_capacity(source.len() + 3);
        out.push_str(&source[..start]);
        out.push_str("[>]");
        out.push_str(&source[end..]);
        let caret = start + 1;
        return MarkResult {
            source: out,
            caret_start: caret,
            caret_end: caret,
        };
    }
    let inner = &source[start..end];
    // 两侧同文，方便用户改右侧
    let wrapped = format!("[{inner}>{inner}]");
    let mut out = String::with_capacity(source.len() + wrapped.len());
    out.push_str(&source[..start]);
    out.push_str(&wrapped);
    out.push_str(&source[end..]);
    let caret_start = start + 1 + inner.len() + 1; // 落在改字一侧开头
    let caret_end = caret_start + inner.len();
    MarkResult {
        source: out,
        caret_start,
        caret_end,
    }
}

fn body_char_count(s: &str) -> usize {
    s.chars()
        .filter(|c| !c.is_whitespace() && !"，。！？、；：「」『』《》（）【】".contains(*c))
        .count()
}

fn insert_note(source: &str, start: usize, end: usize, kind: &str) -> MarkResult {
    let selected = &source[start..end];
    let n = body_char_count(selected);
    let tag = if n >= 2 {
        format!("{{{kind}{n}:}}")
    } else {
        format!("{{{kind}:}}")
    };
    // 批注写在被批文字之后
    let insert_at = end;
    let mut out = String::with_capacity(source.len() + tag.len());
    out.push_str(&source[..insert_at]);
    out.push_str(&tag);
    out.push_str(&source[insert_at..]);
    // 光标落在冒号后、闭合前，方便直接打批语
    let caret = insert_at + tag.len() - 1;
    MarkResult {
        source: out,
        caret_start: caret,
        caret_end: caret,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_jiazhu_selection_and_empty_inserts_delimiters_only() {
        let r = apply_mark("菩薩行深", 0, 6, MarkOp::Jiazhu); // 菩薩 = 6 bytes
        assert_eq!(r.source, "{{菩薩}}行深");
        let empty = apply_mark("甲乙", 3, 3, MarkOp::Jiazhu);
        assert_eq!(empty.source, "甲{{}}乙");
        assert_eq!(empty.caret_start, 3 + "{{".len());
        assert_eq!(empty.caret_end, empty.caret_start);
    }

    #[test]
    fn no_selection_never_inserts_placeholder_words() {
        let cases = [
            (MarkOp::Jiazhu, "甲{{}}乙"),
            (MarkOp::Revision, "甲[>]乙"),
            (MarkOp::Addition, "甲[>]乙"),
            (MarkOp::Deletion, "甲[>]乙"),
            (MarkOp::ProperName, "甲__乙"),
            (MarkOp::BookTitle, "甲《》乙"),
        ];
        for (op, want) in cases {
            let r = apply_mark("甲乙", 3, 3, op);
            assert_eq!(r.source, want, "{op:?}");
            for word in ["小字", "专名", "书名", "增", "删", "原"] {
                assert!(!r.source.contains(word), "{op:?} 写入了占位词 {word}");
            }
        }
        // 批注本来就不带占位词
        assert_eq!(
            apply_mark("甲乙", 3, 3, MarkOp::SideNote).source,
            "甲{侧:}乙"
        );
    }

    #[test]
    fn revision_addition_deletion() {
        assert_eq!(
            apply_mark("心無挂礙", 6, 9, MarkOp::Revision).source,
            "心無[挂>挂]礙"
        );
        assert_eq!(
            apply_mark("心無礙", 6, 6, MarkOp::Addition).source,
            "心無[>]礙"
        );
        assert_eq!(
            apply_mark("心無挂礙", 6, 9, MarkOp::Deletion).source,
            "心無[挂>]礙"
        );
    }

    #[test]
    fn prefixes_heading_lines_and_replaces_old_prefix() {
        let r = apply_mark("般若心經\n正文", 0, 0, MarkOp::Heading);
        assert_eq!(r.source, "# 般若心經\n正文");
        let r2 = apply_mark("# 旧题\n", 0, 0, MarkOp::Subheading);
        assert_eq!(r2.source, "## 旧题\n");
        let r3 = apply_mark("## 旧题", 0, 0, MarkOp::Colophon);
        assert_eq!(r3.source, "> 旧题");
        let r4 = apply_mark("备注一行", 0, 0, MarkOp::Comment);
        assert_eq!(r4.source, "% 备注一行");
    }

    #[test]
    fn notes_go_after_selection_with_span() {
        let r = apply_mark("色即是空。", 0, 12, MarkOp::HeadNote); // 色即是空 = 4 chars, 12 bytes
        assert_eq!(r.source, "色即是空{眉4:}。");
        let r2 = apply_mark("空。", 0, 3, MarkOp::SideNote);
        assert_eq!(r2.source, "空{侧:}。");
        let r3 = apply_mark("苦厄", 0, 6, MarkOp::FootNote);
        assert_eq!(r3.source, "苦厄{脚2:}");
    }

    #[test]
    fn blank_proper_name_skips_heading_marker() {
        let src = "# 未命名

";
        let out = apply_mark(src, 0, 0, MarkOp::ProperName);
        assert!(
            out.source.starts_with("# "),
            "篇题标记必须留在行首：{}",
            out.source
        );
        assert!(
            !out.source.starts_with('_'),
            "专名分界符不能插到 # 前面：{}",
            out.source
        );
        assert!(out.source.contains("__"), "{}", out.source);
        assert!(out.caret_start > 0);
    }

    #[test]
    fn proper_name_and_book_title() {
        assert_eq!(
            apply_mark("林甫之为也", 0, 6, MarkOp::ProperName).source,
            "_林甫_之为也"
        );
        assert_eq!(
            apply_mark("通鑑本末", 0, 6, MarkOp::BookTitle).source,
            "《通鑑》本末"
        );
    }

    #[test]
    fn clamps_to_char_boundaries() {
        // 中 = 3 bytes；故意给半个字的偏移
        let r = apply_mark("中文", 1, 2, MarkOp::Jiazhu);
        assert!(r.source.contains("{{") && r.source.contains("}}"));
        assert!(r.source.is_char_boundary(r.caret_start));
        assert!(r.source.is_char_boundary(r.caret_end));
    }
}
