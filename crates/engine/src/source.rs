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
            Block::Heading(_) => &[],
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

pub fn parse(source: &str) -> Result<Document, ParseError> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut blocks = Vec::new();
    let mut pending = String::new();
    let mut pending_line = 0usize;

    for (index, raw) in source.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim_end();
        if line.starts_with('%') {
            continue;
        }
        if line.trim().is_empty() {
            flush_paragraph(&mut blocks, &mut pending, pending_line)?;
            continue;
        }
        if let Some(title) = line.strip_prefix("# ") {
            flush_paragraph(&mut blocks, &mut pending, pending_line)?;
            blocks.push(Block::Heading(title.trim().to_owned()));
            continue;
        }
        if let Some(rest) = line.strip_prefix("> ") {
            flush_paragraph(&mut blocks, &mut pending, pending_line)?;
            let inlines = parse_inlines(rest.trim()).map_err(|message| ParseError {
                line: line_no,
                message,
            })?;
            blocks.push(Block::Colophon(inlines));
            continue;
        }
        if pending.is_empty() {
            pending_line = line_no;
        }
        pending.push_str(line);
    }
    flush_paragraph(&mut blocks, &mut pending, pending_line)?;
    Ok(Document { blocks })
}

fn flush_paragraph(
    blocks: &mut Vec<Block>,
    pending: &mut String,
    line: usize,
) -> Result<(), ParseError> {
    if pending.is_empty() {
        return Ok(());
    }
    let inlines = parse_inlines(pending).map_err(|message| ParseError { line, message })?;
    pending.clear();
    blocks.push(Block::Paragraph(inlines));
    Ok(())
}

fn parse_inlines(text: &str) -> Result<Vec<Inline>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                let next = chars.get(i + 1).ok_or("行尾的 `\\` 后面没有字符")?;
                buf.push(*next);
                i += 2;
            }
            '{' | '[' => {
                if !buf.is_empty() {
                    out.push(Inline::Text(std::mem::take(&mut buf)));
                }
                let (inline, next) = parse_marker(&chars, i)?;
                out.push(inline);
                i = next;
            }
            c @ ('}' | ']') => {
                return Err(format!("多余的 `{c}`；要当字面字符用，请写成 `\\{c}`"));
            }
            c => {
                buf.push(c);
                i += 1;
            }
        }
    }
    if !buf.is_empty() {
        out.push(Inline::Text(buf));
    }
    Ok(out)
}

/// `start` 指向 `{` 或 `[`。返回节点与标记之后的下标。
fn parse_marker(chars: &[char], start: usize) -> Result<(Inline, usize), String> {
    if chars[start] == '[' {
        let (raw, next) = read_until(chars, start + 1, &[']'])?;
        return Ok((parse_revision(&raw)?, next));
    }
    if chars.get(start + 1) == Some(&'{') {
        let (raw, next) = read_until(chars, start + 2, &['}', '}'])?;
        let text = unescape(&raw);
        if text.trim().is_empty() {
            return Err("夹注 `{{}}` 是空的".to_owned());
        }
        return Ok((Inline::Jiazhu(text), next));
    }
    let (raw, next) = read_until(chars, start + 1, &['}'])?;
    Ok((parse_tag(&raw)?, next))
}

/// 读到 `close` 为止，返回原样（仍带转义）的内容与 `close` 之后的下标。
fn read_until(chars: &[char], from: usize, close: &[char]) -> Result<(String, usize), String> {
    let mut raw = String::new();
    let mut j = from;
    while j < chars.len() {
        if chars[j] == '\\' {
            raw.push('\\');
            if let Some(&escaped) = chars.get(j + 1) {
                raw.push(escaped);
            }
            j += 2;
            continue;
        }
        if chars[j..].starts_with(close) {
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
fn split_unescaped(raw: &str, delims: &[char]) -> Option<(String, String)> {
    let mut head = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            head.push(c);
            if let Some(next) = chars.next() {
                head.push(next);
            }
            continue;
        }
        if delims.contains(&c) {
            return Some((head, chars.collect()));
        }
        head.push(c);
    }
    None
}

fn unescape(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_tag(raw: &str) -> Result<Inline, String> {
    let (head, text) = split_unescaped(raw, &[':', '：'])
        .ok_or_else(|| format!("标记 `{{{raw}}}` 缺少冒号，应写成 `{{侧:批语}}`"))?;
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
    let text = unescape(&text).trim().to_owned();
    if text.is_empty() {
        return Err(format!("标记 `{head}` 的内容是空的"));
    }
    let note = |kind| Inline::Note {
        kind,
        span: span.unwrap_or(1),
        text: text.clone(),
    };
    match tag {
        '侧' | '側' => Ok(note(NoteKind::Side)),
        '眉' => Ok(note(NoteKind::Head)),
        '脚' | '腳' => Ok(note(NoteKind::Foot)),
        '锚' | '錨' => {
            if span.is_some() {
                return Err("锚点不带字数，应写成 `{锚:名}`".to_owned());
            }
            Ok(Inline::Anchor(text))
        }
        other => Err(format!("未知标记 `{other}`，可用：侧 眉 脚 锚")),
    }
}

fn parse_revision(raw: &str) -> Result<Inline, String> {
    let (original, revised) = split_unescaped(raw, &['>'])
        .ok_or_else(|| format!("改字标记 `[{raw}]` 缺少 `>`，应写成 `[原>改]`"))?;
    let (original, revised) = (unescape(&original), unescape(&revised));
    if original.is_empty() && revised.is_empty() {
        return Err("改字标记 `[>]` 两侧都是空的".to_owned());
    }
    Ok(Inline::Revision { original, revised })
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
}
