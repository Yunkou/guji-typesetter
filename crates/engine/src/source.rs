//! 源文本契约的解析器。语法的权威说明在 `docs/format.md`。
//!
//! 原则：不写任何标记的现代文本就是合法源文本。标记只用来补充古籍特有的结构
//! （夹注、校改、批注、锚点），并且都用 ASCII 括号，不与现代标点冲突。
//!
//! 这里只做「解析」，不排版。夹注折行、批注避让等是后续阶段的事。

use std::fmt;

/// 一份解析后的源文本。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// `# 篇名`：卷首题。不进正文流，由版心/卷首使用。
    Heading(String),
    /// `## 篇题`：二级篇题（单独一行）。进正文流；古籍体例在题前画朱色 `◎`，现代本只是清爽的标题
    Subheading(String),
    /// 正文段落。空行分段，段内换行不算数。
    Paragraph(Vec<Inline>),
    /// `> 落款`：落款行。不算正文，是印章语义锚点的常见落脚处。
    Colophon(Vec<Inline>),
}

/// 批注的位置类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    /// 侧批：正文列旁的小字
    Side,
    /// 眉批：天头
    Head,
    /// 脚注：地脚
    Foot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    /// `{{小字}}`：双行夹注
    Jiazhu(String),
    /// `[原>改]`：校改。`original` 为空表示增补，`revised` 为空表示删除。
    Revision {
        original: String,
        revised: String,
    },
    /// `{侧:批语}` `{眉3:批语}` `{脚:释文}`：锚在紧邻其前的 `span` 个正文字上
    Note {
        kind: NoteKind,
        span: usize,
        text: String,
    },
    /// `{锚:名}`：不占位的命名锚点，供印章等语义锚点引用
    Anchor(String),
}

/// 取正文时，校改处用哪一边。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionView {
    /// 底本原字（校改前）
    Original,
    /// 校改后（净本）
    Revised,
}

impl Document {
    /// 正文：只含 `Paragraph` 里的文字与校改，不含篇名、落款、夹注、批注。
    pub fn body_text(&self, view: RevisionView) -> String {
        let mut out = String::new();
        for block in &self.blocks {
            let Block::Paragraph(inlines) = block else {
                continue;
            };
            for inline in inlines {
                match inline {
                    Inline::Text(text) => out.push_str(text),
                    Inline::Revision { original, revised } => out.push_str(match view {
                        RevisionView::Original => original,
                        RevisionView::Revised => revised,
                    }),
                    _ => {}
                }
            }
        }
        out
    }

    /// 文档里所有行内节点，按出现顺序（不含篇名）。
    pub fn inlines(&self) -> impl Iterator<Item = &Inline> {
        self.blocks.iter().flat_map(|block| match block {
            Block::Paragraph(inlines) | Block::Colophon(inlines) => inlines.as_slice(),
            Block::Heading(_) | Block::Subheading(_) => &[],
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// 出错段落的起始行（从 1 起）
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "第 {} 行：{}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// 源文本里的一段 UTF-8 字节区间 `[start, end)`，相对传给 [`parse_with_spans`] 的原文（含 BOM）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// 字节偏移 `offset` 是否落在区间里（`start <= offset < end`）。
    pub fn contains(&self, offset: usize) -> bool {
        self.start <= offset && offset < self.end
    }
}

/// 与 [`Document`] 平行的源文本位置：`blocks[i]` 对应 `doc.blocks[i]`。
///
/// 不改 `Document` / `Inline` 本身，原有调用方和相等比较都不受影响。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DocumentSpans {
    pub blocks: Vec<BlockSpans>,
}

/// 一个块的源文本位置。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BlockSpans {
    /// 整块（篇名行、落款行或整段）
    pub span: Span,
    /// `Heading`：篇名里每个字
    pub chars: Vec<Span>,
    /// `Paragraph` / `Colophon`：与 `inlines` 一一对应
    pub inlines: Vec<InlineSpans>,
}

/// 一个行内节点的源文本位置。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InlineSpans {
    /// 整个节点（含标记括号）
    pub span: Span,
    /// 节点主文字里每个字：`Text` 的字、夹注小字、批语、锚名；`Revision` 是原字一侧
    pub chars: Vec<Span>,
    /// `Revision` 改字一侧的每个字；其余节点为空
    pub revised: Vec<Span>,
}

/// 源文本里的一个字与它的字节区间（转义字符含反斜杠）。
type SChar = (char, Span);

fn text_of(chars: &[SChar]) -> String {
    chars.iter().map(|c| c.0).collect()
}

fn spans_of(chars: &[SChar]) -> Vec<Span> {
    chars.iter().map(|c| c.1).collect()
}

fn cover(chars: &[SChar]) -> Span {
    match (chars.first(), chars.last()) {
        (Some(a), Some(b)) => Span::new(a.1.start, b.1.end),
        _ => Span::default(),
    }
}

fn trim(chars: &[SChar]) -> &[SChar] {
    let start = chars
        .iter()
        .position(|c| !c.0.is_whitespace())
        .unwrap_or(chars.len());
    let end = chars
        .iter()
        .rposition(|c| !c.0.is_whitespace())
        .map_or(start, |i| i + 1);
    &chars[start..end.max(start)]
}

fn trim_end(chars: &[SChar]) -> &[SChar] {
    let end = chars
        .iter()
        .rposition(|c| !c.0.is_whitespace())
        .map_or(0, |i| i + 1);
    &chars[..end]
}

pub fn parse(source: &str) -> Result<Document, ParseError> {
    parse_with_spans(source).map(|(doc, _)| doc)
}

/// 同 [`parse`]，另外返回每个块、每个行内节点、每个字在源文本里的字节区间。
pub fn parse_with_spans(source: &str) -> Result<(Document, DocumentSpans), ParseError> {
    let base = if source.starts_with('\u{feff}') { 3 } else { 0 };
    let body = &source[base..];
    let mut blocks = Vec::new();
    let mut spans = Vec::new();
    let mut pending: Vec<SChar> = Vec::new();
    let mut pending_line = 0usize;

    let mut offset = base;
    for (index, piece) in body.split('\n').enumerate() {
        let line_start = offset;
        offset += piece.len() + 1;
        let line_no = index + 1;
        let raw = piece.strip_suffix('\r').unwrap_or(piece);
        let chars: Vec<SChar> = raw
            .char_indices()
            .map(|(i, c)| (c, Span::new(line_start + i, line_start + i + c.len_utf8())))
            .collect();
        let line = trim_end(&chars);
        if line.first().map(|c| c.0) == Some('%') {
            continue;
        }
        if trim(line).is_empty() {
            flush_paragraph(&mut blocks, &mut spans, &mut pending, pending_line)?;
            continue;
        }
        let starts = |prefix: &str| {
            line.len() >= prefix.chars().count()
                && text_of(&line[..prefix.chars().count()]) == prefix
        };
        if starts("## ") {
            flush_paragraph(&mut blocks, &mut spans, &mut pending, pending_line)?;
            let title = trim(&line[3..]);
            blocks.push(Block::Subheading(text_of(title)));
            spans.push(BlockSpans {
                span: cover(line),
                chars: spans_of(title),
                inlines: Vec::new(),
            });
            continue;
        }
        if starts("# ") {
            flush_paragraph(&mut blocks, &mut spans, &mut pending, pending_line)?;
            let title = trim(&line[2..]);
            blocks.push(Block::Heading(text_of(title)));
            spans.push(BlockSpans {
                span: cover(line),
                chars: spans_of(title),
                inlines: Vec::new(),
            });
            continue;
        }
        if starts("> ") {
            flush_paragraph(&mut blocks, &mut spans, &mut pending, pending_line)?;
            let (inlines, inline_spans) =
                parse_inlines(trim(&line[2..])).map_err(|message| ParseError {
                    line: line_no,
                    message,
                })?;
            blocks.push(Block::Colophon(inlines));
            spans.push(BlockSpans {
                span: cover(line),
                chars: Vec::new(),
                inlines: inline_spans,
            });
            continue;
        }
        if pending.is_empty() {
            pending_line = line_no;
        }
        pending.extend_from_slice(line);
    }
    flush_paragraph(&mut blocks, &mut spans, &mut pending, pending_line)?;
    Ok((Document { blocks }, DocumentSpans { blocks: spans }))
}

fn flush_paragraph(
    blocks: &mut Vec<Block>,
    spans: &mut Vec<BlockSpans>,
    pending: &mut Vec<SChar>,
    line: usize,
) -> Result<(), ParseError> {
    if pending.is_empty() {
        return Ok(());
    }
    let (inlines, inline_spans) =
        parse_inlines(pending).map_err(|message| ParseError { line, message })?;
    spans.push(BlockSpans {
        span: cover(pending),
        chars: Vec::new(),
        inlines: inline_spans,
    });
    pending.clear();
    blocks.push(Block::Paragraph(inlines));
    Ok(())
}

fn parse_inlines(chars: &[SChar]) -> Result<(Vec<Inline>, Vec<InlineSpans>), String> {
    let mut out = Vec::new();
    let mut out_spans = Vec::new();
    let mut buf: Vec<SChar> = Vec::new();
    let flush = |buf: &mut Vec<SChar>, out: &mut Vec<Inline>, out_spans: &mut Vec<InlineSpans>| {
        if !buf.is_empty() {
            out.push(Inline::Text(text_of(buf)));
            out_spans.push(InlineSpans {
                span: cover(buf),
                chars: spans_of(buf),
                revised: Vec::new(),
            });
            buf.clear();
        }
    };
    let mut i = 0;
    while i < chars.len() {
        match chars[i].0 {
            '\\' => {
                let next = chars.get(i + 1).ok_or("行尾的 `\\` 后面没有字符")?;
                buf.push((next.0, Span::new(chars[i].1.start, next.1.end)));
                i += 2;
            }
            '{' | '[' => {
                flush(&mut buf, &mut out, &mut out_spans);
                let (inline, inline_spans, next) = parse_marker(chars, i)?;
                out.push(inline);
                out_spans.push(inline_spans);
                i = next;
            }
            c @ ('}' | ']') => {
                return Err(format!("多余的 `{c}`；要当字面字符用，请写成 `\\{c}`"));
            }
            _ => {
                buf.push(chars[i]);
                i += 1;
            }
        }
    }
    flush(&mut buf, &mut out, &mut out_spans);
    Ok((out, out_spans))
}

/// `start` 指向 `{` 或 `[`。返回节点、它的位置与标记之后的下标。
fn parse_marker(chars: &[SChar], start: usize) -> Result<(Inline, InlineSpans, usize), String> {
    let whole = |next: usize| cover(&chars[start..next]);
    if chars[start].0 == '[' {
        let (raw, next) = read_until(chars, start + 1, &[']'])?;
        let (inline, original, revised) = parse_revision(&raw)?;
        return Ok((
            inline,
            InlineSpans {
                span: whole(next),
                chars: original,
                revised,
            },
            next,
        ));
    }
    if chars.get(start + 1).map(|c| c.0) == Some('{') {
        let (raw, next) = read_until(chars, start + 2, &['}', '}'])?;
        let text = unescape(&raw);
        if text_of(&text).trim().is_empty() {
            return Err("夹注 `{{}}` 是空的".to_owned());
        }
        return Ok((
            Inline::Jiazhu(text_of(&text)),
            InlineSpans {
                span: whole(next),
                chars: spans_of(&text),
                revised: Vec::new(),
            },
            next,
        ));
    }
    let (raw, next) = read_until(chars, start + 1, &['}'])?;
    let (inline, text) = parse_tag(&raw)?;
    Ok((
        inline,
        InlineSpans {
            span: whole(next),
            chars: text,
            revised: Vec::new(),
        },
        next,
    ))
}

/// 读到 `close` 为止，返回原样（仍带转义）的内容与 `close` 之后的下标。
fn read_until(chars: &[SChar], from: usize, close: &[char]) -> Result<(Vec<SChar>, usize), String> {
    let mut raw = Vec::new();
    let mut j = from;
    while j < chars.len() {
        if chars[j].0 == '\\' {
            raw.push(chars[j]);
            if let Some(&escaped) = chars.get(j + 1) {
                raw.push(escaped);
            }
            j += 2;
            continue;
        }
        if chars.len() - j >= close.len()
            && chars[j..j + close.len()]
                .iter()
                .zip(close)
                .all(|(a, b)| a.0 == *b)
        {
            return Ok((raw, j + close.len()));
        }
        raw.push(chars[j]);
        j += 1;
    }
    Err(format!(
        "标记没有闭合，缺少 `{}`",
        close.iter().collect::<String>()
    ))
}

/// 在未转义的位置上，按第一个出现的分隔符一分为二（两半仍带转义）。
fn split_unescaped(raw: &[SChar], delims: &[char]) -> Option<(Vec<SChar>, Vec<SChar>)> {
    let mut j = 0;
    while j < raw.len() {
        if raw[j].0 == '\\' {
            j += 2;
            continue;
        }
        if delims.contains(&raw[j].0) {
            return Some((raw[..j].to_vec(), raw[j + 1..].to_vec()));
        }
        j += 1;
    }
    None
}

/// 去掉转义；被转义的字的区间连同反斜杠。
fn unescape(raw: &[SChar]) -> Vec<SChar> {
    let mut out = Vec::new();
    let mut j = 0;
    while j < raw.len() {
        if raw[j].0 == '\\' {
            if let Some(next) = raw.get(j + 1) {
                out.push((next.0, Span::new(raw[j].1.start, next.1.end)));
            }
            j += 2;
        } else {
            out.push(raw[j]);
            j += 1;
        }
    }
    out
}

fn parse_tag(raw_chars: &[SChar]) -> Result<(Inline, Vec<Span>), String> {
    let raw = text_of(raw_chars);
    let (head, text) = split_unescaped(raw_chars, &[':', '：'])
        .ok_or_else(|| format!("标记 `{{{raw}}}` 缺少冒号，应写成 `{{侧:批语}}`"))?;
    let head = text_of(&head);
    let head = head.trim();
    let mut head_chars = head.chars();
    let tag = head_chars.next().ok_or("标记名为空")?;
    let digits: String = head_chars.collect();
    let span = if digits.is_empty() {
        None
    } else {
        let n: usize = digits
            .parse()
            .map_err(|_| format!("`{head}` 里的锚点字数不是正整数"))?;
        if n == 0 {
            return Err(format!("`{head}` 的锚点字数必须 ≥ 1"));
        }
        Some(n)
    };
    let unescaped = unescape(&text);
    let body = trim(&unescaped);
    let text = text_of(body);
    if text.is_empty() {
        return Err(format!("标记 `{head}` 的内容是空的"));
    }
    let char_spans = spans_of(body);
    let note = |kind| Inline::Note {
        kind,
        span: span.unwrap_or(1),
        text: text.clone(),
    };
    let inline = match tag {
        '侧' | '側' => note(NoteKind::Side),
        '眉' => note(NoteKind::Head),
        '脚' | '腳' => note(NoteKind::Foot),
        '锚' | '錨' => {
            if span.is_some() {
                return Err("锚点不带字数，应写成 `{锚:名}`".to_owned());
            }
            Inline::Anchor(text)
        }
        other => return Err(format!("未知标记 `{other}`，可用：侧 眉 脚 锚")),
    };
    Ok((inline, char_spans))
}

type RevisionParts = (Inline, Vec<Span>, Vec<Span>);

fn parse_revision(raw: &[SChar]) -> Result<RevisionParts, String> {
    let (original, revised) = split_unescaped(raw, &['>'])
        .ok_or_else(|| format!("改字标记 `[{}]` 缺少 `>`，应写成 `[原>改]`", text_of(raw)))?;
    let (original, revised) = (unescape(&original), unescape(&revised));
    if original.is_empty() && revised.is_empty() {
        return Err("改字标记 `[>]` 两侧都是空的".to_owned());
    }
    Ok((
        Inline::Revision {
            original: text_of(&original),
            revised: text_of(&revised),
        },
        spans_of(&original),
        spans_of(&revised),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inlines(source: &str) -> Vec<Inline> {
        match parse(source).unwrap().blocks.into_iter().next().unwrap() {
            Block::Paragraph(inlines) | Block::Colophon(inlines) => inlines,
            other => panic!("不是段落：{other:?}"),
        }
    }

    #[test]
    fn plain_modern_text_is_valid_source() {
        assert_eq!(
            inlines("观自在菩萨，行深般若波罗蜜多时。"),
            vec![Inline::Text("观自在菩萨，行深般若波罗蜜多时。".to_owned())]
        );
    }

    #[test]
    fn jiazhu_is_double_braces() {
        assert_eq!(
            inlines("菩薩{{即觀世音}}，"),
            vec![
                Inline::Text("菩薩".to_owned()),
                Inline::Jiazhu("即觀世音".to_owned()),
                Inline::Text("，".to_owned()),
            ]
        );
    }

    #[test]
    fn revision_keeps_both_sides() {
        assert_eq!(
            inlines("心無[挂>罣]礙"),
            vec![
                Inline::Text("心無".to_owned()),
                Inline::Revision {
                    original: "挂".to_owned(),
                    revised: "罣".to_owned()
                },
                Inline::Text("礙".to_owned()),
            ]
        );
    }

    #[test]
    fn revision_can_insert_or_delete() {
        assert_eq!(
            inlines("[>度][衍>]"),
            vec![
                Inline::Revision {
                    original: String::new(),
                    revised: "度".to_owned()
                },
                Inline::Revision {
                    original: "衍".to_owned(),
                    revised: String::new()
                },
            ]
        );
    }

    #[test]
    fn notes_default_to_one_char_and_take_a_span() {
        assert_eq!(
            inlines("空{侧:一}色{眉4:二}相{脚:三}"),
            vec![
                Inline::Text("空".to_owned()),
                Inline::Note {
                    kind: NoteKind::Side,
                    span: 1,
                    text: "一".to_owned()
                },
                Inline::Text("色".to_owned()),
                Inline::Note {
                    kind: NoteKind::Head,
                    span: 4,
                    text: "二".to_owned()
                },
                Inline::Text("相".to_owned()),
                Inline::Note {
                    kind: NoteKind::Foot,
                    span: 1,
                    text: "三".to_owned()
                },
            ]
        );
    }

    #[test]
    fn note_accepts_fullwidth_colon_and_traditional_tag() {
        assert_eq!(
            inlines("{側：批}"),
            vec![Inline::Note {
                kind: NoteKind::Side,
                span: 1,
                text: "批".to_owned()
            }]
        );
    }

    #[test]
    fn anchor_is_named_and_takes_no_span() {
        assert_eq!(
            inlines("敬書{锚:落款}"),
            vec![
                Inline::Text("敬書".to_owned()),
                Inline::Anchor("落款".to_owned())
            ]
        );
        assert!(parse("{锚2:落款}").is_err());
    }

    #[test]
    fn headings_comments_paragraphs_and_colophon() {
        let doc = parse("% 注释\n# 心經\n\n天地\n玄黄\n\n宇宙\n> 敬書\n").unwrap();
        assert_eq!(doc.blocks.len(), 4);
        assert_eq!(doc.blocks[0], Block::Heading("心經".to_owned()));
        // 段内换行直接接上
        assert_eq!(
            doc.blocks[1],
            Block::Paragraph(vec![Inline::Text("天地玄黄".to_owned())])
        );
        assert_eq!(
            doc.blocks[3],
            Block::Colophon(vec![Inline::Text("敬書".to_owned())])
        );
    }

    #[test]
    fn double_hash_is_a_subheading_and_does_not_swallow_the_single_hash() {
        let doc = parse("# 卷一\n## 三家分晉\n天地\n\n##不是篇題\n> 卷一終\n").unwrap();
        assert_eq!(doc.blocks[0], Block::Heading("卷一".to_owned()));
        assert_eq!(doc.blocks[1], Block::Subheading("三家分晉".to_owned()));
        // `##` 后没有空格：不是标记，当正文；标题不进 `body_text`
        assert_eq!(doc.body_text(RevisionView::Revised), "天地##不是篇題");
        assert_eq!(doc.blocks.len(), 5);
        assert!(matches!(doc.blocks[4], Block::Colophon(_)));
        let (_, spans) = parse_with_spans("## 篇\n").unwrap();
        assert_eq!(spans.blocks[0].chars.len(), 1);
    }

    #[test]
    fn backslash_escapes_markers() {
        assert_eq!(
            inlines(r"甲\{乙\}丙\[丁\]\\"),
            vec![Inline::Text(r"甲{乙}丙[丁]\".to_owned())]
        );
        // 批语里要写 `}` 就转义
        assert_eq!(
            inlines(r"{侧:含\}号}"),
            vec![Inline::Note {
                kind: NoteKind::Side,
                span: 1,
                text: "含}号".to_owned()
            }]
        );
        // 改字里要写 `>` 就转义
        assert_eq!(
            inlines(r"[a\>b>c]"),
            vec![Inline::Revision {
                original: "a>b".to_owned(),
                revised: "c".to_owned()
            }]
        );
    }

    #[test]
    fn body_text_follows_the_revision_view() {
        let doc = parse("# 题\n\n[>度]一切{侧:批}苦[厄>厄]{{夹}}。\n> 落款").unwrap();
        assert_eq!(doc.body_text(RevisionView::Revised), "度一切苦厄。");
        assert_eq!(doc.body_text(RevisionView::Original), "一切苦厄。");
    }

    #[test]
    fn errors_name_the_paragraph_line() {
        let err = parse("天地\n\n玄黄\n宇{宙").unwrap_err();
        assert_eq!(err.line, 3);
        assert!(err.message.contains("没有闭合"), "{}", err.message);

        for bad in [
            "{涂:x}",       // 未知标记
            "{侧3}",        // 缺冒号
            "{侧:}",        // 空批语
            "{侧0:x}",      // 字数为 0
            "{{}}",         // 空夹注
            "[甲乙]",       // 缺 >
            "[>]",          // 两侧皆空
            "多余}",        // 孤立的闭括号
            "末尾反斜杠\\", // 反斜杠后无字符
        ] {
            assert!(parse(bad).is_err(), "应当报错：{bad}");
        }
    }

    fn slice(source: &str, span: Span) -> &str {
        &source[span.start..span.end]
    }

    #[test]
    fn spans_point_back_into_the_source() {
        let src = "# 題目\n\n菩薩{{即觀}}心無[挂>罣]礙{侧2:批\\}語}\n續行[>度]\n> 落款{锚:印}";
        let (doc, spans) = parse_with_spans(src).unwrap();
        assert_eq!(doc, parse(src).unwrap());
        assert_eq!(spans.blocks.len(), doc.blocks.len());
        let heading: Vec<&str> = spans.blocks[0]
            .chars
            .iter()
            .map(|s| slice(src, *s))
            .collect();
        assert_eq!(heading, ["題", "目"]);
        let para = &spans.blocks[1].inlines;
        let Block::Paragraph(inlines) = &doc.blocks[1] else {
            panic!()
        };
        assert_eq!(para.len(), inlines.len());
        // 正文：每个字一段
        assert_eq!(slice(src, para[0].chars[1]), "薩");
        // 夹注：小字与整个标记
        assert_eq!(slice(src, para[1].span), "{{即觀}}");
        assert_eq!(slice(src, para[1].chars[0]), "即");
        // 改字：原字与改字分开
        assert_eq!(slice(src, para[3].chars[0]), "挂");
        assert_eq!(slice(src, para[3].revised[0]), "罣");
        // 批注：转义字带上反斜杠
        assert_eq!(slice(src, para[5].span), "{侧2:批\\}語}");
        let note: Vec<&str> = para[5].chars.iter().map(|s| slice(src, *s)).collect();
        assert_eq!(note, ["批", "\\}", "語"]);
        // 段内换行接排，位置仍指向第二行
        assert_eq!(slice(src, para[6].chars[0]), "續");
        assert!(para[7].chars.is_empty());
        assert_eq!(slice(src, para[7].revised[0]), "度");
        // 落款与锚点
        let colophon = &spans.blocks[2].inlines;
        assert_eq!(slice(src, colophon[0].chars[0]), "落");
        assert_eq!(slice(src, colophon[1].span), "{锚:印}");
    }

    #[test]
    fn spans_count_bom_and_crlf() {
        let src = "\u{feff}甲\r\n乙{侧: 丙 }";
        let (_, spans) = parse_with_spans(src).unwrap();
        let p = &spans.blocks[0].inlines;
        assert_eq!(slice(src, p[0].chars[0]), "甲");
        assert_eq!(slice(src, p[0].chars[1]), "乙");
        assert_eq!(p[1].chars.len(), 1);
        assert_eq!(slice(src, p[1].chars[0]), "丙");
        assert!(Span::new(3, 6).contains(3) && !Span::new(3, 6).contains(6));
    }
}
