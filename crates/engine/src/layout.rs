//! 文档流排：直接排 [`Document`]（卷首题、署名、正文、落款），处理双行夹注、校改与标点禁则。
//!
//! 管线：`Document` → 词元（`Tok`）→ 按列填充（禁则 / 挤压 / 夹注折行）→ 按列号分叶 → `DisplayList`。
//!
//! 列内坐标以**字号（em）**为单位、原点在该列正文字格的右上角（x 向左增长），
//! 落页时再乘字号、平移到 `BookSpec` 的版框坐标。列内 y 是连续量：夹注占半格，
//! 现代标点挤压后占半格，所以正文字可以落在半格位置上。
//!
//! ## 规则
//!
//! - **句读去重**：同一锚字后连续出现多个句读，只保留一个标记；句（空心圈）压过读（实心点）。
//! - **标点挤压**（现代标点）：竖排时结束类标点（`。，、；：！？」』》）`…）墨迹在字格上半，
//!   开始类（`「『《（`…）墨迹在下半。相邻两个标点时，前一个结束类只占半格；
//!   开始类紧跟在标点之后时上提半格。于是 `，「` 合占 1em，`。」` 合占 1.5em（CLREQ 的标准值）。
//! - **避头**：结束类标点不得落在列首。列末只剩半格也照排（墨迹在上半，正好挤进去）；
//!   连半格都没有时，把前一个正文字连同其后的标点**拉到下一列**（推出）。
//!   推出会让本列变空时才退而**挂边**（排在末格之下的留白里）。
//! - **避尾**：开始类标点之后若放不下下一个字，就把它推到下一列列首。
//! - **双行夹注**：一列宽内分右、左两小行（先右后左），小字 0.46em、步进 0.5em。
//!   本列放得下时均分（右行 `⌈n/2⌉`、左行 `⌊n/2⌋`），正文从夹注占用的高度之后续排；
//!   放不下时先把本列剩余的两小行填满（右满再左），余下的流到下一列 / 下一半叶 / 下一叶，不丢字。
//! - **校改**：[`RevisionMode::Clean`] 排改后字（删除不占格）。[`RevisionMode::Annotated`]
//!   照排底本原字：替换在原字左上加朱点、改字以 0.45em 朱色小字写在原字右侧的界行上；
//!   删除在原字上加朱色删除线；增补不占格，在字缝的右界行上画朱色补字符号（小三角）并写朱色小字。
//! - **批注**（阶段 3）：侧批、眉批、脚注按 [`LayoutOptions::notes`] 开关绘制，规则见 [`crate::notes`]；
//!   不论画不画，批注锚字的位置都记进 [`DocumentLayout::notes`]。锚点（`Anchor`）只记位置，供阶段 4 的印章使用。

use crate::book::BookSpec;
use crate::grid::judou_mark;
use crate::notes::{self, INNER_GAP, MarginNote, NoteChar, NoteOptions, SideNote};
use crate::punct::{self, Class, PunctMode, PunctShape, classify, punct_shape};
use crate::source::{Block, Document, Inline, NoteKind};
use crate::{Color, DisplayList, Glyph, Item, Mark, Point, Polygon, Rect, Stroke};

const EPS: f32 = 1e-4;
/// 夹注小字字号（em）
pub const JIAZHU_SIZE: f32 = 0.46;
/// 夹注小行步进（em）：每个正文格高容两个小字
pub const JIAZHU_STEP: f32 = 0.5;
/// 校改旁注小字字号（em）
pub const SIDE_SIZE: f32 = 0.45;
/// 挤压后标点占的高度（em）
const HALF: f32 = 0.5;

/// 校改的呈现方式，对应侧车预设的 `revision: "revised" | "marked"`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RevisionMode {
    /// 净本：只排改后的字，删除不占格
    #[default]
    Clean,
    /// 校改显痕：照排底本原字，朱色记号 + 旁注改字
    Annotated,
}

/// 文档排版选项。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutOptions {
    pub punct: PunctMode,
    pub revision: RevisionMode,
    /// 每个正文段落另起一列。`false` 时段落接排（古籍刻本常见）
    pub paragraph_breaks: bool,
    /// 落款另起一列后低几格（续列同样缩进）
    pub colophon_indent: u32,
    /// 侧批 / 眉批 / 脚注画不画、怎么画。默认都不画
    pub notes: NoteOptions,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            punct: PunctMode::Normal,
            revision: RevisionMode::Clean,
            paragraph_breaks: true,
            colophon_indent: 4,
            notes: NoteOptions::hidden(),
        }
    }
}

impl LayoutOptions {
    pub fn new(punct: PunctMode) -> Self {
        Self {
            punct,
            ..Self::default()
        }
    }

    pub fn with_revision(mut self, revision: RevisionMode) -> Self {
        self.revision = revision;
        self
    }

    /// 段落接排，不另起列。
    pub fn run_on(mut self) -> Self {
        self.paragraph_breaks = false;
        self
    }

    /// 设置批注的开关与样式。
    pub fn with_notes(mut self, notes: NoteOptions) -> Self {
        self.notes = notes;
        self
    }

    pub fn with_colophon_indent(mut self, cells: u32) -> Self {
        self.colophon_indent = cells;
        self
    }
}

/// 命名锚点（`{锚:名}`）落在哪一页、哪一点（版框坐标，即下一个字的字格右上角）。
#[derive(Debug, Clone, PartialEq)]
pub struct AnchorSpot {
    pub name: String,
    pub page: usize,
    pub at: Point,
}

/// 一条批注锚定的正文字（页号 + 字格）。阶段 3 据此排侧批 / 眉批 / 脚注。
#[derive(Debug, Clone, PartialEq)]
pub struct NoteSpot {
    pub kind: NoteKind,
    pub text: String,
    pub targets: Vec<(usize, Rect)>,
}

/// 文档排版结果：每页显示列表 + 尚未绘制的锚点 / 批注位置。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocumentLayout {
    pub pages: Vec<DisplayList>,
    pub anchors: Vec<AnchorSpot>,
    pub notes: Vec<NoteSpot>,
}

/// 一个占位的正文单元（字或现代标点），列内坐标、相对单元顶边。
#[derive(Debug, Clone)]
struct Unit {
    items: Vec<Item>,
    advance: f32,
    lead: f32,
    shape: PunctShape,
    is_punct: bool,
    /// 正文字（非标点）的序号，批注据此找锚字
    glyph_id: Option<usize>,
}

#[derive(Debug, Clone)]
struct Small {
    ch: char,
    /// 句读：`Some(true)` 读、`Some(false)` 句
    mark: Option<bool>,
}

#[derive(Debug, Clone)]
enum Tok {
    Body(Unit),
    Mark(bool),
    Jiazhu(Vec<Small>),
    /// 校改显痕的增补：不占格，画在插入点
    Insert(Vec<Item>),
    Note {
        kind: NoteKind,
        text: String,
        ids: std::ops::Range<usize>,
    },
    Anchor(String),
}

enum Deco<'a> {
    None,
    Replaced(Option<&'a str>),
    Deleted,
}

struct Tokenizer {
    options: LayoutOptions,
    /// 右侧界行中线相对字格右缘的位置（em，负数在右）
    gap: f32,
    next_id: usize,
}

impl Tokenizer {
    fn text(&mut self, text: &str) -> Vec<Tok> {
        let mut toks = Vec::new();
        for ch in text.chars() {
            self.push_char(&mut toks, ch, &Deco::None);
        }
        compress(&mut toks);
        toks
    }

    fn inlines(&mut self, inlines: &[Inline]) -> Vec<Tok> {
        let mut toks = Vec::new();
        for inline in inlines {
            match inline {
                Inline::Text(text) => {
                    for ch in text.chars() {
                        self.push_char(&mut toks, ch, &Deco::None);
                    }
                }
                Inline::Jiazhu(text) => toks.push(Tok::Jiazhu(self.smalls(text))),
                Inline::Revision { original, revised } => match self.options.revision {
                    RevisionMode::Clean => {
                        for ch in revised.chars() {
                            self.push_char(&mut toks, ch, &Deco::None);
                        }
                    }
                    RevisionMode::Annotated if original.is_empty() => {
                        toks.push(Tok::Insert(self.insertion(revised)));
                    }
                    RevisionMode::Annotated if revised.is_empty() => {
                        for ch in original.chars() {
                            self.push_char(&mut toks, ch, &Deco::Deleted);
                        }
                    }
                    RevisionMode::Annotated => {
                        for (k, ch) in original.chars().enumerate() {
                            let side = (k == 0).then_some(revised.as_str());
                            self.push_char(&mut toks, ch, &Deco::Replaced(side));
                        }
                    }
                },
                Inline::Note { kind, span, text } => {
                    let end = self.next_id;
                    toks.push(Tok::Note {
                        kind: *kind,
                        text: text.clone(),
                        ids: end.saturating_sub(*span)..end,
                    });
                }
                Inline::Anchor(name) => toks.push(Tok::Anchor(name.clone())),
            }
        }
        compress(&mut toks);
        toks
    }

    fn push_char(&mut self, toks: &mut Vec<Tok>, ch: char, deco: &Deco) {
        let class = classify(ch);
        match (self.options.punct, class) {
            (PunctMode::Judou, Class::Ju | Class::Dou) => toks.push(Tok::Mark(class == Class::Dou)),
            (PunctMode::Judou | PunctMode::None, Class::Pair)
            | (PunctMode::None, Class::Ju | Class::Dou) => {}
            _ => {
                let is_punct = class != Class::Text;
                let glyph_id = (!is_punct).then(|| {
                    self.next_id += 1;
                    self.next_id - 1
                });
                let mut items = vec![Item::Glyph(Glyph::new(
                    punct::vertical_form(ch),
                    pt(0.0, 0.0),
                    1.0,
                ))];
                self.decorate(&mut items, deco);
                toks.push(Tok::Body(Unit {
                    items,
                    advance: 1.0,
                    lead: 0.0,
                    shape: punct_shape(ch),
                    is_punct,
                    glyph_id,
                }));
            }
        }
    }

    fn decorate(&self, items: &mut Vec<Item>, deco: &Deco) {
        match deco {
            Deco::None => {}
            Deco::Deleted => items.push(Item::Stroke(Stroke {
                from: pt(0.5, 0.06),
                to: pt(0.5, 0.94),
                width: 0.05,
                color: Color::Vermilion,
            })),
            Deco::Replaced(side) => {
                items.push(Item::Mark(Mark::new(pt(0.9, 0.1), 0.07, true)));
                if let Some(side) = side {
                    let n = side.chars().count() as f32;
                    let top = ((1.0 - n * SIDE_SIZE) / 2.0).max(0.0);
                    self.side_column(items, side, top);
                }
            }
        }
    }

    /// 右界行上的朱色小字，自 `top` 向下。
    fn side_column(&self, items: &mut Vec<Item>, text: &str, top: f32) {
        for (k, ch) in text.chars().enumerate() {
            items.push(Item::Glyph(Glyph {
                ch,
                origin: pt(self.gap - SIDE_SIZE / 2.0, top + k as f32 * SIDE_SIZE),
                size: SIDE_SIZE,
                color: Color::Vermilion,
            }));
        }
    }

    /// 增补：字缝处指向本列的朱色小三角 + 朱色小字。
    fn insertion(&self, text: &str) -> Vec<Item> {
        let g = self.gap;
        let mut items = vec![Item::Polygon(Polygon {
            points: vec![pt(g - 0.1, -0.09), pt(g - 0.1, 0.09), pt(g + 0.12, 0.0)],
            fill: Some(Color::Vermilion),
            stroke: None,
        })];
        self.side_column(&mut items, text, 0.1);
        items
    }

    fn smalls(&self, text: &str) -> Vec<Small> {
        let mut out: Vec<Small> = Vec::new();
        for ch in text.chars() {
            let class = classify(ch);
            match (self.options.punct, class) {
                (PunctMode::Normal, _) => out.push(Small {
                    ch: punct::vertical_form(ch),
                    mark: None,
                }),
                (_, Class::Text) => out.push(Small { ch, mark: None }),
                (PunctMode::Judou, Class::Ju | Class::Dou) => {
                    if let Some(last) = out.last_mut() {
                        last.mark = merge_mark(last.mark, class == Class::Dou);
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// 同一锚字上的句读合并：句压过读。
fn merge_mark(old: Option<bool>, filled: bool) -> Option<bool> {
    match old {
        None => Some(filled),
        Some(true) if !filled => Some(false),
        keep => keep,
    }
}

/// 相邻标点挤压：前一个结束类只占半格；开始类紧跟标点时上提半格。
fn compress(toks: &mut [Tok]) {
    let mut prev: Option<usize> = None;
    for i in 0..toks.len() {
        let cur = match &toks[i] {
            Tok::Body(unit) => (unit.is_punct, unit.shape),
            Tok::Jiazhu(_) | Tok::Insert(_) => {
                prev = None;
                continue;
            }
            _ => continue,
        };
        let before = prev.and_then(|p| match &toks[p] {
            Tok::Body(unit) if unit.is_punct => Some((p, unit.shape)),
            _ => None,
        });
        prev = Some(i);
        let (Some((p, shape)), true) = (before, cur.0) else {
            continue;
        };
        if let (PunctShape::Closing, Tok::Body(unit)) = (shape, &mut toks[p]) {
            unit.advance = HALF;
        }
        if let (PunctShape::Opening, Tok::Body(unit)) = (cur.1, &mut toks[i]) {
            unit.lead = -HALF;
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct AnchorGlyph {
    col: usize,
    origin: Point,
    size: f32,
    key: usize,
}

/// 按列填充。产出 `(列号, 列内 em 坐标的 Item)`。
struct Placer {
    cap: f32,
    col: usize,
    y: f32,
    indent: f32,
    used: bool,
    prev_punct: bool,
    line: Vec<(usize, Unit)>,
    out: Vec<(usize, Item)>,
    glyphs: Vec<Option<(usize, f32)>>,
    last_glyph: Option<AnchorGlyph>,
    keys: usize,
    last_mark: Option<(usize, usize, bool)>,
    anchors: Vec<(String, usize, f32)>,
    notes: Vec<(NoteKind, String, std::ops::Range<usize>)>,
}

impl Placer {
    fn new(cap: f32) -> Self {
        Self {
            cap,
            col: 0,
            y: 0.0,
            indent: 0.0,
            used: false,
            prev_punct: false,
            line: Vec::new(),
            out: Vec::new(),
            glyphs: Vec::new(),
            last_glyph: None,
            keys: 0,
            last_mark: None,
            anchors: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn next_column(&mut self) {
        self.col += 1;
        self.y = self.indent;
        self.used = false;
        self.prev_punct = false;
        self.line.clear();
    }

    /// 新块：已用的列就换列，否则就地从缩进处开始。
    fn start_block(&mut self, indent: f32) {
        self.indent = indent;
        if self.used {
            self.next_column();
        } else {
            self.y = indent;
            self.prev_punct = false;
            self.line.clear();
        }
    }

    fn run(&mut self, toks: &[Tok]) {
        for (i, tok) in toks.iter().enumerate() {
            match tok {
                Tok::Body(unit) => {
                    let next = toks[i + 1..].iter().find_map(|t| match t {
                        Tok::Body(_) => Some(1.0),
                        Tok::Jiazhu(_) => Some(JIAZHU_STEP),
                        _ => None,
                    });
                    self.body(unit.clone(), next);
                }
                Tok::Mark(filled) => self.mark(*filled),
                Tok::Jiazhu(smalls) => self.jiazhu(smalls),
                Tok::Insert(items) => self.insert(items),
                Tok::Note { kind, text, ids } => {
                    self.notes.push((*kind, text.clone(), ids.clone()));
                }
                Tok::Anchor(name) => self.anchors.push((name.clone(), self.col, self.y)),
            }
        }
    }

    fn lead(&self, unit: &Unit) -> f32 {
        if self.used && self.prev_punct {
            unit.lead
        } else {
            0.0
        }
    }

    fn body(&mut self, unit: Unit, next: Option<f32>) {
        let overflow = |need: f32, s: &Self| s.used && s.y + need > s.cap + EPS;
        match (unit.is_punct, unit.shape) {
            // 避头：只要还剩半格就挤进本列；否则推出前一个字，推不动就挂边
            (true, PunctShape::Closing) => {
                if overflow(HALF, self) {
                    self.pull_back();
                }
            }
            // 避尾：开始类之后放不下下一个字就换列
            (true, PunctShape::Opening) => {
                let need = self.lead(&unit) + 1.0 + next.unwrap_or(0.0);
                if overflow(need, self) {
                    self.next_column();
                }
            }
            _ => {
                if overflow(1.0, self) {
                    self.next_column();
                }
            }
        }
        let lead = self.lead(&unit);
        self.put(unit, lead);
    }

    fn put(&mut self, unit: Unit, lead: f32) {
        let top = self.y + lead;
        let start = self.out.len();
        for item in &unit.items {
            self.out.push((self.col, transform(item, 1.0, 0.0, top)));
        }
        if let Some(id) = unit.glyph_id {
            if self.glyphs.len() <= id {
                self.glyphs.resize(id + 1, None);
            }
            self.glyphs[id] = Some((self.col, top));
        }
        if !unit.is_punct {
            self.keys += 1;
            self.last_glyph = Some(AnchorGlyph {
                col: self.col,
                origin: pt(0.0, top),
                size: 1.0,
                key: self.keys,
            });
        }
        self.y = top + unit.advance;
        self.used = true;
        self.prev_punct = unit.is_punct;
        self.line.push((start, unit));
    }

    /// 推出：把本列末尾的「正文字 + 其后的标点」移到下一列。本列会变空时不推（挂边）。
    fn pull_back(&mut self) -> bool {
        let Some(k) = self.line.iter().rposition(|(_, u)| !u.is_punct) else {
            return false;
        };
        if k == 0 {
            return false;
        }
        self.out.truncate(self.line[k].0);
        let tail: Vec<Unit> = self.line.drain(k..).map(|(_, u)| u).collect();
        self.next_column();
        for unit in tail {
            let lead = self.lead(&unit);
            self.put(unit, lead);
        }
        true
    }

    fn mark(&mut self, filled: bool) {
        let Some(a) = self.last_glyph else {
            return;
        };
        let item = Item::Mark(judou_mark(a.origin, a.size, filled));
        match self.last_mark {
            Some((index, key, old)) if key == a.key => {
                // 句压过读；其余重复一律丢掉，免得两个标记叠在同一点
                if old && !filled {
                    self.out[index] = (a.col, item);
                    self.last_mark = Some((index, key, filled));
                }
            }
            _ => {
                self.last_mark = Some((self.out.len(), a.key, filled));
                self.out.push((a.col, item));
            }
        }
    }

    fn jiazhu(&mut self, smalls: &[Small]) {
        let mut rest = smalls;
        while !rest.is_empty() {
            let rows_free = ((self.cap - self.y + EPS) / JIAZHU_STEP).floor().max(0.0) as usize;
            if rows_free == 0 {
                self.next_column();
                continue;
            }
            let n = rest.len().min(2 * rows_free);
            let (right, rows) = if n == rest.len() {
                let r = n.div_ceil(2);
                (r, r)
            } else {
                (rows_free, rows_free)
            };
            let pad = (JIAZHU_STEP - JIAZHU_SIZE) / 2.0;
            for (k, small) in rest[..n].iter().enumerate() {
                let (sub, row) = if k < right { (0, k) } else { (1, k - right) };
                let origin = pt(
                    sub as f32 * JIAZHU_STEP + pad,
                    self.y + row as f32 * JIAZHU_STEP + pad,
                );
                self.out.push((
                    self.col,
                    Item::Glyph(Glyph::new(small.ch, origin, JIAZHU_SIZE)),
                ));
                if let Some(filled) = small.mark {
                    self.out.push((
                        self.col,
                        Item::Mark(judou_mark(origin, JIAZHU_SIZE, filled)),
                    ));
                }
            }
            self.used = true;
            self.prev_punct = false;
            self.line.clear();
            rest = &rest[n..];
            if rest.is_empty() {
                self.y += rows as f32 * JIAZHU_STEP;
            } else {
                self.next_column();
            }
        }
    }

    /// 署名行（只有夹注的段落）：底端对齐。紧跟卷首题且放得下时与题同列。
    fn byline(&mut self, smalls: &[Small], after_heading: bool) {
        let need = smalls.len().div_ceil(2) as f32 * JIAZHU_STEP;
        self.indent = 0.0;
        if !(after_heading && self.used && self.y + 1.0 + need <= self.cap + EPS) {
            self.start_block(0.0);
        }
        if need <= self.cap - self.y + EPS {
            self.y = self.cap - need;
        }
        self.jiazhu(smalls);
    }

    fn insert(&mut self, items: &[Item]) {
        if self.y + HALF > self.cap + EPS {
            self.next_column();
        }
        for item in items {
            self.out.push((self.col, transform(item, 1.0, 0.0, self.y)));
        }
        self.used = true;
        self.line.clear();
    }
}

fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// 缩放 `s` 再平移 `(dx, dy)`。字号、线宽、半径一起缩放。
fn transform(item: &Item, s: f32, dx: f32, dy: f32) -> Item {
    let p = |q: Point| pt(dx + q.x * s, dy + q.y * s);
    match item {
        Item::Glyph(g) => Item::Glyph(Glyph {
            origin: p(g.origin),
            size: g.size * s,
            ..g.clone()
        }),
        Item::Stroke(st) => Item::Stroke(Stroke {
            from: p(st.from),
            to: p(st.to),
            width: st.width * s,
            color: st.color,
        }),
        Item::Mark(m) => Item::Mark(Mark {
            center: p(m.center),
            radius: m.radius * s,
            ..*m
        }),
        Item::Polygon(pg) => Item::Polygon(Polygon {
            points: pg.points.iter().map(|&q| p(q)).collect(),
            fill: pg.fill,
            stroke: pg.stroke.map(|(c, w)| (c, w * s)),
        }),
        Item::Stamp(st) => Item::Stamp(crate::Stamp {
            center: p(st.center),
            width: st.width * s,
            height: st.height * s,
            ..st.clone()
        }),
    }
}

fn is_byline(inlines: &[Inline]) -> bool {
    !inlines.is_empty() && inlines.iter().all(|i| matches!(i, Inline::Jiazhu(_)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Heading,
    Byline,
    Paragraph,
    Colophon,
}

impl BookSpec {
    /// 直接排一份 [`Document`]，返回每页一份显示列表（至少一页）。规则见模块文档。
    pub fn layout_document(&self, doc: &Document, options: &LayoutOptions) -> Vec<DisplayList> {
        self.place_document(doc, options).pages
    }

    /// 同 [`Self::layout_document`]，另外返回锚点与批注的位置。
    pub fn place_document(&self, doc: &Document, options: &LayoutOptions) -> DocumentLayout {
        let font = self.grid.font_size;
        let cap = self.grid.rows() as f32;
        let mut tk = Tokenizer {
            options: *options,
            gap: -self.grid.column_inset() / font,
            next_id: 0,
        };
        let mut placer = Placer::new(cap);
        let mut prev: Option<Kind> = None;
        for block in &doc.blocks {
            let kind = match block {
                Block::Heading(title) => {
                    placer.start_block(0.0);
                    placer.run(&tk.text(title));
                    Kind::Heading
                }
                Block::Paragraph(inlines) if is_byline(inlines) => {
                    let smalls: Vec<Small> = inlines
                        .iter()
                        .flat_map(|i| match i {
                            Inline::Jiazhu(text) => tk.smalls(text),
                            _ => Vec::new(),
                        })
                        .collect();
                    placer.byline(&smalls, prev == Some(Kind::Heading));
                    Kind::Byline
                }
                Block::Paragraph(inlines) => {
                    if options.paragraph_breaks || prev != Some(Kind::Paragraph) {
                        placer.start_block(0.0);
                    }
                    placer.run(&tk.inlines(inlines));
                    Kind::Paragraph
                }
                Block::Colophon(inlines) => {
                    let indent = (options.colophon_indent as f32).min(cap - 1.0).max(0.0);
                    placer.start_block(indent);
                    placer.run(&tk.inlines(inlines));
                    placer.indent = 0.0;
                    Kind::Colophon
                }
            };
            prev = Some(kind);
        }

        let note_chars = |text: &str| -> Vec<NoteChar> {
            tk.smalls(text)
                .into_iter()
                .map(|s| (s.ch, s.mark))
                .collect()
        };
        let side = options.notes.side;
        if side.show {
            let mut occupied: std::collections::BTreeMap<usize, Vec<(f32, f32)>> =
                Default::default();
            for (col, item) in &placer.out {
                let span = match item {
                    Item::Glyph(g) if g.origin.x < -EPS => Some((g.origin.y, g.origin.y + g.size)),
                    Item::Polygon(pg) if pg.points.iter().any(|q| q.x < -EPS) => {
                        let ys = pg.points.iter().map(|q| q.y);
                        Some((
                            ys.clone().fold(f32::MAX, f32::min),
                            ys.fold(f32::MIN, f32::max),
                        ))
                    }
                    _ => None,
                };
                if let Some(span) = span {
                    occupied.entry(*col).or_default().push(span);
                }
            }
            let sides: Vec<SideNote> = placer
                .notes
                .iter()
                .filter(|(kind, _, _)| *kind == NoteKind::Side)
                .filter_map(|(_, text, ids)| {
                    let (col, y) = ids
                        .clone()
                        .find_map(|id| placer.glyphs.get(id).copied().flatten())?;
                    Some(SideNote {
                        col,
                        y,
                        chars: note_chars(text),
                    })
                })
                .collect();
            let items = notes::place_side(&sides, &mut occupied, &side, tk.gap, cap);
            placer.out.extend(items);
        }

        let per_page = (self.halves() * self.grid.columns as usize).max(1);
        let last_col = placer.out.iter().map(|(c, _)| *c).max().unwrap_or(0);
        let mut pages: Vec<DisplayList> = (0..last_col / per_page + 1)
            .map(|i| self.skeleton(i as u32 + 1))
            .collect();
        let origin = |col: usize| -> (usize, f32, f32) {
            let within = col % per_page;
            let columns = self.grid.columns.max(1) as usize;
            let (half, c) = (within / columns, within % columns);
            (
                col / per_page,
                self.half_right(half) + c as f32 * self.grid.pitch() + self.grid.column_inset(),
                self.ruling.insets().1 + self.padding,
            )
        };
        for (col, item) in &placer.out {
            let (page, ox, oy) = origin(*col);
            pages[page].items.push(transform(item, font, ox, oy));
        }
        let at = |col: usize, y: f32| {
            let (page, ox, oy) = origin(col);
            (page, pt(ox, oy + y * font))
        };
        let anchors = placer
            .anchors
            .iter()
            .map(|(name, col, y)| {
                let (page, at) = at(*col, *y);
                AnchorSpot {
                    name: name.clone(),
                    page,
                    at,
                }
            })
            .collect();
        let notes: Vec<NoteSpot> = placer
            .notes
            .iter()
            .map(|(kind, text, ids)| NoteSpot {
                kind: *kind,
                text: text.clone(),
                targets: ids
                    .clone()
                    .filter_map(|id| placer.glyphs.get(id).copied().flatten())
                    .map(|(col, y)| {
                        let (page, p) = at(col, y);
                        (
                            page,
                            Rect {
                                x: p.x,
                                y: p.y,
                                width: font,
                                height: font,
                            },
                        )
                    })
                    .collect(),
            })
            .collect();
        self.place_margin_notes(&mut pages, &notes, &options.notes, &note_chars);
        DocumentLayout {
            pages,
            anchors,
            notes,
        }
    }

    /// 眉批排天头、脚注排地脚，各自防重叠。
    fn place_margin_notes(
        &self,
        pages: &mut [DisplayList],
        spots: &[NoteSpot],
        options: &NoteOptions,
        note_chars: &dyn Fn(&str) -> Vec<NoteChar>,
    ) {
        let font = self.grid.font_size;
        let page_h = self.page_size().1;
        let half_w = self.grid.block_size().0;
        let breath = |room: f32| (0.5 * font).max(0.15 * room);
        let head_room = options.head_room * font;
        let foot_room = options.foot_room * font;
        for (kind, style, area) in [
            (
                NoteKind::Head,
                options.head,
                (-head_room + breath(head_room), -INNER_GAP * font),
            ),
            (
                NoteKind::Foot,
                options.foot,
                (
                    page_h + INNER_GAP * font,
                    page_h + foot_room - breath(foot_room),
                ),
            ),
        ] {
            if !style.show {
                continue;
            }
            let list: Vec<MarginNote> = spots
                .iter()
                .filter(|spot| spot.kind == kind)
                .filter_map(|spot| {
                    let &(page, rect) = spot.targets.first()?;
                    let half = (1..self.halves())
                        .rev()
                        .find(|&h| rect.x >= self.half_right(h) - EPS)
                        .unwrap_or(0);
                    let lo = self.half_right(half);
                    Some(MarginNote {
                        page,
                        center: rect.x + rect.width / 2.0,
                        bounds: (lo, lo + half_w),
                        chars: note_chars(&spot.text),
                    })
                })
                .collect();
            for (page, item) in notes::place_margin(&list, area, &style, font) {
                if let Some(list) = pages.get_mut(page) {
                    list.items.push(item);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::{FrameStyle, RulingKind, RulingSpec};
    use crate::source::parse;
    use crate::{BanxinSpec, PageSpec};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    /// 字号 10、列距 12、每半叶 3 列 × `rows` 字；版框厚 6、上下留白 2。
    /// 第 c 列正文字格右缘 x = 7 + 12c，顶边 y = 8。
    fn book(rows: u32) -> BookSpec {
        BookSpec::new(PageSpec::new(3, rows, 10.0).with_column_pitch(12.0))
            .with_ruling(RulingSpec {
                kind: RulingKind::Wusi,
                frame: FrameStyle::DoubleAll,
                outer_width: 2.0,
                inner_width: 1.0,
                gap: 3.0,
                line_width: 0.5,
            })
            .with_padding(2.0)
    }

    fn lay(rows: u32, src: &str, opts: LayoutOptions) -> Vec<DisplayList> {
        book(rows).layout_document(&parse(src).unwrap(), &opts)
    }

    fn normal() -> LayoutOptions {
        LayoutOptions::new(PunctMode::Normal)
    }

    fn big(page: &DisplayList) -> Vec<&Glyph> {
        page.glyphs().filter(|g| close(g.size, 10.0)).collect()
    }

    fn small(page: &DisplayList) -> Vec<&Glyph> {
        page.glyphs().filter(|g| g.size < 9.0).collect()
    }

    /// (列号, 列内 y 的 em 值)
    fn cell(g: &Glyph) -> (usize, f32) {
        (
            ((g.origin.x - 7.0) / 12.0).round() as usize,
            (g.origin.y - 8.0) / 10.0,
        )
    }

    fn find(page: &DisplayList, ch: char) -> &Glyph {
        page.glyphs().find(|g| g.ch == ch).unwrap()
    }

    #[test]
    fn plain_paragraph_matches_the_text_layout() {
        let src = "天地玄黃宇宙洪荒日月盈昃辰宿";
        let doc = lay(4, src, LayoutOptions::new(PunctMode::None));
        let old = book(4).layout(src, PunctMode::None);
        assert_eq!(doc, old);
    }

    #[test]
    fn heading_takes_its_own_column_and_byline_sits_at_its_foot() {
        let pages = lay(8, "# 心經\n\n{{唐玄奘譯}}\n\n觀自在", normal());
        let p = &pages[0];
        assert_eq!(cell(find(p, '心')), (0, 0.0));
        // 4 个小字 → 2 小行 = 1em，底端对齐到第 8 格底
        let s = small(p);
        assert_eq!(s.len(), 4);
        assert!(s.iter().all(|g| cell(g).0 == 0));
        let bottom = s.iter().map(|g| g.origin.y + g.size).fold(0.0, f32::max);
        assert!(
            bottom <= 8.0 + 80.0 + 1e-3 && bottom > 8.0 + 78.0,
            "{bottom}"
        );
        // 正文另起一列
        assert_eq!(cell(find(p, '觀')), (1, 0.0));
    }

    #[test]
    fn colophon_starts_a_new_column_indented_with_a_hanging_indent() {
        let pages = lay(6, "天地\n\n> 一二三四五", normal());
        let p = &pages[0];
        assert_eq!(cell(find(p, '一')), (1, 4.0));
        assert_eq!(cell(find(p, '二')), (1, 5.0));
        // 续列同样低四格
        assert_eq!(cell(find(p, '三')), (2, 4.0));
    }

    #[test]
    fn paragraphs_break_columns_unless_run_on() {
        let src = "天地\n\n玄黃";
        assert_eq!(cell(find(&lay(4, src, normal())[0], '玄')), (1, 0.0));
        assert_eq!(
            cell(find(&lay(4, src, normal().run_on())[0], '玄')),
            (0, 2.0)
        );
    }

    #[test]
    fn judou_never_stacks_two_marks_on_one_anchor() {
        let pages = lay(8, "天！？地，。玄", LayoutOptions::new(PunctMode::Judou));
        let marks: Vec<_> = pages[0].marks().collect();
        assert_eq!(marks.len(), 2);
        assert!(marks.iter().all(|m| !m.filled), "句压过读");
        assert_ne!(marks[0].center, marks[1].center);
    }

    #[test]
    fn closing_punct_squeezes_into_the_last_half_cell() {
        // 天地玄 占 3 格；︒ 后接 ﹂ 只占半格；﹂ 正好落进本列最后半格
        let p = &lay(4, "天地玄。」", normal())[0];
        assert_eq!(cell(find(p, '︒')), (0, 3.0));
        assert_eq!(cell(find(p, '﹂')), (0, 3.5));
    }

    #[test]
    fn closing_punct_never_starts_a_column_pulls_previous_char() {
        let p = &lay(4, "天地玄黃。宇", normal())[0];
        // 「黃」被推到下一列，带着句号
        assert_eq!(cell(find(p, '玄')), (0, 2.0));
        assert_eq!(cell(find(p, '黃')), (1, 0.0));
        assert_eq!(cell(find(p, '︒')), (1, 1.0));
        assert_eq!(cell(find(p, '宇')), (1, 2.0));
    }

    #[test]
    fn closing_run_pulls_back_with_its_anchor() {
        // ︒ 挤进末半格后 ﹂ 无处可去：把「黃︒」整体推出
        let p = &lay(4, "天地玄黃。」", normal())[0];
        let col1: String = big(p)
            .iter()
            .filter(|g| cell(g).0 == 1)
            .map(|g| g.ch)
            .collect();
        assert_eq!(col1, "黃︒﹂");
    }

    #[test]
    fn closing_punct_hangs_when_pulling_would_empty_the_column() {
        let p = &lay(1, "天。", normal())[0];
        // 每列一字：推不动，句号挂在首字之下
        assert_eq!(cell(find(p, '︒')), (0, 1.0));
    }

    #[test]
    fn opening_punct_never_ends_a_column() {
        let p = &lay(4, "天地玄「黃」", normal())[0];
        assert_eq!(cell(find(p, '﹁')), (1, 0.0));
        assert_eq!(cell(find(p, '黃')), (1, 1.0));
    }

    #[test]
    fn adjacent_punctuation_is_compressed() {
        // 。」：1.5em
        let p = &lay(8, "天。」地", normal())[0];
        assert_eq!(cell(find(p, '地')), (0, 2.5));
        // ，「：1em，「 上提半格与 ︐ 同起
        let p = &lay(8, "天，「地", normal())[0];
        assert_eq!(cell(find(p, '︐')), (0, 1.0));
        assert_eq!(cell(find(p, '﹁')), (0, 1.0));
        assert_eq!(cell(find(p, '地')), (0, 2.0));
        // 单个标点不挤压
        let p = &lay(8, "天，地", normal())[0];
        assert_eq!(cell(find(p, '地')), (0, 2.0));
    }

    #[test]
    fn jiazhu_splits_evenly_right_then_left() {
        let p = &lay(8, "天{{一二三四五六}}地", normal())[0];
        let s = small(p);
        assert_eq!(s.len(), 6);
        assert!(s.iter().all(|g| close(g.size, 4.6)));
        // 右小行（x 小）一二三，左小行四五六，顶端齐平
        for (k, ch) in "一二三".chars().enumerate() {
            let g = find(p, ch);
            assert!(close(g.origin.x, 7.2), "{}", g.origin.x);
            assert!(close(g.origin.y, 18.0 + 5.0 * k as f32 + 0.2));
        }
        for (k, ch) in "四五六".chars().enumerate() {
            let g = find(p, ch);
            assert!(close(g.origin.x, 12.2));
            assert!(close(g.origin.y, 18.0 + 5.0 * k as f32 + 0.2));
        }
        // 正文紧接夹注之后：1 + 1.5
        assert_eq!(cell(find(p, '地')), (0, 2.5));
    }

    #[test]
    fn odd_jiazhu_puts_the_extra_char_on_the_right() {
        let p = &lay(8, "{{一二三四五}}地", normal())[0];
        assert!(close(find(p, '三').origin.x, 7.2));
        assert!(close(find(p, '四').origin.x, 12.2));
        assert_eq!(cell(find(p, '地')), (0, 1.5));
    }

    #[test]
    fn jiazhu_fills_the_column_then_flows_on() {
        // 剩 1 格 = 2 小行：右「一二」左「三四」，余下到下一列
        let p = &lay(4, "天地玄{{一二三四五六七八}}", normal())[0];
        assert!(close(find(p, '二').origin.x, 7.2));
        assert!(close(find(p, '三').origin.x, 12.2));
        assert!(close(find(p, '四').origin.y, 8.0 + 35.0 + 0.2));
        assert!(close(find(p, '五').origin.x, 19.2));
        assert!(close(find(p, '五').origin.y, 8.2));
        assert!(close(find(p, '七').origin.x, 24.2));
    }

    #[test]
    fn jiazhu_flows_onto_the_next_leaf_without_dropping() {
        // 半叶 3×4 = 12 格；11 字后剩 1 格，夹注 10 字填满它后流到第二叶
        let src = format!("{}{{{{{}}}}}", "天".repeat(11), "一二三四五六七八九十");
        let pages = lay(4, &src, normal());
        assert_eq!(pages.len(), 2);
        let n: usize = pages.iter().map(|p| small(p).len()).sum();
        assert_eq!(n, 10);
        // 第一叶末格容 2 小行 × 2 = 4 字
        assert_eq!(small(&pages[0]).len(), 4);
    }

    #[test]
    fn jiazhu_judou_marks_are_small_and_on_small_chars() {
        let p = &lay(8, "{{色、受}}", LayoutOptions::new(PunctMode::Judou))[0];
        let m = p.marks().next().unwrap();
        assert!(m.filled && close(m.radius, 0.12 * 4.6));
        assert_eq!(small(p).len(), 2);
    }

    #[test]
    fn clean_revision_uses_revised_text() {
        let p = &lay(8, "揭[帝>諦]天[>度]地[衍>]", normal())[0];
        assert_eq!(p.text(), "揭諦天度地");
        assert!(p.glyphs().all(|g| g.color == Color::Ink));
    }

    fn annotated() -> LayoutOptions {
        normal().with_revision(RevisionMode::Annotated)
    }

    #[test]
    fn annotated_replacement_keeps_original_with_side_correction() {
        let p = &lay(8, "揭[帝>諦]", annotated())[0];
        let base = find(p, '帝');
        assert_eq!((base.color, cell(base)), (Color::Ink, (0, 1.0)));
        let side = find(p, '諦');
        assert_eq!(side.color, Color::Vermilion);
        assert!(close(side.size, 4.5));
        // 中心落在右界行（字格右缘 7 往右 1 = 6）上，竖向居中
        assert!(
            close(side.origin.x + side.size / 2.0, 6.0),
            "{}",
            side.origin.x
        );
        assert!(close(side.origin.y, 18.0 + 2.75));
        // 原字左上的朱点
        let dot = p.marks().next().unwrap();
        assert!(dot.filled && dot.color == Color::Vermilion);
        assert!(close(dot.center.x, 16.0) && close(dot.center.y, 19.0));
    }

    #[test]
    fn annotated_insertion_takes_no_cell_and_draws_a_caret() {
        let p = &lay(8, "天[>度]地", annotated())[0];
        assert_eq!(cell(find(p, '地')), (0, 1.0));
        let du = find(p, '度');
        assert_eq!(du.color, Color::Vermilion);
        assert!(du.size < 5.0);
        let caret = p
            .polygons()
            .find(|g| g.fill == Some(Color::Vermilion))
            .unwrap();
        assert!(
            caret
                .points
                .iter()
                .all(|q| close(q.y, 18.0) || (q.y - 18.0).abs() < 1.0)
        );
    }

    #[test]
    fn annotated_deletion_strikes_the_original() {
        let p = &lay(8, "天[衍>]地", annotated())[0];
        assert_eq!(p.text(), "天衍地");
        let strike = p.strokes().find(|s| s.color == Color::Vermilion).unwrap();
        assert!(close(strike.from.x, 12.0) && close(strike.to.x, 12.0));
        assert!(strike.from.y > 18.0 && strike.to.y < 28.0);
    }

    #[test]
    fn anchors_and_notes_are_located_for_later_stages() {
        let src = "天地玄{侧2:批}黃\n\n> 書{锚:落款}";
        let layout = book(4).place_document(&parse(src).unwrap(), &normal());
        assert_eq!(layout.anchors.len(), 1);
        let a = &layout.anchors[0];
        assert_eq!((a.name.as_str(), a.page), ("落款", 0));
        // 落款低格 min(4, 3) = 3：「書」在第 2 列第 3 格，锚在其后（列底）
        assert!(close(a.at.x, 19.0) && close(a.at.y, 8.0 + 40.0));
        let note = &layout.notes[0];
        assert_eq!(note.kind, NoteKind::Side);
        let ys: Vec<f32> = note.targets.iter().map(|(_, r)| r.y).collect();
        assert_eq!(ys, vec![18.0, 28.0]);
    }

    #[test]
    fn spread_pages_get_skeletons_and_leaf_numbers() {
        let spread = book(4).spread(BanxinSpec::new(16.0, "經"));
        let src = "天".repeat(30);
        let pages = spread.layout_document(&parse(&src).unwrap(), &normal());
        assert_eq!(pages.len(), 2);
        assert!(pages[1].text().contains('二'));
        assert_eq!(pages.iter().map(|p| big(p).len()).sum::<usize>(), 30);
    }

    // —— 现代整理本：无框无界行无版心的单页 ——

    /// 6 列 × `rows` 字，字号 10、列距 12，无版框、无界行、无版心。
    fn bare_book(rows: u32) -> BookSpec {
        BookSpec::new(PageSpec::new(6, rows, 10.0).with_column_pitch(12.0))
            .with_ruling(
                RulingSpec::wusi(10.0)
                    .with_kind(RulingKind::None)
                    .with_frame(FrameStyle::None),
            )
            .with_padding(2.0)
    }

    #[test]
    fn bare_page_has_no_ruling_and_flows_across_the_whole_width() {
        let book = bare_book(4);
        let src = "天地玄黃宇宙洪荒日月盈昃辰宿列張寒來暑往秋收冬藏閏餘成歲";
        let opts = with_notes(normal());
        let pages = book.layout_document(&parse(src).unwrap(), &opts);
        // 一页 6 列 × 4 字 = 24 格，28 字 → 第二页 4 字
        assert_eq!(pages.len(), 2);
        assert!(pages.iter().all(|p| p.strokes().count() == 0));
        assert!(pages.iter().all(|p| p.polygons().count() == 0));
        assert!(!pages[1].text().contains('二'), "没有版心就没有叶码");
        assert_eq!(pages[0].size, Some((72.0, 44.0)));
        // 第 6 列（最左）也排得下：右缘 12×5 + 1
        let last = pages[0]
            .glyphs()
            .map(|g| g.origin.x)
            .fold(f32::MAX, f32::min);
        assert!(close(last, 1.0), "{last}");
    }

    #[test]
    fn bare_page_footnote_and_head_note_stay_inside_the_page_width() {
        let book = bare_book(8);
        let src = "天地玄黃{脚:空相謂諸法皆無自性之相}宇宙洪荒{眉:一二三四五六}日月盈昃{脚:甲乙丙}";
        let opts = with_notes(normal());
        let p = &book.layout_document(&parse(src).unwrap(), &opts)[0];
        let (w, h) = p.size.unwrap();
        assert!(close(w, 72.0) && close(h, 84.0));
        let foot: Vec<&Glyph> = p.glyphs().filter(|g| g.origin.y >= h).collect();
        assert_eq!(foot.len(), 11 + 3);
        for g in &foot {
            assert!(g.origin.x >= -1e-3 && g.origin.x + g.size <= w + 1e-3);
            assert!(g.origin.y >= h && g.origin.y + g.size <= h + 30.0 + 1e-3);
        }
        let head: Vec<&Glyph> = p.glyphs().filter(|g| g.origin.y < 0.0).collect();
        assert_eq!(head.len(), 6);
        for g in &head {
            assert!(g.origin.x >= -1e-3 && g.origin.x + g.size <= w + 1e-3);
            assert!(g.origin.y >= -40.0 && g.origin.y + g.size <= 1e-3);
        }
    }

    #[test]
    fn bare_page_keeps_kinsoku_and_squeeze() {
        let book = bare_book(4);
        // 第 4 格是「，」应挤在上一字末，不落列首；列首不出现结标
        let src = "天地玄，黃宇宙，洪荒日月。盈昃辰宿」";
        let pages = book.layout_document(&parse(src).unwrap(), &normal());
        for page in &pages {
            let mut tops = std::collections::BTreeMap::new();
            for g in big(page) {
                let e = tops.entry(g.origin.x.to_bits()).or_insert(g.origin.y);
                *e = e.min(g.origin.y);
            }
            for g in big(page) {
                if close(g.origin.y, tops[&g.origin.x.to_bits()]) {
                    assert!(!"，。」".contains(g.ch), "列首出现结标：{}", g.ch);
                }
            }
        }
    }

    // —— 阶段 3：侧批、眉批、脚注 ——

    /// 天头 4em、地脚 3em（字号 10：40、30）。
    fn with_notes(opts: LayoutOptions) -> LayoutOptions {
        opts.with_notes(NoteOptions::all().with_rooms(4.0, 3.0))
    }

    fn colored(page: &DisplayList, color: Color, size: f32) -> Vec<&Glyph> {
        page.glyphs()
            .filter(|g| g.color == color && close(g.size, size))
            .collect()
    }

    fn chars(glyphs: &[&Glyph]) -> String {
        glyphs.iter().map(|g| g.ch).collect()
    }

    fn no_vertical_overlap(glyphs: &[&Glyph]) {
        for (i, a) in glyphs.iter().enumerate() {
            for b in &glyphs[i + 1..] {
                let same_x = (a.origin.x - b.origin.x).abs() < a.size;
                let apart = a.origin.y + a.size <= b.origin.y + 1e-3
                    || b.origin.y + b.size <= a.origin.y + 1e-3;
                assert!(!same_x || apart, "{} 与 {} 重叠", a.ch, b.ch);
            }
        }
    }

    #[test]
    fn notes_are_not_drawn_unless_switched_on() {
        let src = "天地{侧:批語}玄{眉:眉語}黃{脚:腳語}";
        let p = &lay(8, src, normal())[0];
        assert_eq!(p.text(), "天地玄黃");
        let only_head = normal().with_notes(NoteOptions::all().show(false, true, false));
        let p = &lay(8, src, only_head)[0];
        assert_eq!(p.text(), "天地玄黃眉語");
    }

    #[test]
    fn side_note_sits_on_the_right_ruling_from_the_anchor_top() {
        // 宙 在第 1 列第 1 格（顶边 y = 18）；该列右界行 x = 6 + 12 = 18
        let p = &lay(4, "天地玄黃宇宙{侧:批語}", with_notes(normal()))[0];
        let side = colored(p, Color::Vermilion, 4.5);
        assert_eq!(chars(&side), "批語");
        assert!(close(side[0].origin.y, 18.0) && close(side[1].origin.y, 22.5));
        for g in &side {
            assert!(close(g.origin.x + g.size / 2.0, 18.0), "{}", g.origin.x);
        }
    }

    #[test]
    fn side_note_steps_below_the_revision_side_text() {
        let opts = with_notes(annotated());
        let p = &lay(8, "天[帝>諦]{侧:批語}地", opts)[0];
        let gutter = colored(p, Color::Vermilion, 4.5);
        assert_eq!(chars(&gutter), "諦批語");
        let rev = find(p, '諦');
        let first = find(p, '批');
        assert!(first.origin.y >= rev.origin.y + rev.size, "侧批应让开改字");
        no_vertical_overlap(&gutter);
    }

    #[test]
    fn side_notes_in_one_column_never_overlap() {
        let p = &lay(8, "天{侧:一二三}地{侧:四五}玄", with_notes(normal()))[0];
        let side = colored(p, Color::Vermilion, 4.5);
        assert_eq!(chars(&side).chars().count(), 5);
        no_vertical_overlap(&side);
    }

    #[test]
    fn side_note_near_the_foot_moves_up_and_long_ones_flow_on() {
        // 黃 在第 0 列末格：三字侧批上提到列底刚好放下
        let p = &lay(4, "天地玄黃{侧:一二三}", with_notes(normal()))[0];
        let side = colored(p, Color::Vermilion, 4.5);
        let bottom = side.iter().map(|g| g.origin.y + g.size).fold(0.0, f32::max);
        assert!(close(bottom, 48.0), "{bottom}");
        // 12 字放不下一列（4em / 0.45em = 8 字）：余下 4 字顺延到下一列右界行
        let src = "天{侧:一二三四五六七八九十甲乙}";
        let p = &lay(4, src, with_notes(normal()))[0];
        let side = colored(p, Color::Vermilion, 4.5);
        assert_eq!(chars(&side), "一二三四五六七八九十甲乙");
        assert!(
            side.iter()
                .all(|g| g.origin.y >= 8.0 && g.origin.y + g.size <= 48.0 + 1e-3)
        );
        assert!(close(find(p, '九').origin.x + 2.25, 18.0));
    }

    #[test]
    fn head_note_stays_in_the_top_margin_in_short_columns() {
        let p = &lay(8, "天{眉:一二三四五六七}", with_notes(normal()))[0];
        let head = colored(p, Color::Vermilion, 5.0);
        assert_eq!(chars(&head), "一二三四五六七");
        for g in &head {
            // 不出纸边（-40）、不压版框（0），留呼吸
            assert!(g.origin.y >= -40.0 + 4.0 && g.origin.y + g.size <= -4.0 + 1e-3);
        }
        // 7 字 → 两列 4 + 3，首列对齐锚字列中线（12），列距 1.3 × 5
        let xs: Vec<f32> = ["一", "五"]
            .iter()
            .map(|c| find(p, c.chars().next().unwrap()).origin.x)
            .collect();
        assert!(
            close(xs[0], 12.0 - 2.5) && close(xs[1], 9.5 + 6.5),
            "{xs:?}"
        );
        assert!(close(find(p, '五').origin.y, find(p, '一').origin.y));
    }

    #[test]
    fn head_notes_on_one_half_dodge_left_and_stay_inside_it() {
        let p = &lay(8, "天{眉:一二三四五六}地{眉:甲乙丙}", with_notes(normal()))[0];
        let first_left = "一二三四五六"
            .chars()
            .map(|c| find(p, c).origin.x + 5.0)
            .fold(0.0, f32::max);
        let second_right = "甲乙丙"
            .chars()
            .map(|c| find(p, c).origin.x)
            .fold(f32::MAX, f32::min);
        assert!(second_right >= first_left, "{second_right} < {first_left}");
        // 锚在半叶最左一列：整条向右收回，不出半叶左缘（6 + 36 = 42）
        let src = "天天天天天天天天天天天天天天天天天{眉:一二三四五六七八九十甲乙丙丁}";
        let p = &lay(8, src, with_notes(normal()))[0];
        let head = colored(p, Color::Vermilion, 5.0);
        assert_eq!(head.len(), 14);
        assert!(
            head.iter()
                .all(|g| g.origin.x >= 6.0 - 1e-3 && g.origin.x + g.size <= 42.0 + 1e-3)
        );
    }

    #[test]
    fn foot_note_stays_in_the_bottom_margin_in_ink() {
        // 页高 80 + 2×2 + 2×6 = 96，地脚 30
        let p = &lay(8, "天地{脚:空相謂諸法皆無自性之相}", with_notes(normal()))[0];
        let foot: Vec<&Glyph> = p.glyphs().filter(|g| g.origin.y > 96.0).collect();
        assert_eq!(chars(&foot), "空相謂諸法皆無自性之相");
        for g in &foot {
            assert_eq!(g.color, Color::Ink);
            assert!(close(g.size, 6.0));
            assert!(g.origin.y >= 96.0 + 4.0 - 1e-3 && g.origin.y + g.size <= 96.0 + 30.0);
        }
    }

    #[test]
    fn notes_in_judou_mode_turn_punctuation_into_small_marks() {
        let opts = with_notes(LayoutOptions::new(PunctMode::Judou));
        let p = &lay(8, "天{眉:一二，三。}", opts)[0];
        let head = colored(p, Color::Vermilion, 5.0);
        assert_eq!(chars(&head), "一二三");
        let small_marks = p.marks().filter(|m| m.center.y < 0.0).count();
        assert_eq!(small_marks, 2);
    }
}
