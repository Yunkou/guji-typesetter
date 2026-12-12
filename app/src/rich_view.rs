//! 誊录「富文本」投影：把源码标记换成一套克制的细中文标点，配语义色显示；编辑后再写回同一份源文本。
//!
//! 投影约定（与源码可逆；符号只用 `「」`、`（）`、`・`，不加「题」「尾」「侧4」等文字标签）：
//! - `% 注释` / `{锚:名}`：不显示，写回时原样保留
//! - `# 题` / `## 题` / `> 落款` → `「题名」` / `「二级题名」` / `「落款」`，三者靠颜色区分；
//!   落款行隐藏 `> `，行内夹注、批注等仍按各自规则投影
//! - `{{夹注}}` → `（夹注正文）`，括号同色而略淡
//! - `[原>改]` → 原字紧跟改字，不加箭头和外框；原字 Deletion + line-through，改字 Number
//! - `{侧|眉|脚N:语}` → `・批注正文`，侧批、眉批、脚注靠颜色区分
//! - 批注写在被批文字之后、后随标点之前（`苦厄{眉5:…}。`）；投影按阅读顺序把这段后随标点
//!   挪到批注之前（`苦厄。・…`），否则批语末尾的 `。` 与后随的 `。` 会挤成 `。。`。
//!   源码顺序不变：这段标点与批注合成一段，写回时仍放回批注之后。
//! - `_专名_` → 专名本身（Attr）；`《书名》` 保持（Built）
//!
//! 限制：NSH 普通 Editor 不能改字号、不能做真正的行内富文本布局；样式仅限 token 色、
//! `line-through` 等 class。跨标记大改时写回可能把中间收成一段原文；复杂结构请回源码模式。
//! 双向定位经 [`RichView::source_offset_to_display`] / [`display_offset_to_source`] 映射。

use guji_engine::{NoteKind, parse};
use nsh_base::{EditorDecoration, EditorPosition, EditorRange, EditorToken};
use nsh_core::prelude::SharedString;

/// 一份源文本的富文本投影。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichView {
    /// 投影后的可编辑文本。
    pub display: String,
    pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    /// 源码里有、投影里没有（注释行、锚点、落款行的 `> `）。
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
    /// `「落款」` 两侧的 `「` / `」`（源码里没有对应字符，编码为空）。
    ColophonMark,
    /// 落款行里的普通正文（编码同 Verbatim，只是按落款色显示）。
    ColophonText,
    Jiazhu,
    /// `display` = 原字 ‖ 改字；`orig_chars` 为原字的字符数（用于着色与写回拆分）。
    Revision {
        orig_chars: usize,
    },
    Note {
        kind: NoteKind,
        span: usize,
    },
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
        encode_pieces(&self.pieces)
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
                    display,
                    source,
                    kind,
                } => {
                    let end = src + source.len();
                    if source_offset <= end {
                        let into = source_offset.saturating_sub(src);
                        return disp + map_within_piece(kind, source, display, into, true);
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
                    display,
                    source,
                    kind,
                } => {
                    let end = disp + display.len();
                    if display_offset <= end {
                        let into = display_offset.saturating_sub(disp);
                        return src + map_within_piece(kind, source, display, into, false);
                    }
                    disp = end;
                    src += source.len();
                }
            }
        }
        src
    }

    /// 按 pieces 生成 Editor 装饰：用 token / line-through 区分语义，不插入替代符号。
    pub fn decorations(&self) -> Vec<EditorDecoration> {
        let mut out = Vec::new();
        let mut offset = 0usize;
        for piece in &self.pieces {
            match piece {
                Piece::Hidden(_) => {}
                Piece::Shown { display, kind, .. } => {
                    if !display.is_empty() {
                        push_kind_decorations(&mut out, &self.display, offset, display, kind);
                    }
                    offset += display.len();
                }
            }
        }
        // 正文里的《书名》再补一层 Built（verbatim 段内）。
        paint_book_titles(&mut out, &self.display);
        out
    }
}

/// 把若干 pieces 编码回源文本；落款行按行补回隐藏的 `> `。
fn encode_pieces(pieces: &[Piece]) -> String {
    let mut out = String::new();
    // 刚写出换行（或尚在文首）：下一个落款记号若所在行还没有 `> `，先补上。
    let mut at_line_start = true;
    let mut line_has_marker = false;
    for piece in pieces {
        match piece {
            Piece::Hidden(h) => {
                out.push_str(h);
                if h == "> " && at_line_start {
                    line_has_marker = true;
                }
                if !h.is_empty() {
                    at_line_start = h.ends_with('\n');
                    if at_line_start {
                        line_has_marker = false;
                    }
                }
            }
            Piece::Shown {
                kind,
                display,
                source,
            } => {
                if *kind == ShownKind::ColophonMark && at_line_start && !line_has_marker {
                    out.push_str("> ");
                    line_has_marker = true;
                }
                let text = encode_shown(kind, display, source);
                if !text.is_empty() {
                    at_line_start = text.ends_with('\n');
                    if at_line_start {
                        line_has_marker = false;
                    }
                }
                out.push_str(&text);
            }
        }
    }
    out
}

fn encode_shown(kind: &ShownKind, display: &str, _source: &str) -> String {
    match kind {
        ShownKind::Verbatim | ShownKind::ColophonText => display.to_owned(),
        ShownKind::ColophonMark => display.replace([QUOTE_OPEN, QUOTE_CLOSE], ""),
        ShownKind::Heading => format!("# {}", strip_quotes(display)),
        ShownKind::Subheading => format!("## {}", strip_quotes(display)),
        ShownKind::Jiazhu => format!("{{{{{}}}}}", strip_parens(display)),
        ShownKind::Revision { orig_chars } => encode_revision(display, *orig_chars),
        ShownKind::Note { kind, span } => {
            // 投影挪到批注前的后随标点，写回时放回批注之后
            let (punct, note) = split_moved_punct(display);
            let text = note.strip_prefix(NOTE_MARK).unwrap_or(note);
            format!("{}{punct}", encode_note(text, *kind, *span))
        }
        ShownKind::ProperName => format!("_{display}_"),
    }
}

/// 题名两侧的细引号。
const QUOTE_OPEN: char = '「';
const QUOTE_CLOSE: char = '」';
/// 夹注两侧的细圆括号。
const PAREN_OPEN: char = '（';
const PAREN_CLOSE: char = '）';
/// 批注正文前的间隔号。
const NOTE_MARK: char = '・';

/// 去掉题名两侧仍在的 `「` / `」`（用户删掉一侧时另一侧照样去掉）。
fn strip_quotes(display: &str) -> &str {
    display
        .strip_prefix(QUOTE_OPEN)
        .unwrap_or(display)
        .strip_suffix(QUOTE_CLOSE)
        .unwrap_or_else(|| display.strip_prefix(QUOTE_OPEN).unwrap_or(display))
}

/// 去掉夹注两侧仍在的 `（` / `）`。
fn strip_parens(display: &str) -> &str {
    let s = display.strip_prefix(PAREN_OPEN).unwrap_or(display);
    s.strip_suffix(PAREN_CLOSE).unwrap_or(s)
}

fn encode_revision(display: &str, orig_chars: usize) -> String {
    let chars: Vec<char> = display.chars().collect();
    let split = orig_chars.min(chars.len());
    let a: String = chars[..split].iter().collect();
    let b: String = chars[split..].iter().collect();
    format!("[{a}>{b}]")
}

fn encode_note(text: &str, kind: NoteKind, span: usize) -> String {
    let tag = note_tag(kind);
    if span <= 1 {
        format!("{{{tag}:{text}}}")
    } else {
        format!("{{{tag}{span}:{text}}}")
    }
}

fn note_tag(kind: NoteKind) -> &'static str {
    match kind {
        NoteKind::Side => "侧",
        NoteKind::Head => "眉",
        NoteKind::Foot => "脚",
    }
}

/// 正文标点：源码里批注之后、属于正文句子的标点。
fn is_body_punct(c: char) -> bool {
    matches!(
        c,
        '。' | '，' | '、' | '；' | '：' | '！' | '？' | '」' | '』' | '）' | '》' | '〉' | '】'
    )
}

/// 拆开批注投影 `后随标点・批注正文`：返回 (挪到前面的后随标点, `・批注正文`)。
/// 没有挪动时前者为空。用户删掉 `・` 时整段按批注正文处理。
fn split_moved_punct(display: &str) -> (&str, &str) {
    if display.starts_with(NOTE_MARK) {
        return ("", display);
    }
    if let Some(pos) = display.find(NOTE_MARK) {
        let prefix = &display[..pos];
        if !prefix.is_empty() && prefix.chars().all(is_body_punct) {
            return (prefix, &display[pos..]);
        }
    }
    ("", display)
}

/// 从 `from` 起连续的正文标点的结束字节位置。
fn body_punct_run_end(s: &str, from: usize) -> usize {
    let mut i = from;
    while i < s.len() {
        let c = s[i..].chars().next().unwrap();
        if !is_body_punct(c) {
            break;
        }
        i += c.len_utf8();
    }
    i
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

/// 段内偏移映射。批注若把后随标点挪到了前面，标点与批注各自映射，
/// 源码顺序仍是「批注 + 标点」。
fn map_within_piece(
    kind: &ShownKind,
    source: &str,
    display: &str,
    into: usize,
    from_source: bool,
) -> usize {
    let moved = if matches!(kind, ShownKind::Note { .. }) {
        split_moved_punct(display).0.len()
    } else {
        0
    };
    if moved == 0 || moved > source.len() {
        return if from_source {
            map_ratio(source, display, into)
        } else {
            map_ratio(display, source, into)
        };
    }
    let note_src_len = source.len() - moved;
    let note_disp = &display[moved..];
    let note_src = &source[..note_src_len];
    if from_source {
        // 边界（批注末尾 = 后随标点开头）归后随标点，它在投影里位于批注之前
        if into < note_src_len {
            moved + map_ratio(note_src, note_disp, into)
        } else {
            (into - note_src_len).min(moved)
        }
    } else if into < moved {
        note_src_len + into
    } else {
        map_ratio(note_disp, note_src, into - moved)
    }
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
            // 零宽插入贴在本段末尾时，让下一段认领（避免「正文|批注」边界插字吃进正文）
            if pre_bytes == b && suf_old == b && Some(&idx) != shown_idx.last() {
                a = b;
                continue;
            }
            let local_pre = pre_bytes - a;
            let local_suf = suf_old - a;
            let new_disp = format!(
                "{}{}{}",
                &display[..local_pre],
                mid_new,
                &display[local_suf..]
            );
            let mut out = pieces.to_vec();
            let new_kind = adjust_kind_after_edit(kind, display, &new_disp, local_pre, local_suf);
            let new_src = encode_shown(&new_kind, &new_disp, source);
            out[idx] = Piece::Shown {
                display: new_disp,
                source: new_src,
                kind: new_kind,
            };
            return Some(out);
        }
        a = b;
    }

    Some(vec![Piece::Shown {
        display: new_display.to_owned(),
        source: new_display.to_owned(),
        kind: ShownKind::Verbatim,
    }])
}

/// 段内编辑后尽量保住校改原/改分界；其余 kind 原样克隆。
fn adjust_kind_after_edit(
    kind: &ShownKind,
    old_disp: &str,
    new_disp: &str,
    local_pre: usize,
    local_suf: usize,
) -> ShownKind {
    match kind {
        ShownKind::Revision { orig_chars } => {
            let old_orig_bytes = char_boundary(old_disp, *orig_chars);
            let new_orig_chars = if local_suf <= old_orig_bytes {
                // 编辑落在原字段内（或原字被整体替换到 suf 之前）
                new_disp
                    .chars()
                    .count()
                    .saturating_sub(old_disp[local_suf..].chars().count())
            } else if local_pre >= old_orig_bytes {
                // 编辑只动改字段
                *orig_chars
            } else {
                // 跨越原/改边界：按新文本前缀尽量贴近旧原字
                (*orig_chars).min(new_disp.chars().count())
            };
            ShownKind::Revision {
                orig_chars: new_orig_chars,
            }
        }
        other => other.clone(),
    }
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
                format!("{QUOTE_OPEN}{rest}{QUOTE_CLOSE}"),
                format!("## {rest}"),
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
                format!("{QUOTE_OPEN}{rest}{QUOTE_CLOSE}"),
                format!("# {rest}"),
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
            // 落款：隐藏 `> `，正文两侧加 `「」`，行内按落款色投影（可含夹注/批注等）
            pieces.push(Piece::Hidden("> ".to_owned()));
            push_shown(
                &mut pieces,
                &mut display,
                QUOTE_OPEN.to_string(),
                String::new(),
                ShownKind::ColophonMark,
            );
            push_inline_line(&mut pieces, &mut display, rest, true)?;
            push_shown(
                &mut pieces,
                &mut display,
                QUOTE_CLOSE.to_string(),
                String::new(),
                ShownKind::ColophonMark,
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

        push_inline_line(&mut pieces, &mut display, core, false)?;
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
fn push_inline_line(
    pieces: &mut Vec<Piece>,
    display: &mut String,
    line: &str,
    colophon: bool,
) -> Option<()> {
    let plain = if colophon {
        ShownKind::ColophonText
    } else {
        ShownKind::Verbatim
    };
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
                plain.clone(),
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
                format!("{PAREN_OPEN}{inner}{PAREN_CLOSE}"),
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
                format!("{a}{b}"),
                raw.to_owned(),
                ShownKind::Revision {
                    orig_chars: a.chars().count(),
                },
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
            // 后随正文标点挪到批注之前显示；与批注合成一段，源码里仍在批注之后
            let punct_end = body_punct_run_end(line, end);
            let punct = &line[end..punct_end];
            push_shown(
                pieces,
                display,
                format!("{punct}{NOTE_MARK}{text}"),
                line[i..punct_end].to_owned(),
                ShownKind::Note { kind, span },
            );
            i = punct_end;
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
            plain.clone(),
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

fn offset_to_pos(text: &str, offset: usize) -> EditorPosition {
    let offset = offset.min(text.len());
    let mut line = 0u32;
    let mut col = 0u32;
    let mut i = 0usize;
    while i < offset {
        let ch = text[i..].chars().next().unwrap();
        let n = ch.len_utf8();
        if i + n > offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += ch.len_utf16() as u32;
        }
        i += n;
    }
    EditorPosition::new(line, col)
}

fn deco_range(text: &str, start: usize, end: usize) -> EditorRange {
    EditorRange::new(offset_to_pos(text, start), offset_to_pos(text, end))
}

fn push_deco(
    out: &mut Vec<EditorDecoration>,
    text: &str,
    start: usize,
    end: usize,
    token: Option<EditorToken>,
    class: Option<&str>,
) {
    if start >= end {
        return;
    }
    let mut deco = EditorDecoration::default();
    deco.range = deco_range(text, start, end);
    deco.class = class.map(|c| SharedString::from(c.to_owned()));
    deco.token = token;
    out.push(deco);
}

/// 符号比正文略淡。
const FAINT: &str = "opacity-55";
/// 二级篇题：暖金，与篇题的蓝色分开。
const SUBHEADING_CLASS: &str = "text-[#e2c07a]";
/// 卷尾落款：青灰斜体，与篇题、二级篇题分开。
const COLOPHON_CLASS: &str = "italic text-[#9fc3bd]";

fn push_kind_decorations(
    out: &mut Vec<EditorDecoration>,
    text: &str,
    offset: usize,
    display: &str,
    kind: &ShownKind,
) {
    let end = offset + display.len();
    match kind {
        ShownKind::Verbatim => {}
        ShownKind::Heading => {
            push_quoted(out, text, offset, display, Some(EditorToken::Title), None)
        }
        ShownKind::Subheading => push_quoted(
            out,
            text,
            offset,
            display,
            Some(EditorToken::Title),
            Some(SUBHEADING_CLASS),
        ),
        ShownKind::ColophonMark | ShownKind::ColophonText => push_deco(
            out,
            text,
            offset,
            end,
            None,
            Some(&format!("{COLOPHON_CLASS}{}", faint_if_mark(kind))),
        ),
        ShownKind::Jiazhu => {
            let open = PAREN_OPEN.len_utf8();
            let close = PAREN_CLOSE.len_utf8();
            let has_open = display.starts_with(PAREN_OPEN);
            let has_close = display.len() >= open + close && display.ends_with(PAREN_CLOSE)
                || !has_open && display.ends_with(PAREN_CLOSE);
            let inner_start = if has_open { offset + open } else { offset };
            let inner_end = if has_close { end - close } else { end };
            if has_open {
                push_deco(
                    out,
                    text,
                    offset,
                    offset + open,
                    Some(EditorToken::String),
                    Some(FAINT),
                );
            }
            push_deco(
                out,
                text,
                inner_start,
                inner_end,
                Some(EditorToken::String),
                None,
            );
            if has_close {
                push_deco(
                    out,
                    text,
                    inner_end,
                    end,
                    Some(EditorToken::String),
                    Some(FAINT),
                );
            }
        }
        ShownKind::Revision { orig_chars } => {
            let split = offset + char_boundary(display, *orig_chars);
            push_deco(
                out,
                text,
                offset,
                split,
                Some(EditorToken::Deletion),
                Some("line-through opacity-60"),
            );
            push_deco(out, text, split, end, Some(EditorToken::Number), None);
        }
        ShownKind::Note { kind, .. } => {
            let token = match kind {
                NoteKind::Head => EditorToken::Comment,
                NoteKind::Side => EditorToken::Attr,
                NoteKind::Foot => EditorToken::Keyword,
            };
            // 挪到前面的后随标点仍是正文，不着批注色
            let (punct, note) = split_moved_punct(display);
            let note_start = offset + punct.len();
            if note.starts_with(NOTE_MARK) {
                let mark_end = note_start + NOTE_MARK.len_utf8();
                push_deco(out, text, note_start, mark_end, Some(token), Some(FAINT));
                push_deco(out, text, mark_end, end, Some(token), None);
            } else {
                push_deco(out, text, note_start, end, Some(token), None);
            }
        }
        ShownKind::ProperName => {
            push_deco(out, text, offset, end, Some(EditorToken::Attr), None);
        }
    }
}

fn faint_if_mark(kind: &ShownKind) -> &'static str {
    if *kind == ShownKind::ColophonMark {
        " opacity-55"
    } else {
        ""
    }
}

/// `「题名」`：两侧引号略淡，题名与引号同色。
fn push_quoted(
    out: &mut Vec<EditorDecoration>,
    text: &str,
    offset: usize,
    display: &str,
    token: Option<EditorToken>,
    class: Option<&str>,
) {
    let end = offset + display.len();
    let open = QUOTE_OPEN.len_utf8();
    let close = QUOTE_CLOSE.len_utf8();
    let has_open = display.starts_with(QUOTE_OPEN);
    let has_close = display.ends_with(QUOTE_CLOSE) && display.len() >= open + close;
    let faint = |c: Option<&str>| match c {
        Some(c) => format!("{c} {FAINT}"),
        None => FAINT.to_owned(),
    };
    let inner_start = if has_open { offset + open } else { offset };
    let inner_end = if has_close { end - close } else { end };
    if has_open {
        push_deco(out, text, offset, inner_start, token, Some(&faint(class)));
    }
    push_deco(out, text, inner_start, inner_end, token, class);
    if has_close {
        push_deco(out, text, inner_end, end, token, Some(&faint(class)));
    }
}

fn paint_book_titles(out: &mut Vec<EditorDecoration>, text: &str) {
    let mut i = 0usize;
    while i < text.len() {
        let ch = text[i..].chars().next().unwrap();
        let n = ch.len_utf8();
        if ch == '《'
            && let Some(close) = find_char(text, i + n, '》')
        {
            let end = close + '》'.len_utf8();
            push_deco(out, text, i, end, Some(EditorToken::Built), None);
            i = end;
            continue;
        }
        i += n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xinjing_round_trip() {
        let src = include_str!("../../samples/xinjing.txt");
        let view = RichView::from_source(src);
        assert!(view.display.contains("般若波羅蜜多心經"));
        assert!(!view.display.contains("【题】"));
        assert!(view.display.contains("即觀世音菩薩"));
        assert!(!view.display.contains('〔'));
        assert!(!view.display.contains('⟧'));
        assert!(view.display.contains("此四句為全經總綱。"));
        assert!(!view.display.contains('※'));
        assert!(!view.display.contains('†'));
        assert!(!view.display.contains("【尾】"));
        assert!(view.display.contains("歲在丙午冬月，謄錄樣本敬書。"));
        assert!(!view.display.contains("% 誊录样例"));
        assert!(!view.display.contains("{锚:"));
        assert!(
            view.display.contains("挂罣")
                || view.display.contains("挂") && view.display.contains("罣")
        );
        let back = view.to_source();
        assert!(back.contains("% 誊录样例"));
        assert!(back.contains("{锚:落款}"));
        assert!(back.contains("{{即觀世音菩薩}}"));
        assert!(back.contains("[挂>罣]"));
        assert!(back.contains("{眉5:"));
        assert!(back.starts_with('%') || back.contains("\n# 般若"));
        assert!(parse(&back).is_ok());
        let _ = view.decorations();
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
        assert!(view.display.contains("三家分晉"));
        assert!(!view.display.contains('◎'));
        assert!(view.display.contains("林甫"));
        assert!(!view.display.contains("_林甫_"));
        let back = view.to_source();
        assert!(back.contains("## 三家分晉"));
        assert!(back.contains("_林甫_"));
    }

    #[test]
    fn revision_and_note_write_back() {
        let src = "心無[挂>罣]礙{眉5:總綱}。\n";
        let view = RichView::from_source(src);
        assert!(view.display.contains("挂罣"));
        assert!(!view.display.contains('⟦'));
        assert!(view.display.contains("總綱"));
        assert!(!view.display.contains('※'));
        let back = view.to_source();
        assert!(back.contains("[挂>罣]"));
        assert!(back.contains("{眉5:總綱}"));
        // 改夹在正文里的字
        let new_disp = view.display.replace("總綱", "全經總綱");
        let back2 = view.apply_display(&new_disp).expect("note edit");
        assert!(back2.contains("{眉5:全經總綱}"));
        assert!(parse(&back2).is_ok());
    }

    #[test]
    fn refined_symbols_in_display() {
        let src = "# 題\n{{夹}}[a>b]{侧2:批}_名_\n> 尾{锚:x}\n";
        let view = RichView::from_source(src);
        for bad in [
            "【题】",
            "【尾】",
            "〔",
            "〕",
            "⟦",
            "⟧",
            "→",
            "※",
            "†",
            "◎",
            "侧2",
        ] {
            assert!(
                !view.display.contains(bad),
                "display still has {bad:?}: {:?}",
                view.display
            );
        }
        assert_eq!(view.display, "「題」\n（夹）ab・批名\n「尾」\n");
        let back = view.to_source();
        assert_eq!(back, src);
    }

    #[test]
    fn edits_keep_markers_with_refined_symbols() {
        let src = include_str!("../../samples/xinjing.txt");
        let view = RichView::from_source(src);
        assert!(view.display.contains("「般若波羅蜜多心經」"));
        assert!(view.display.contains("（即觀世音菩薩）"));
        assert!(view.display.contains("・此四句為全經總綱。"));
        assert!(view.display.contains("「歲在丙午冬月，謄錄樣本敬書。」"));
        // 改夹注正文
        let back = view
            .apply_display(&view.display.replace("即觀世音菩薩", "即觀音菩薩"))
            .unwrap();
        assert!(back.contains("{{即觀音菩薩}}"));
        assert_eq!(back, src.replace("即觀世音菩薩", "即觀音菩薩"));
        // 改批注正文
        let back = view
            .apply_display(&view.display.replace("全經總綱", "全經之總綱"))
            .unwrap();
        assert!(back.contains("{眉5:此四句為全經之總綱。}"));
        // 改篇题
        let back = view
            .apply_display(&view.display.replace("「般若波羅蜜多心經」", "「心經」"))
            .unwrap();
        assert!(back.contains("# 心經\n"));
        // 改落款
        let back = view
            .apply_display(&view.display.replace("謄錄樣本敬書", "敬書"))
            .unwrap();
        assert!(back.contains("> 歲在丙午冬月，敬書。{锚:落款}"));
        assert!(parse(&back).is_ok());
        // 删掉夹注的一个括号，标记仍在
        let back = view
            .apply_display(&view.display.replace("（即觀世音菩薩）", "（即觀世音菩薩"))
            .unwrap();
        assert!(back.contains("{{即觀世音菩薩}}"));
    }

    #[test]
    fn xinjing_rich_projection_has_no_stray_double_period_after_head_note() {
        let src = include_str!("../../samples/xinjing.txt");
        // 源文本保留原样：眉批写在后随句号之前
        assert!(src.contains("{眉5:此四句為全經總綱。}。"));
        let view = RichView::from_source(src);
        assert!(!view.display.contains("。。"), "{:?}", view.display);
        assert!(!view.display.lines().any(|l| l.trim() == "。。"));
        // 后随标点按阅读顺序回到正文句子末尾，批注跟在其后
        assert!(view.display.contains("度一切苦厄。・此四句為全經總綱。"));
        assert!(
            view.display
                .contains("色即是空，・空有不二，即此句之意。空即是色")
        );
        assert!(
            view.display
                .contains("是諸法空相，・空相，謂諸法皆無自性之相。不生不滅")
        );
        // 不改动时写回与源文本逐字相同
        assert_eq!(view.to_source(), src);
        assert_eq!(view.apply_display(&view.display).as_deref(), Some(src));
    }

    #[test]
    fn edits_around_moved_note_punctuation_write_back_in_source_order() {
        let src = "一切苦厄{眉5:總綱。}。\n色即是空{侧4:注。}，空即是色。\n";
        let view = RichView::from_source(src);
        assert_eq!(
            view.display,
            "一切苦厄。・總綱。\n色即是空，・注。空即是色。\n"
        );
        assert_eq!(view.to_source(), src);
        // 改批注正文
        let back = view
            .apply_display(&view.display.replace("・總綱。", "・總綱也。"))
            .unwrap();
        assert_eq!(back, src.replace("{眉5:總綱。}", "{眉5:總綱也。}"));
        // 改挪到前面的后随标点：仍写回批注之后
        let back = view
            .apply_display(&view.display.replace("色即是空，・", "色即是空；・"))
            .unwrap();
        assert_eq!(back, src.replace("{侧4:注。}，", "{侧4:注。}；"));
        // 在后随标点前的正文里改字
        let back = view
            .apply_display(&view.display.replace("一切苦厄", "一切諸苦厄"))
            .unwrap();
        assert_eq!(back, src.replace("一切苦厄", "一切諸苦厄"));
        // 批注后没有标点：投影不变
        let plain = RichView::from_source("苦厄{眉:注}度\n");
        assert_eq!(plain.display, "苦厄・注度\n");
        assert_eq!(plain.to_source(), "苦厄{眉:注}度\n");
    }

    #[test]
    fn moved_note_punctuation_maps_offsets_both_ways() {
        let src = "苦厄{眉5:綱。}。后\n";
        let view = RichView::from_source(src);
        assert_eq!(view.display, "苦厄。・綱。后\n");
        let src_punct = src.find("}。").unwrap() + 1;
        let disp_punct = view.display.find("。").unwrap(); // 投影里挪到前面的 `。`
        assert_eq!(view.source_offset_to_display(src_punct), disp_punct);
        // 投影里 `。` 的开头同时也是前一段正文的末尾，取标点内部一点来回映射
        assert_eq!(view.display_offset_to_source(disp_punct + 1), src_punct + 1);
        assert_eq!(view.source_offset_to_display(src_punct + 1), disp_punct + 1);
        // 批注正文内部仍按原有比例映射，落在投影的批注段里（`・` 之后）
        let src_note = src.find('綱').unwrap();
        let note_disp_start = view.display.find(NOTE_MARK).unwrap();
        let mapped = view.source_offset_to_display(src_note);
        assert!(mapped > note_disp_start, "{mapped}");
        let back = view.display_offset_to_source(note_disp_start + NOTE_MARK.len_utf8());
        assert!(back >= "苦厄".len() && back < src_punct, "{back}");
    }

    #[test]
    fn subheading_quotes_write_back() {
        let src = "## 三家分晉\n\n初，_智宣子_。\n";
        let view = RichView::from_source(src);
        assert_eq!(view.display, "「三家分晉」\n\n初，智宣子。\n");
        let back = view
            .apply_display(&view.display.replace("三家分晉", "三家分晋"))
            .unwrap();
        assert_eq!(back, src.replace("三家分晉", "三家分晋"));
    }
}
