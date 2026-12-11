//! 誊录「富文本」投影：把源码标记收成可读形态，编辑后再写回同一份源文本。
//!
//! 投影约定（与源码可逆）：
//! - `% 注释` / `{锚:名}`：不显示，写回时原样保留
//! - `# 题` → `【题】题`；`## 题` → `◎ 题`；`> 落款` → `【尾】落款`
//! - `{{夹注}}` → `〔夹注〕`
//! - `[原>改]` → `⟦原→改⟧`（增补 `⟦→改⟧`，删除 `⟦原→⟧`）
//! - `{侧N:语}` / `{眉N:语}` → `※侧N:语`；`{脚N:语}` → `†脚N:语`
//! - `_专名_` → 专名本身；`《书名》` 保持
//!
//! 限制：跨标记大改或破坏可逆标记时，写回可能把中间收成一段原文；复杂结构请回源码模式。
//! 双向定位经 [`RichView::source_offset_to_display`] / [`display_offset_to_source`] 映射。

use guji_engine::{NoteKind, parse};

/// 一份源文本的富文本投影。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichView {
    /// 投影后的可编辑文本。
    pub display: String,
    pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    /// 源码里有、投影里没有（注释行、锚点）。
    Hidden(String),
    /// 投影可见。
    Shown {
        display: String,
        source: String,
        kind: ShownKind,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ShownKind {
    Verbatim,
    Heading,
    Subheading,
    Colophon,
    Jiazhu,
    Revision,
    Note { kind: NoteKind, span: usize },
    ProperName,
}

impl RichView {
    /// 从源文本构建投影。解析/扫描失败时退回整篇原样显示。
    pub fn from_source(source: &str) -> Self {
        match build(source) {
            Some(view) => view,
            None => RichView {
                display: source.to_owned(),
                pieces: vec![Piece::Shown {
                    display: source.to_owned(),
                    source: source.to_owned(),
                    kind: ShownKind::Verbatim,
                }],
            },
        }
    }

    /// 按 pieces 编码回源文本。
    pub fn to_source(&self) -> String {
        let mut out = String::new();
        for piece in &self.pieces {
            match piece {
                Piece::Hidden(s) => out.push_str(s),
                Piece::Shown {
                    kind,
                    display,
                    source,
                } => out.push_str(&encode_shown(kind, display, source)),
            }
        }
        out
    }

    /// 用户改了投影：写回源文本；失败返回 None。
    pub fn apply_display(&self, new_display: &str) -> Option<String> {
        if new_display == self.display {
            return Some(self.to_source());
        }
        let updated = sync_pieces(&self.pieces, &self.display, new_display)?;
        let view = RichView {
            display: updated
                .iter()
                .filter_map(|p| match p {
                    Piece::Shown { display, .. } => Some(display.as_str()),
                    Piece::Hidden(_) => None,
                })
                .collect::<String>(),
            pieces: updated,
        };
        // 以 pieces 编码为准（display 字段与拼接一致）
        let source = view.to_source();
        Some(source)
    }

    /// 源码字节偏移 → 投影字节偏移。
    pub fn source_offset_to_display(&self, source_offset: usize) -> usize {
        let mut src = 0usize;
        let mut disp = 0usize;
        for piece in &self.pieces {
            match piece {
                Piece::Hidden(s) => {
                    let end = src + s.len();
                    if source_offset <= end {
                        return disp;
                    }
                    src = end;
                }
                Piece::Shown {
                    display, source, ..
                } => {
                    let end = src + source.len();
                    if source_offset <= end {
                        let into = source_offset.saturating_sub(src);
                        return disp + map_ratio(source, display, into);
                    }
                    src = end;
                    disp += display.len();
                }
            }
        }
        disp
    }

    /// 投影字节偏移 → 源码字节偏移。
    pub fn display_offset_to_source(&self, display_offset: usize) -> usize {
        let mut src = 0usize;
        let mut disp = 0usize;
        for piece in &self.pieces {
            match piece {
                Piece::Hidden(s) => src += s.len(),
                Piece::Shown {
                    display, source, ..
                } => {
                    let end = disp + display.len();
                    if display_offset <= end {
                        let into = display_offset.saturating_sub(disp);
                        return src + map_ratio(display, source, into);
                    }
                    disp = end;
                    src += source.len();
                }
            }
        }
        src
    }
}

fn encode_shown(kind: &ShownKind, display: &str, source: &str) -> String {
    match kind {
        ShownKind::Verbatim => display.to_owned(),
        ShownKind::Heading => {
            let title = display.strip_prefix("【题】").unwrap_or(display);
            format!("# {title}")
        }
        ShownKind::Subheading => {
            let title = display
                .strip_prefix('◎')
                .map(str::trim_start)
                .unwrap_or(display);
            format!("## {title}")
        }
        ShownKind::Colophon => {
            let body = display.strip_prefix("【尾】").unwrap_or(display);
            let _ = source;
            format!("> {}", decode_inline_projection(body))
        }
        ShownKind::Jiazhu => {
            let inner = display
                .strip_prefix('〔')
                .and_then(|s| s.strip_suffix('〕'))
                .unwrap_or(display);
            format!("{{{{{inner}}}}}")
        }
        ShownKind::Revision => encode_revision_display(display),
        ShownKind::Note { kind, span } => encode_note_display(display, *kind, *span),
        ShownKind::ProperName => format!("_{display}_"),
    }
}

fn encode_revision_display(display: &str) -> String {
    let inner = display
        .strip_prefix('⟦')
        .and_then(|s| s.strip_suffix('⟧'))
        .unwrap_or(display);
    if let Some((a, b)) = inner.split_once('→') {
        format!("[{a}>{b}]")
    } else {
        format!("[{inner}]")
    }
}

fn encode_note_display(display: &str, kind: NoteKind, span: usize) -> String {
    let rest = display
        .strip_prefix('※')
        .or_else(|| display.strip_prefix('†'))
        .unwrap_or(display);
    if let Some((label, text)) = rest.split_once(':') {
        let (tag_kind, n) = parse_note_label(label).unwrap_or((kind, span));
        let tag = note_tag(tag_kind);
        if n <= 1 {
            format!("{{{tag}:{text}}}")
        } else {
            format!("{{{tag}{n}:{text}}}")
        }
    } else if span <= 1 {
        format!("{{{}:{rest}}}", note_tag(kind))
    } else {
        format!("{{{tag}{span}:{rest}}}", tag = note_tag(kind))
    }
}

fn note_tag(kind: NoteKind) -> &'static str {
    match kind {
        NoteKind::Side => "侧",
        NoteKind::Head => "眉",
        NoteKind::Foot => "脚",
    }
}

fn parse_note_label(label: &str) -> Option<(NoteKind, usize)> {
    let kind = if label.starts_with('侧') || label.starts_with('側') {
        NoteKind::Side
    } else if label.starts_with('眉') {
        NoteKind::Head
    } else if label.starts_with('脚') || label.starts_with('腳') {
        NoteKind::Foot
    } else {
        return None;
    };
    let rest: String = label.chars().skip(1).collect();
    let n = if rest.is_empty() {
        1
    } else {
        rest.parse().ok()?
    };
    Some((kind, n))
}

#[allow(clippy::collapsible_if)]
fn decode_inline_projection(body: &str) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    while i < body.len() {
        let ch = body[i..].chars().next().unwrap();
        let n = ch.len_utf8();
        if ch == '〔' {
            if let Some(end) = find_char(body, i + n, '〕') {
                out.push_str("{{");
                out.push_str(&body[i + n..end]);
                out.push_str("}}");
                i = end + '〕'.len_utf8();
                continue;
            }
        }
        if ch == '⟦' {
            if let Some(end) = find_char(body, i + n, '⟧') {
                out.push_str(&encode_revision_display(&body[i..end + '⟧'.len_utf8()]));
                i = end + '⟧'.len_utf8();
                continue;
            }
        }
        if ch == '※' || ch == '†' {
            let rest = &body[i..];
            // 批注投影吃到行末（落款行内通常只有一处）
            if let Some((kind, span)) = rest
                .get(n..)
                .and_then(|r| r.split_once(':'))
                .and_then(|(label, _)| parse_note_label(label))
            {
                out.push_str(&encode_note_display(rest, kind, span));
                break;
            }
        }
        out.push(ch);
        i += n;
    }
    out
}

fn map_ratio(from: &str, to: &str, into_from: usize) -> usize {
    if from == to {
        return into_from.min(to.len());
    }
    let fc = from.chars().count().max(1);
    let tc = to.chars().count();
    let nth = from[..into_from.min(from.len())].chars().count();
    to.char_indices()
        .nth((nth * tc) / fc)
        .map(|(i, _)| i)
        .unwrap_or(to.len())
}

fn sync_pieces(pieces: &[Piece], old_display: &str, new_display: &str) -> Option<Vec<Piece>> {
    let shown_idx: Vec<usize> = pieces
        .iter()
        .enumerate()
        .filter_map(|(i, p)| matches!(p, Piece::Shown { .. }).then_some(i))
        .collect();
    let old_parts: Vec<&str> = shown_idx
        .iter()
        .map(|&i| match &pieces[i] {
            Piece::Shown { display, .. } => display.as_str(),
            _ => "",
        })
        .collect();
    if old_parts.concat() != old_display {
        return Some(vec![Piece::Shown {
            display: new_display.to_owned(),
            source: new_display.to_owned(),
            kind: ShownKind::Verbatim,
        }]);
    }

    let (pre_chars, suf_chars) = common_affix_chars(old_display, new_display);
    let pre_bytes = char_boundary(old_display, pre_chars);
    let suf_old = old_display.len() - char_boundary_rev(old_display, suf_chars);
    let suf_new = new_display.len() - char_boundary_rev(new_display, suf_chars);
    if pre_bytes > suf_old {
        return None;
    }
    let mid_new = &new_display[char_boundary(new_display, pre_chars)..suf_new];

    // 段内编辑
    let mut a = 0usize;
    for &idx in &shown_idx {
        let Piece::Shown {
            display,
            source,
            kind,
        } = &pieces[idx]
        else {
            continue;
        };
        let b = a + display.len();
        if pre_bytes >= a && suf_old <= b {
            let local_pre = pre_bytes - a;
            let local_suf = suf_old - a;
            let new_disp = format!(
                "{}{}{}",
                &display[..local_pre],
                mid_new,
                &display[local_suf..]
            );
            let mut out = pieces.to_vec();
            let new_src = encode_shown(kind, &new_disp, source);
            out[idx] = Piece::Shown {
                display: new_disp,
                source: new_src,
                kind: kind.clone(),
            };
            return Some(out);
        }
        a = b;
    }

    // 跨段：中间收成 Verbatim
    Some(vec![Piece::Shown {
        display: new_display.to_owned(),
        source: new_display.to_owned(),
        kind: ShownKind::Verbatim,
    }])
}

fn common_affix_chars(a: &str, b: &str) -> (usize, usize) {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let mut pre = 0usize;
    while pre < ac.len() && pre < bc.len() && ac[pre] == bc[pre] {
        pre += 1;
    }
    let mut suf = 0usize;
    while suf + pre < ac.len()
        && suf + pre < bc.len()
        && ac[ac.len() - 1 - suf] == bc[bc.len() - 1 - suf]
    {
        suf += 1;
    }
    (pre, suf)
}

fn char_boundary(s: &str, chars: usize) -> usize {
    s.char_indices()
        .nth(chars)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

fn char_boundary_rev(s: &str, chars: usize) -> usize {
    if chars == 0 {
        return 0;
    }
    s.char_indices()
        .rev()
        .nth(chars - 1)
        .map(|(i, _)| s.len() - i)
        .unwrap_or(s.len())
}

fn build(source: &str) -> Option<RichView> {
    let mut pieces = Vec::new();
    let mut display = String::new();
    let mut offset = 0usize;

    for piece in source.split_inclusive('\n') {
        let line_end = offset + piece.len();
        let had_nl = piece.ends_with('\n');
        let core = piece.strip_suffix('\n').unwrap_or(piece);
        let trimmed = core.trim_end();

        if trimmed.is_empty() {
            push_shown(
                &mut pieces,
                &mut display,
                piece.to_owned(),
                piece.to_owned(),
                ShownKind::Verbatim,
            );
            offset = line_end;
            continue;
        }
        if trimmed.starts_with('%') {
            pieces.push(Piece::Hidden(piece.to_owned()));
            offset = line_end;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            push_shown(
                &mut pieces,
                &mut display,
                format!("◎ {rest}"),
                core.to_owned(),
                ShownKind::Subheading,
            );
            if had_nl {
                push_shown(
                    &mut pieces,
                    &mut display,
                    "\n".into(),
                    "\n".into(),
                    ShownKind::Verbatim,
                );
            }
            offset = line_end;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            push_shown(
                &mut pieces,
                &mut display,
                format!("【题】{rest}"),
                core.to_owned(),
                ShownKind::Heading,
            );
            if had_nl {
                push_shown(
                    &mut pieces,
                    &mut display,
                    "\n".into(),
                    "\n".into(),
                    ShownKind::Verbatim,
                );
            }
            offset = line_end;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("> ") {
            let mut line_pieces = Vec::new();
            let mut line_disp = String::new();
            push_inline_line(&mut line_pieces, &mut line_disp, rest)?;
            let mut shown_body = String::new();
            let mut trailing_hidden = Vec::new();
            for p in line_pieces {
                match p {
                    Piece::Shown { display: d, .. } => shown_body.push_str(&d),
                    Piece::Hidden(h) => trailing_hidden.push(h),
                }
            }
            let src_core = format!("> {}", decode_inline_projection(&shown_body));
            push_shown(
                &mut pieces,
                &mut display,
                format!("【尾】{shown_body}"),
                src_core,
                ShownKind::Colophon,
            );
            for h in trailing_hidden {
                pieces.push(Piece::Hidden(h));
            }
            if had_nl {
                push_shown(
                    &mut pieces,
                    &mut display,
                    "\n".into(),
                    "\n".into(),
                    ShownKind::Verbatim,
                );
            }
            offset = line_end;
            continue;
        }

        push_inline_line(&mut pieces, &mut display, core)?;
        if had_nl {
            push_shown(
                &mut pieces,
                &mut display,
                "\n".into(),
                "\n".into(),
                ShownKind::Verbatim,
            );
        }
        offset = line_end;
    }

    let view = RichView { display, pieces };
    // 写回须可被引擎解析
    parse(&view.to_source()).ok()?;
    Some(view)
}

fn push_shown(
    pieces: &mut Vec<Piece>,
    display: &mut String,
    disp: String,
    source: String,
    kind: ShownKind,
) {
    display.push_str(&disp);
    pieces.push(Piece::Shown {
        display: disp,
        source,
        kind,
    });
}

#[allow(clippy::collapsible_if)]
fn push_inline_line(pieces: &mut Vec<Piece>, display: &mut String, line: &str) -> Option<()> {
    let mut i = 0usize;
    while i < line.len() {
        let ch = line[i..].chars().next().unwrap();
        let n = ch.len_utf8();
        if ch == '\\' {
            let next = line[i + n..].chars().next()?;
            let taken = n + next.len_utf8();
            push_shown(
                pieces,
                display,
                next.to_string(),
                line[i..i + taken].to_owned(),
                ShownKind::Verbatim,
            );
            i += taken;
            continue;
        }
        if ch == '{' && line[i..].starts_with("{{") {
            let end = find_close_double(line, i + 2, '}')?;
            let raw = &line[i..end];
            let inner = raw.strip_prefix("{{")?.strip_suffix("}}")?;
            push_shown(
                pieces,
                display,
                format!("〔{inner}〕"),
                raw.to_owned(),
                ShownKind::Jiazhu,
            );
            i = end;
            continue;
        }
        if ch == '[' {
            let end = find_close_single(line, i + 1, ']')?;
            let raw = &line[i..end];
            let inner = raw.strip_prefix('[')?.strip_suffix(']')?;
            let (a, b) = inner.split_once('>')?;
            push_shown(
                pieces,
                display,
                format!("⟦{a}→{b}⟧"),
                raw.to_owned(),
                ShownKind::Revision,
            );
            i = end;
            continue;
        }
        if ch == '{' {
            let end = find_close_single(line, i + 1, '}')?;
            let raw = &line[i..end];
            let inner = raw.strip_prefix('{')?.strip_suffix('}')?;
            let (label, text) = inner.split_once(':').or_else(|| inner.split_once('：'))?;
            if label == "锚" || label == "錨" {
                pieces.push(Piece::Hidden(raw.to_owned()));
                i = end;
                continue;
            }
            let (kind, span) = parse_note_label(label)?;
            let mark = match kind {
                NoteKind::Foot => '†',
                _ => '※',
            };
            push_shown(
                pieces,
                display,
                format!("{mark}{label}:{text}"),
                raw.to_owned(),
                ShownKind::Note { kind, span },
            );
            i = end;
            continue;
        }
        if ch == '_' {
            if let Some(end) = find_char(line, i + n, '_') {
                let name = &line[i + n..end];
                push_shown(
                    pieces,
                    display,
                    name.to_owned(),
                    line[i..end + 1].to_owned(),
                    ShownKind::ProperName,
                );
                i = end + 1;
                continue;
            }
        }
        let mut j = i + n;
        while j < line.len() {
            let c = line[j..].chars().next().unwrap();
            if matches!(c, '\\' | '{' | '[' | '_') {
                break;
            }
            j += c.len_utf8();
        }
        let raw = &line[i..j];
        push_shown(
            pieces,
            display,
            raw.to_owned(),
            raw.to_owned(),
            ShownKind::Verbatim,
        );
        i = j;
    }
    Some(())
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
            let next = i + close.len_utf8();
            if s[next..].starts_with(close) {
                return Some(next + close.len_utf8());
            }
        }
        i += ch.len_utf8();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xinjing_round_trip() {
        let src = include_str!("../../samples/xinjing.txt");
        let view = RichView::from_source(src);
        assert!(view.display.contains("【题】般若波羅蜜多心經"));
        assert!(view.display.contains("〔即觀世音菩薩〕"));
        assert!(view.display.contains("※眉5:"));
        assert!(!view.display.contains("% 誊录样例"));
        assert!(!view.display.contains("{锚:"));
        let back = view.to_source();
        assert!(back.contains("% 誊录样例"));
        assert!(back.contains("{锚:落款}"));
        assert!(back.contains("{{即觀世音菩薩}}"));
        assert!(parse(&back).is_ok());
    }

    #[test]
    fn edit_plain_writes_back() {
        let src = "觀自在菩薩，行深。\n";
        let view = RichView::from_source(src);
        let new_disp = view.display.replace("觀自在菩薩", "觀自在大菩薩");
        let back = view.apply_display(&new_disp).expect("write back");
        assert!(back.contains("觀自在大菩薩"));
        assert!(parse(&back).is_ok());
    }

    #[test]
    fn subheading_and_proper_name() {
        let src = "## 三家分晉\n\n則_林甫_之爲也。\n";
        let view = RichView::from_source(src);
        assert!(view.display.contains("◎ 三家分晉"));
        assert!(view.display.contains("林甫"));
        assert!(!view.display.contains("_林甫_"));
        let back = view.to_source();
        assert!(back.contains("## 三家分晉"));
        assert!(back.contains("_林甫_"));
    }
}
