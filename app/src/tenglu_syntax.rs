//! 誊录源文本语法高亮：注册 `tenglu` / `tenglu-rich` 语言与行级高亮器。
//!
//! 颜色沿用 NSH 内置 token（暗色编辑器下偏克制）：
//! - Comment：`%` 注释、批注正文、专名两侧 `_`
//! - Title：`#` / `##` 篇题正文
//! - Keyword：行首标记、`{{ }}` `[ ]` `{ }` 括号与校改箭头、批注标签
//! - String：双行夹注正文
//! - Deletion / Number：校改原字 / 改字
//! - Attr：专名、落款 `>`
//! - Built：书名号 `《》`

use std::ops::Range;
use std::time::Duration;

use nsh_base::editor::{
    EditorHighlighter, EditorLanguage, EditorText, EditorTextEdit, EditorToken, EditorTokens,
    register_highlighter, register_language,
};

/// 源码模式语言名（`editor().language(...)`）。
pub const LANG_SOURCE: &str = "tenglu";
/// 富文本投影模式语言名。
pub const LANG_RICH: &str = "tenglu-rich";

static TENGLU: EditorLanguage = EditorLanguage::new("tenglu")
    .aliases(&["tenglu", "誊录"])
    .extensions(&["txt"])
    .line_comment("%")
    .auto_close(&[])
    .tab_size(2);

static TENGLU_RICH: EditorLanguage = EditorLanguage::new("tenglu-rich")
    .aliases(&["tenglu-rich"])
    .auto_close(&[])
    .tab_size(2);

/// 在引擎里注册誊录语言与高亮器。须在挂载 Editor 之前调用（App 根组件开头即可）。
pub fn register() {
    register_language(&TENGLU);
    register_language(&TENGLU_RICH);
    register_highlighter(LANG_SOURCE, || Box::new(TengluHighlighter::default()));
    register_highlighter(LANG_RICH, || Box::new(RichHighlighter::default()));
}

#[derive(Default)]
struct TengluHighlighter {
    dirty: usize,
}

#[derive(Default)]
struct RichHighlighter {
    dirty: usize,
}

impl EditorHighlighter for TengluHighlighter {
    fn edited(&mut self, edit: &EditorTextEdit) {
        self.dirty = self.dirty.min(edit.first_line);
    }

    fn highlight(
        &mut self,
        text: &EditorText,
        last_line: usize,
        _budget: Duration,
        tokens: &mut EditorTokens,
    ) -> bool {
        highlight_lines(
            text,
            last_line,
            &mut self.dirty,
            tokens,
            highlight_source_line,
        )
    }

    fn frontier(&self) -> usize {
        self.dirty
    }
}

impl EditorHighlighter for RichHighlighter {
    fn edited(&mut self, edit: &EditorTextEdit) {
        self.dirty = self.dirty.min(edit.first_line);
    }

    fn highlight(
        &mut self,
        text: &EditorText,
        last_line: usize,
        _budget: Duration,
        tokens: &mut EditorTokens,
    ) -> bool {
        highlight_lines(
            text,
            last_line,
            &mut self.dirty,
            tokens,
            highlight_rich_line,
        )
    }

    fn frontier(&self) -> usize {
        self.dirty
    }
}

type LineTokens = Vec<(Range<usize>, EditorToken)>;

fn highlight_lines(
    text: &EditorText,
    last_line: usize,
    dirty: &mut usize,
    tokens: &mut EditorTokens,
    paint: fn(&str) -> LineTokens,
) -> bool {
    let mut line = String::new();
    let mut offset = 0usize;
    let mut index = 0usize;
    loop {
        let newline = text.read_line(offset, &mut line);
        if index >= *dirty && index <= last_line {
            tokens.line(index, paint(&line));
            *dirty = index + 1;
        }
        if !newline {
            *dirty = usize::MAX;
            return true;
        }
        if index >= last_line {
            return *dirty > last_line;
        }
        offset += line.len();
        index += 1;
    }
}

/// 源码行高亮（供单测直接调用）。
pub fn highlight_source_line(line: &str) -> LineTokens {
    let trimmed_start = line.len() - line.trim_start().len();
    let body = &line[trimmed_start..];
    if body.starts_with('%') {
        return vec![(0..line.len(), EditorToken::Comment)];
    }
    if let Some(rest) = body.strip_prefix("## ") {
        let mark_end = trimmed_start + 3;
        let mut out = vec![(trimmed_start..mark_end, EditorToken::Keyword)];
        if !rest.is_empty() {
            out.push((mark_end..line.len(), EditorToken::Title));
        }
        return out;
    }
    if let Some(rest) = body.strip_prefix('#') {
        // `# 篇名`：`#` 后应有空格；没有空格则不当篇题
        if rest.starts_with(' ') {
            let mark_end = trimmed_start + 2;
            let mut out = vec![(trimmed_start..mark_end, EditorToken::Keyword)];
            if mark_end < line.len() {
                out.push((mark_end..line.len(), EditorToken::Title));
            }
            return out;
        }
    }
    if let Some(rest) = body.strip_prefix("> ") {
        let mark_end = trimmed_start + 2;
        let mut out = vec![(trimmed_start..mark_end, EditorToken::Attr)];
        if !rest.is_empty() {
            out.extend(scan_inline(line, mark_end));
        }
        return out;
    }
    scan_inline(line, 0)
}

/// 富文本投影行高亮：把语义残留符（◎〔〕※†⟦⟧→【题】【尾】）轻轻上色。
pub fn highlight_rich_line(line: &str) -> LineTokens {
    let mut out = Vec::new();
    if line.starts_with("【题】") || line.starts_with("【尾】") {
        let end = "【题】".len();
        out.push((0..end, EditorToken::Keyword));
        if end < line.len() {
            out.push((end..line.len(), EditorToken::Title));
        }
        return out;
    }
    if let Some(rest) = line.strip_prefix('◎') {
        let end = '◎'.len_utf8();
        out.push((0..end, EditorToken::Keyword));
        let mut i = end;
        if rest.starts_with(' ') {
            i += 1;
        }
        if i < line.len() {
            out.push((i..line.len(), EditorToken::Title));
        }
        return out;
    }
    let mut i = 0usize;
    while i < line.len() {
        let ch = line[i..].chars().next().unwrap();
        let n = ch.len_utf8();
        match ch {
            '〔' => {
                if let Some(close) = find_char(line, i + n, '〕') {
                    out.push((i..close + '〕'.len_utf8(), EditorToken::String));
                    i = close + '〕'.len_utf8();
                    continue;
                }
            }
            '⟦' => {
                if let Some(close) = find_char(line, i + n, '⟧') {
                    paint_revision_display(&mut out, line, i, close + '⟧'.len_utf8());
                    i = close + '⟧'.len_utf8();
                    continue;
                }
            }
            '※' | '†' => {
                out.push((i..i + n, EditorToken::Keyword));
                let rest = i + n;
                if rest < line.len() {
                    out.push((rest..line.len(), EditorToken::Comment));
                }
                return out;
            }
            '《' => {
                if let Some(close) = find_char(line, i + n, '》') {
                    out.push((i..close + '》'.len_utf8(), EditorToken::Built));
                    i = close + '》'.len_utf8();
                    continue;
                }
            }
            _ => {}
        }
        i += n;
    }
    out
}

fn paint_revision_display(
    out: &mut Vec<(Range<usize>, EditorToken)>,
    line: &str,
    start: usize,
    end: usize,
) {
    out.push((start..start + '⟦'.len_utf8(), EditorToken::Keyword));
    let inner = start + '⟦'.len_utf8()..end - '⟧'.len_utf8();
    if let Some(arrow) = line[inner.clone()].find('→') {
        let a = inner.start + arrow;
        if a > inner.start {
            out.push((inner.start..a, EditorToken::Deletion));
        }
        out.push((a..a + '→'.len_utf8(), EditorToken::Keyword));
        let after = a + '→'.len_utf8();
        if after < inner.end {
            out.push((after..inner.end, EditorToken::Number));
        }
    } else {
        out.push((inner, EditorToken::Number));
    }
    out.push((end - '⟧'.len_utf8()..end, EditorToken::Keyword));
}

#[allow(clippy::collapsible_if)]
fn scan_inline(line: &str, from: usize) -> LineTokens {
    let mut out = Vec::new();
    let mut i = from;
    while i < line.len() {
        let ch = line[i..].chars().next().unwrap();
        let n = ch.len_utf8();
        if ch == '\\' {
            i += n;
            if i < line.len() {
                i += line[i..].chars().next().unwrap().len_utf8();
            }
            continue;
        }
        if ch == '{' && line[i..].starts_with("{{") {
            if let Some(end) = find_close_double(line, i + 2, '}') {
                out.push((i..end, EditorToken::String));
                i = end;
                continue;
            }
        }
        if ch == '[' {
            if let Some(end) = find_close_single(line, i + n, ']') {
                paint_revision_source(&mut out, line, i, end);
                i = end;
                continue;
            }
        }
        if ch == '{' {
            if let Some(end) = find_close_single(line, i + n, '}') {
                paint_tag(&mut out, line, i, end);
                i = end;
                continue;
            }
        }
        if ch == '_' {
            if let Some(end) = find_char(line, i + n, '_') {
                out.push((i..i + n, EditorToken::Comment));
                if end > i + n {
                    out.push((i + n..end, EditorToken::Attr));
                }
                out.push((end..end + '_'.len_utf8(), EditorToken::Comment));
                i = end + '_'.len_utf8();
                continue;
            }
        }
        if ch == '《' {
            if let Some(end) = find_char(line, i + n, '》') {
                out.push((i..end + '》'.len_utf8(), EditorToken::Built));
                i = end + '》'.len_utf8();
                continue;
            }
        }
        i += n;
    }
    out
}

fn paint_revision_source(
    out: &mut Vec<(Range<usize>, EditorToken)>,
    line: &str,
    start: usize,
    end: usize,
) {
    out.push((start..start + 1, EditorToken::Keyword));
    let inner = start + 1..end - 1;
    if let Some(arrow_at) = find_unescaped(line, inner.start, inner.end, '>') {
        if arrow_at > inner.start {
            out.push((inner.start..arrow_at, EditorToken::Deletion));
        }
        out.push((arrow_at..arrow_at + 1, EditorToken::Keyword));
        if arrow_at + 1 < inner.end {
            out.push((arrow_at + 1..inner.end, EditorToken::Number));
        }
    } else {
        out.push((inner, EditorToken::Number));
    }
    out.push((end - 1..end, EditorToken::Keyword));
}

fn paint_tag(out: &mut Vec<(Range<usize>, EditorToken)>, line: &str, start: usize, end: usize) {
    out.push((start..start + 1, EditorToken::Keyword));
    let inner = start + 1..end - 1;
    let colon = find_unescaped(line, inner.start, inner.end, ':')
        .or_else(|| find_unescaped(line, inner.start, inner.end, '：'));
    if let Some(c) = colon {
        let colon_len = line[c..].chars().next().unwrap().len_utf8();
        out.push((inner.start..c + colon_len, EditorToken::Keyword));
        let after = c + colon_len;
        if after < inner.end {
            out.push((after..inner.end, EditorToken::Comment));
        }
    } else {
        out.push((inner, EditorToken::Comment));
    }
    out.push((end - 1..end, EditorToken::Keyword));
}

fn find_char(s: &str, from: usize, target: char) -> Option<usize> {
    let mut i = from;
    while i < s.len() {
        let ch = s[i..].chars().next().unwrap();
        if ch == target {
            return Some(i);
        }
        i += ch.len_utf8();
    }
    None
}

fn find_close_single(s: &str, from: usize, close: char) -> Option<usize> {
    let mut i = from;
    while i < s.len() {
        let ch = s[i..].chars().next().unwrap();
        if ch == '\\' {
            i += ch.len_utf8();
            if i < s.len() {
                i += s[i..].chars().next().unwrap().len_utf8();
            }
            continue;
        }
        if ch == close {
            return Some(i + close.len_utf8());
        }
        i += ch.len_utf8();
    }
    None
}

fn find_close_double(s: &str, from: usize, close: char) -> Option<usize> {
    let mut i = from;
    while i + close.len_utf8() * 2 <= s.len() + close.len_utf8() {
        if i >= s.len() {
            break;
        }
        let ch = s[i..].chars().next().unwrap();
        if ch == '\\' {
            i += ch.len_utf8();
            if i < s.len() {
                i += s[i..].chars().next().unwrap().len_utf8();
            }
            continue;
        }
        if ch == close {
            let next = i + close.len_utf8();
            if s[next..].starts_with(close) {
                return Some(next + close.len_utf8());
            }
        }
        i += ch.len_utf8();
    }
    None
}

fn find_unescaped(s: &str, from: usize, to: usize, target: char) -> Option<usize> {
    let mut i = from;
    while i < to {
        let ch = s[i..].chars().next().unwrap();
        if ch == '\\' {
            i += ch.len_utf8();
            if i < to {
                i += s[i..].chars().next().unwrap().len_utf8();
            }
            continue;
        }
        if ch == target {
            return Some(i);
        }
        i += ch.len_utf8();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str) -> Vec<(String, EditorToken)> {
        highlight_source_line(line)
            .into_iter()
            .map(|(r, t)| (line[r].to_owned(), t))
            .collect()
    }

    #[test]
    fn colors_comments_headings_and_marks() {
        assert_eq!(kinds("% 注释")[0].1, EditorToken::Comment);
        let h = kinds("# 心經");
        assert_eq!(h[0], ("# ".into(), EditorToken::Keyword));
        assert_eq!(h[1], ("心經".into(), EditorToken::Title));
        let h2 = kinds("## 三家分晉");
        assert_eq!(h2[0].1, EditorToken::Keyword);
        assert_eq!(h2[1].1, EditorToken::Title);
        let row = kinds("菩薩{{即觀世音}}，心無[挂>罣]礙_林甫_《通鑑》");
        assert!(
            row.iter()
                .any(|(s, t)| s.contains("即觀世音") && *t == EditorToken::String)
        );
        assert!(
            row.iter()
                .any(|(s, t)| s == "挂" && *t == EditorToken::Deletion)
        );
        assert!(
            row.iter()
                .any(|(s, t)| s == "罣" && *t == EditorToken::Number)
        );
        assert!(
            row.iter()
                .any(|(s, t)| s == "林甫" && *t == EditorToken::Attr)
        );
        assert!(
            row.iter()
                .any(|(s, t)| s.contains("通鑑") && *t == EditorToken::Built)
        );
    }

    #[test]
    fn colors_notes() {
        let row = kinds("苦厄{眉5:此四句}。");
        assert!(row.iter().any(|(_, t)| *t == EditorToken::Comment));
        assert!(row.iter().any(|(_, t)| *t == EditorToken::Keyword));
    }
}
