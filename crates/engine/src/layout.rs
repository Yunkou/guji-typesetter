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
//! - **书名线 / 专名线**（阶段 B3）：[`LayoutOptions::title_lines`] 打开时，书名号 `《…》` 不占格，
//!   在被包裹字的**左侧**画朱色细波浪线；`_专名_` 画朱色单细直线。线条紧贴字格左缘、离左界行留出净空，
//!   跨列时在上一列末字底端断开、下一列首字顶端续画。关闭（默认）时 `《》` 照旧（现代本竖排 `︽︾`，
//!   句读 / 白文本整对删除），`_` 只是不占格的标记、什么也不画。

use crate::book::BookSpec;
use crate::grid::judou_mark;
use crate::notes::{self, INNER_GAP, MarginNote, NoteChar, NoteOptions, NoteTrace, SideNote};
use crate::punct::{self, Class, JudouStyle, PunctMode, PunctShape, classify, punct_shape};
use crate::source::{Block, Document, DocumentSpans, Inline, InlineSpans, NoteKind, Span};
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
/// 刻本细朱圈（[`JudouStyle::HollowRing`]）：半径、描边宽、圆心伸出锚字右缘的距离、离右界行的最小净空（均为锚字字号的倍数）
pub const RING_RADIUS: f32 = 0.12;
pub const RING_STROKE: f32 = 0.022;
/// 二级篇题 `◎`：外圈半径、描边宽，内点半径（em）
const SUB_RING_RADIUS: f32 = 0.30;
const SUB_RING_STROKE: f32 = 0.05;
const SUB_DOT_RADIUS: f32 = 0.12;
const RING_OUT: f32 = 0.03;
const RING_CLEAR: f32 = 0.02;
/// 书名线 / 专名线（em）：离字格左缘的距离、波浪振幅、波长、线宽、上下各缩进（跨字 / 跨列处留出断口）
pub const TITLE_LINE_OFFSET: f32 = 0.10;
pub const TITLE_WAVE_AMPLITUDE: f32 = 0.035;
pub const TITLE_WAVE_LENGTH: f32 = 0.34;
pub const TITLE_LINE_WIDTH: f32 = 0.028;
pub const TITLE_LINE_INSET: f32 = 0.06;
/// 专名号标记：`_人名_`。不占格；只有打开书名线时才画专名线
pub const PROPER_NAME_MARK: char = '_';

/// 按句读风格给锚字（em 空间，原点 `origin`、字号 `size`）配一个圈点。
/// `gap` 是右界行中线相对正文字格右缘的位置（em，负数在右），细朱圈不越过它。
fn judou_for(style: JudouStyle, origin: Point, size: f32, filled: bool, gap: f32) -> Mark {
    match style {
        JudouStyle::Classic => judou_mark(origin, size, filled),
        JudouStyle::HollowRing => {
            let radius = RING_RADIUS * size;
            let x = (origin.x - RING_OUT * size).max(gap + radius + RING_CLEAR * size);
            Mark::ring(pt(x, origin.y + size), radius, RING_STROKE * size)
        }
    }
}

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
    /// 句读圈点画法。默认 [`JudouStyle::Classic`]
    pub judou: JudouStyle,
    /// 卷首题（`# `）低几格起排（续列同样缩进）。默认 0 顶格
    pub heading_indent: u32,
    /// 二级篇题（`## `）低几格起排。默认 0 顶格
    pub subheading_indent: u32,
    /// 二级篇题前画的 `◎` 圈记颜色。`None`（默认，现代本）只排清爽的标题
    pub subheading_mark: Option<Color>,
    /// 卷尾题 / 落款（连续的 `> ` 行）排在末叶最左列（各占一列、最后一块落在最左），
    /// 正文已占到末列则顺延到下一叶的最左列。默认 `false`：紧接正文另起一列
    pub colophon_left_end: bool,
    /// 古籍书名线 / 专名线的颜色。`Some` 时 `《…》` 不占格、改画左侧波浪线，`_…_` 画左侧直线；
    /// `None`（默认）不画，`《》` 按标点模式照旧处理
    pub title_lines: Option<Color>,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            punct: PunctMode::Normal,
            revision: RevisionMode::Clean,
            paragraph_breaks: true,
            colophon_indent: 4,
            notes: NoteOptions::hidden(),
            judou: JudouStyle::Classic,
            heading_indent: 0,
            subheading_indent: 0,
            subheading_mark: None,
            colophon_left_end: false,
            title_lines: None,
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

    /// 设置句读圈点画法（刻本细朱圈用 [`JudouStyle::HollowRing`]）。
    pub fn with_judou(mut self, judou: JudouStyle) -> Self {
        self.judou = judou;
        self
    }

    pub fn with_colophon_indent(mut self, cells: u32) -> Self {
        self.colophon_indent = cells;
        self
    }

    /// 卷首题低 `cells` 格起排。
    pub fn with_heading_indent(mut self, cells: u32) -> Self {
        self.heading_indent = cells;
        self
    }

    /// 二级篇题低 `cells` 格起排，并在题前画 `mark` 色的 `◎` 圈记（`None` 不画）。
    pub fn with_subheading(mut self, cells: u32, mark: Option<Color>) -> Self {
        self.subheading_indent = cells;
        self.subheading_mark = mark;
        self
    }

    /// 卷尾题 / 落款排在末叶最左列。
    pub fn with_colophon_left_end(mut self) -> Self {
        self.colophon_left_end = true;
        self
    }

    /// 古籍书名线 / 专名线：书名号 `《…》` 去掉、在字左侧画 `color` 细波浪线，`_专名_` 画细直线。
    pub fn with_title_lines(mut self, color: Color) -> Self {
        self.title_lines = Some(color);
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

/// 一个排出来的字格与它在源文本里的字节区间（[`Span`]）：桌面端左文右纸双向定位用。
///
/// `bounds` 是版框坐标（右上原点、x 向左），`x..x+width` 是字格从右缘到左缘。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphSpot {
    pub page: usize,
    pub bounds: Rect,
    pub span: Span,
}

impl GlyphSpot {
    /// 点 `at`（版框坐标）是否落在字格里。
    pub fn contains(&self, at: Point) -> bool {
        let r = self.bounds;
        at.x >= r.x - EPS
            && at.x <= r.x + r.width + EPS
            && at.y >= r.y - EPS
            && at.y <= r.y + r.height + EPS
    }
}

/// 文档排版结果：每页显示列表 + 尚未绘制的锚点 / 批注位置 + 字格到源文本的映射。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocumentLayout {
    pub pages: Vec<DisplayList>,
    pub anchors: Vec<AnchorSpot>,
    pub notes: Vec<NoteSpot>,
    /// 每个排出来的字（正文、夹注、校改原字与改字、增补、侧批 / 眉批 / 脚注）在源文本里的位置。
    /// 只有 [`BookSpec::place_spanned`] 会填；`DisplayList` 仍只管画。
    pub source_map: Vec<GlyphSpot>,
}

impl DocumentLayout {
    /// 第 `page` 页上点 `at`（版框坐标）命中的字格；重叠时取面积最小的（小字优先）。
    pub fn spot_at(&self, page: usize, at: Point) -> Option<&GlyphSpot> {
        self.source_map
            .iter()
            .filter(|s| s.page == page && s.contains(at))
            .min_by(|a, b| {
                let area = |s: &GlyphSpot| s.bounds.width * s.bounds.height;
                area(a).total_cmp(&area(b))
            })
    }

    /// 源文本字节偏移 `offset`（光标位置）对应的字格：先找区间含它的字；
    /// 落在标记、标点或不排的字上时退到它前面最近的字，再不行取第一个字。
    pub fn spot_for_offset(&self, offset: usize) -> Option<&GlyphSpot> {
        self.source_map
            .iter()
            .find(|s| s.span.contains(offset))
            .or_else(|| {
                self.source_map
                    .iter()
                    .filter(|s| s.span.end <= offset)
                    .max_by_key(|s| s.span.end)
            })
            .or_else(|| self.source_map.iter().min_by_key(|s| s.span.start))
    }

    /// 源文本字节区间 `[start, end)` 覆盖到的字格（含夹注、批注等小字）。
    /// `start == end` 时与 [`Self::spot_for_offset`] 相同，只返回光标那一格。
    /// 区间可跨列、跨叶；调用方再按 `page` 过滤。
    pub fn spots_for_range(&self, start: usize, end: usize) -> Vec<&GlyphSpot> {
        let (start, end) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        if start == end {
            return self.spot_for_offset(start).into_iter().collect();
        }
        self.source_map
            .iter()
            .filter(|s| s.span.start < end && s.span.end > start)
            .collect()
    }
}

/// 批注文字 → 小字（含句读）与各字的源文本位置。
type NoteCharsFn<'a> = dyn Fn(&str, &[Span]) -> (Vec<NoteChar>, Vec<Option<Span>>) + 'a;

/// 列内 em 坐标的字格。
fn em_cell(x: f32, y: f32, size: f32) -> Rect {
    Rect {
        x,
        y,
        width: size,
        height: size,
    }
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
    /// 单元里各字（本字、校改旁注小字）的字格与源文本位置，相对单元顶边
    spots: Vec<(Rect, Span)>,
}

#[derive(Debug, Clone)]
struct Small {
    ch: char,
    /// 句读：`Some(true)` 读、`Some(false)` 句
    mark: Option<bool>,
    span: Option<Span>,
}

#[derive(Debug, Clone)]
enum Tok {
    Body(Unit),
    Mark(bool),
    Jiazhu(Vec<Small>),
    /// 校改显痕的增补：不占格，画在插入点
    Insert(Vec<Item>, Vec<(Rect, Span)>),
    Note {
        kind: NoteKind,
        text: String,
        ids: std::ops::Range<usize>,
        spans: Vec<Span>,
    },
    Anchor(String),
    /// 书名线（`wavy`）/ 专名线：覆盖这些正文字序号
    Line {
        wavy: bool,
        ids: std::ops::Range<usize>,
    },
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
    /// 未闭合的 `《` / `_` 起点（正文字序号）
    open_title: Option<usize>,
    open_name: Option<usize>,
}

impl Tokenizer {
    /// 书名号 / 专名号标记：吃掉返回 `true`。书名线关闭时 `《》` 不归这里管。
    fn title_mark(&mut self, toks: &mut Vec<Tok>, ch: char) -> bool {
        let on = self.options.title_lines.is_some();
        let (wavy, open) = match ch {
            PROPER_NAME_MARK => (false, &mut self.open_name),
            '《' | '》' if on => (true, &mut self.open_title),
            _ => return false,
        };
        let start = match (ch, open.take()) {
            ('《', _) | (PROPER_NAME_MARK, None) => {
                *open = Some(self.next_id);
                return true;
            }
            (_, Some(start)) => start,
            (_, None) => return true,
        };
        if on && start < self.next_id {
            toks.push(Tok::Line {
                wavy,
                ids: start..self.next_id,
            });
        }
        true
    }

    fn text(&mut self, text: &str, spans: &[Span]) -> Vec<Tok> {
        let mut toks = Vec::new();
        for (k, ch) in text.chars().enumerate() {
            self.push_char(&mut toks, ch, &Deco::None, spans.get(k).copied(), &[]);
        }
        compress(&mut toks);
        toks
    }

    fn inlines(&mut self, inlines: &[Inline], spans: Option<&[InlineSpans]>) -> Vec<Tok> {
        let mut toks = Vec::new();
        for (index, inline) in inlines.iter().enumerate() {
            let sp = spans.and_then(|s| s.get(index));
            let chars = sp.map_or(&[][..], |s| s.chars.as_slice());
            let revised_spans = sp.map_or(&[][..], |s| s.revised.as_slice());
            match inline {
                Inline::Text(text) => {
                    for (k, ch) in text.chars().enumerate() {
                        self.push_char(&mut toks, ch, &Deco::None, chars.get(k).copied(), &[]);
                    }
                }
                Inline::Jiazhu(text) => toks.push(Tok::Jiazhu(self.smalls(text, chars))),
                Inline::Revision { original, revised } => match self.options.revision {
                    RevisionMode::Clean => {
                        for (k, ch) in revised.chars().enumerate() {
                            let span = revised_spans.get(k).copied();
                            self.push_char(&mut toks, ch, &Deco::None, span, &[]);
                        }
                    }
                    RevisionMode::Annotated if original.is_empty() => {
                        let (items, spots) = self.insertion(revised, revised_spans);
                        toks.push(Tok::Insert(items, spots));
                    }
                    RevisionMode::Annotated if revised.is_empty() => {
                        for (k, ch) in original.chars().enumerate() {
                            let span = chars.get(k).copied();
                            self.push_char(&mut toks, ch, &Deco::Deleted, span, &[]);
                        }
                    }
                    RevisionMode::Annotated => {
                        for (k, ch) in original.chars().enumerate() {
                            let side = (k == 0).then_some(revised.as_str());
                            let side_spans = if k == 0 { revised_spans } else { &[] };
                            let span = chars.get(k).copied();
                            self.push_char(&mut toks, ch, &Deco::Replaced(side), span, side_spans);
                        }
                    }
                },
                Inline::Note { kind, span, text } => {
                    let end = self.next_id;
                    toks.push(Tok::Note {
                        kind: *kind,
                        text: text.clone(),
                        ids: end.saturating_sub(*span)..end,
                        spans: chars.to_vec(),
                    });
                }
                Inline::Anchor(name) => toks.push(Tok::Anchor(name.clone())),
            }
        }
        compress(&mut toks);
        toks
    }

    fn push_char(
        &mut self,
        toks: &mut Vec<Tok>,
        ch: char,
        deco: &Deco,
        span: Option<Span>,
        side_spans: &[Span],
    ) {
        if self.title_mark(toks, ch) {
            return;
        }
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
                let mut spots: Vec<(Rect, Span)> = span
                    .map(|s| (em_cell(0.0, 0.0, 1.0), s))
                    .into_iter()
                    .collect();
                self.decorate(&mut items, &mut spots, deco, side_spans);
                toks.push(Tok::Body(Unit {
                    items,
                    advance: 1.0,
                    lead: 0.0,
                    shape: punct_shape(ch),
                    is_punct,
                    glyph_id,
                    spots,
                }));
            }
        }
    }

    fn decorate(
        &self,
        items: &mut Vec<Item>,
        spots: &mut Vec<(Rect, Span)>,
        deco: &Deco,
        side_spans: &[Span],
    ) {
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
                    self.side_column(items, spots, side, top, side_spans);
                }
            }
        }
    }

    /// 右界行上的朱色小字，自 `top` 向下。
    fn side_column(
        &self,
        items: &mut Vec<Item>,
        spots: &mut Vec<(Rect, Span)>,
        text: &str,
        top: f32,
        spans: &[Span],
    ) {
        for (k, ch) in text.chars().enumerate() {
            let origin = pt(self.gap - SIDE_SIZE / 2.0, top + k as f32 * SIDE_SIZE);
            items.push(Item::Glyph(Glyph {
                ch,
                origin,
                size: SIDE_SIZE,
                color: Color::Vermilion,
            }));
            if let Some(&span) = spans.get(k) {
                spots.push((em_cell(origin.x, origin.y, SIDE_SIZE), span));
            }
        }
    }

    /// 增补：字缝处指向本列的朱色小三角 + 朱色小字。
    fn insertion(&self, text: &str, spans: &[Span]) -> (Vec<Item>, Vec<(Rect, Span)>) {
        let g = self.gap;
        let mut items = vec![Item::Polygon(Polygon {
            points: vec![pt(g - 0.1, -0.09), pt(g - 0.1, 0.09), pt(g + 0.12, 0.0)],
            fill: Some(Color::Vermilion),
            stroke: None,
        })];
        let mut spots = Vec::new();
        self.side_column(&mut items, &mut spots, text, 0.1, spans);
        (items, spots)
    }

    fn smalls(&self, text: &str, spans: &[Span]) -> Vec<Small> {
        let mut out: Vec<Small> = Vec::new();
        for (k, ch) in text.chars().enumerate() {
            let class = classify(ch);
            let span = spans.get(k).copied();
            match (self.options.punct, class) {
                (PunctMode::Normal, _) => out.push(Small {
                    ch: punct::vertical_form(ch),
                    mark: None,
                    span,
                }),
                (_, Class::Text) => out.push(Small {
                    ch,
                    mark: None,
                    span,
                }),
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
            Tok::Jiazhu(_) | Tok::Insert(..) => {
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
    judou: JudouStyle,
    /// 右界行中线相对字格右缘（em，负数在右），细朱圈据此避让
    gap: f32,
    col: usize,
    y: f32,
    indent: f32,
    used: bool,
    prev_punct: bool,
    /// 本列已放的单元：`(out 起点, spots 起点, 单元)`，推出时据此回退
    line: Vec<(usize, usize, Unit)>,
    out: Vec<(usize, Item)>,
    /// `(列号, 列内 em 字格, 源文本位置)`
    spots: Vec<(usize, Rect, Span)>,
    glyphs: Vec<Option<(usize, f32)>>,
    last_glyph: Option<AnchorGlyph>,
    keys: usize,
    last_mark: Option<(usize, usize, bool)>,
    anchors: Vec<(String, usize, f32)>,
    notes: Vec<(NoteKind, String, std::ops::Range<usize>, Vec<Span>)>,
    /// 书名线 / 专名线：`(是否波浪, 正文字序号区间)`
    lines: Vec<(bool, std::ops::Range<usize>)>,
}

impl Placer {
    fn new(cap: f32) -> Self {
        Self {
            cap,
            judou: JudouStyle::Classic,
            gap: 0.0,
            col: 0,
            y: 0.0,
            indent: 0.0,
            used: false,
            prev_punct: false,
            line: Vec::new(),
            out: Vec::new(),
            spots: Vec::new(),
            glyphs: Vec::new(),
            last_glyph: None,
            keys: 0,
            last_mark: None,
            anchors: Vec::new(),
            notes: Vec::new(),
            lines: Vec::new(),
        }
    }

    fn next_column(&mut self) {
        self.col += 1;
        self.y = self.indent;
        self.used = false;
        self.prev_punct = false;
        self.line.clear();
    }

    /// 下一个空列的列号。
    fn next_free_col(&self) -> usize {
        if self.used { self.col + 1 } else { self.col }
    }

    /// 直接跳到（空的）第 `col` 列。只能往后跳。
    fn jump_to(&mut self, col: usize) {
        debug_assert!(col >= self.next_free_col());
        self.col = col;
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
                Tok::Insert(items, spots) => self.insert(items, spots),
                Tok::Note {
                    kind,
                    text,
                    ids,
                    spans,
                } => {
                    self.notes
                        .push((*kind, text.clone(), ids.clone(), spans.clone()));
                }
                Tok::Anchor(name) => self.anchors.push((name.clone(), self.col, self.y)),
                Tok::Line { wavy, ids } => self.lines.push((*wavy, ids.clone())),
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
        let spot_start = self.spots.len();
        for item in &unit.items {
            self.out.push((self.col, transform(item, 1.0, 0.0, top)));
        }
        for &(r, span) in &unit.spots {
            self.spots
                .push((self.col, em_cell(r.x, r.y + top, r.width), span));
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
        self.line.push((start, spot_start, unit));
    }

    /// 推出：把本列末尾的「正文字 + 其后的标点」移到下一列。本列会变空时不推（挂边）。
    fn pull_back(&mut self) -> bool {
        let Some(k) = self.line.iter().rposition(|(_, _, u)| !u.is_punct) else {
            return false;
        };
        if k == 0 {
            return false;
        }
        self.out.truncate(self.line[k].0);
        self.spots.truncate(self.line[k].1);
        let tail: Vec<Unit> = self.line.drain(k..).map(|(_, _, u)| u).collect();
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
        let item = Item::Mark(judou_for(self.judou, a.origin, a.size, filled, self.gap));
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
                if let Some(span) = small.span {
                    self.spots
                        .push((self.col, em_cell(origin.x, origin.y, JIAZHU_SIZE), span));
                }
                if let Some(filled) = small.mark {
                    self.out.push((
                        self.col,
                        Item::Mark(judou_for(self.judou, origin, JIAZHU_SIZE, filled, self.gap)),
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

    fn insert(&mut self, items: &[Item], spots: &[(Rect, Span)]) {
        if self.y + HALF > self.cap + EPS {
            self.next_column();
        }
        for item in items {
            self.out.push((self.col, transform(item, 1.0, 0.0, self.y)));
        }
        for &(r, span) in spots {
            self.spots
                .push((self.col, em_cell(r.x, r.y + self.y, r.width), span));
        }
        self.used = true;
        self.line.clear();
    }
}

/// 一段书名线（版框坐标，`x` 为线的中轴、`y0..y1` 自上而下）：波浪线拆成首尾相接的圆头短线段。
fn title_line(wavy: bool, x: f32, y0: f32, y1: f32, font: f32, color: Color) -> Vec<Item> {
    let width = TITLE_LINE_WIDTH * font;
    let seg = |from: Point, to: Point| {
        Item::Stroke(Stroke {
            from,
            to,
            width,
            color,
        })
    };
    if !wavy {
        return vec![seg(pt(x, y0), pt(x, y1))];
    }
    let wave = TITLE_WAVE_LENGTH * font;
    let steps = ((y1 - y0) / wave * 12.0).ceil().max(2.0) as usize;
    let at = |i: usize| {
        let y = y0 + (y1 - y0) * i as f32 / steps as f32;
        let phase = (y - y0) / wave * std::f32::consts::TAU;
        pt(x + TITLE_WAVE_AMPLITUDE * font * phase.sin(), y)
    };
    (0..steps).map(|i| seg(at(i), at(i + 1))).collect()
}

fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// 行距（`row_pitch`）拉开：em 空间里的 y 按 `k = row_pitch / font_size` 放大**中心**，
/// 字形、圈点、线段、多边形自身不变形。正文字（格高 1）落到 `k·行号 + (k-1)/2`，即步进内上下居中；
/// 格线 `y = 行号` 落到上下两字字缝的正中。`k = 1` 时调用方不调用，输出逐位不变。
fn stretch(item: &Item, k: f32) -> Item {
    let shift = |center: f32| (k - 1.0) * center;
    match item {
        Item::Glyph(g) => Item::Glyph(Glyph {
            origin: pt(g.origin.x, g.origin.y + shift(g.origin.y + g.size / 2.0)),
            ..g.clone()
        }),
        Item::Mark(m) => Item::Mark(Mark {
            center: pt(m.center.x, k * m.center.y),
            ..*m
        }),
        Item::Stroke(st) => {
            let dy = shift((st.from.y + st.to.y) / 2.0);
            Item::Stroke(Stroke {
                from: pt(st.from.x, st.from.y + dy),
                to: pt(st.to.x, st.to.y + dy),
                ..st.clone()
            })
        }
        Item::Polygon(pg) => {
            let n = pg.points.len().max(1) as f32;
            let dy = shift(pg.points.iter().map(|q| q.y).sum::<f32>() / n);
            Item::Polygon(Polygon {
                points: pg.points.iter().map(|q| pt(q.x, q.y + dy)).collect(),
                ..pg.clone()
            })
        }
        Item::Stamp(st) => Item::Stamp(crate::Stamp {
            center: pt(st.center.x, k * st.center.y),
            ..st.clone()
        }),
    }
}

/// 与 [`stretch`] 同一规则拉开一个 em 字格（按中心平移，大小不变）。
fn stretch_rect(r: Rect, k: f32) -> Rect {
    Rect {
        y: r.y + (k - 1.0) * (r.y + r.height / 2.0),
        ..r
    }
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
            stroke_width: m.stroke_width.map(|w| w * s),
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

/// 二级篇题的 `◎` 圈记：占一个字格，外圈细描边 + 内圈实心点，颜色由 `color` 定。
fn subheading_circle(color: Color) -> Unit {
    let ring = Mark {
        color,
        ..Mark::ring(pt(0.5, 0.5), SUB_RING_RADIUS, SUB_RING_STROKE)
    };
    let dot = Mark {
        color,
        ..Mark::new(pt(0.5, 0.5), SUB_DOT_RADIUS, true)
    };
    Unit {
        items: vec![Item::Mark(ring), Item::Mark(dot)],
        advance: 1.0,
        lead: 0.0,
        shape: PunctShape::Other,
        is_punct: false,
        glyph_id: None,
        spots: Vec::new(),
    }
}

fn is_byline(inlines: &[Inline]) -> bool {
    !inlines.is_empty() && inlines.iter().all(|i| matches!(i, Inline::Jiazhu(_)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Heading,
    Subheading,
    Byline,
    Paragraph,
    Colophon,
}

impl BookSpec {
    /// 直接排一份 [`Document`]，返回每页一份显示列表（至少一页）。规则见模块文档。
    pub fn layout_document(&self, doc: &Document, options: &LayoutOptions) -> Vec<DisplayList> {
        self.place_document(doc, options).pages
    }

    /// 同 [`Self::layout_document`]，另外返回锚点与批注的位置（`source_map` 为空）。
    pub fn place_document(&self, doc: &Document, options: &LayoutOptions) -> DocumentLayout {
        self.place_spanned(doc, None, options)
    }

    /// 同 [`Self::place_document`]；给了 [`crate::parse_with_spans`] 的位置时，
    /// 另外填 [`DocumentLayout::source_map`]（每个排出来的字在源文本里的字节区间）。
    pub fn place_spanned(
        &self,
        doc: &Document,
        spans: Option<&DocumentSpans>,
        options: &LayoutOptions,
    ) -> DocumentLayout {
        let font = self.grid.font_size;
        let cap = self.grid.rows() as f32;
        let mut tk = Tokenizer {
            options: *options,
            gap: -self.grid.column_inset() / font,
            next_id: 0,
            open_title: None,
            open_name: None,
        };
        let mut placer = Placer::new(cap);
        placer.judou = options.judou;
        placer.gap = tk.gap;
        // 行距倍数：1 时不拉开（逐位保持旧输出）
        let k = self.grid.row_step() / font;
        let stretched = (k - 1.0).abs() > f32::EPSILON;
        let mut prev: Option<Kind> = None;
        let leaf_cols = (self.halves() * self.grid.columns as usize).max(1);
        let indent_of = |cells: u32| (cells as f32).min(cap - 1.0).max(0.0);
        for (index, block) in doc.blocks.iter().enumerate() {
            let bs = spans.and_then(|s| s.blocks.get(index));
            let inline_spans = bs.map(|b| b.inlines.as_slice());
            let kind = match block {
                Block::Heading(title) => {
                    placer.start_block(indent_of(options.heading_indent));
                    placer.run(&tk.text(title, bs.map_or(&[][..], |b| b.chars.as_slice())));
                    placer.indent = 0.0;
                    Kind::Heading
                }
                Block::Subheading(title) => {
                    placer.start_block(indent_of(options.subheading_indent));
                    if let Some(color) = options.subheading_mark {
                        let unit = subheading_circle(color);
                        placer.run(&[Tok::Body(unit)]);
                    }
                    placer.run(&tk.text(title, bs.map_or(&[][..], |b| b.chars.as_slice())));
                    placer.indent = 0.0;
                    Kind::Subheading
                }
                Block::Paragraph(inlines) if is_byline(inlines) => {
                    let smalls: Vec<Small> = inlines
                        .iter()
                        .enumerate()
                        .flat_map(|(k, i)| match i {
                            Inline::Jiazhu(text) => {
                                let chars = inline_spans
                                    .and_then(|s| s.get(k))
                                    .map_or(&[][..], |s| s.chars.as_slice());
                                tk.smalls(text, chars)
                            }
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
                    placer.run(&tk.inlines(inlines, inline_spans));
                    Kind::Paragraph
                }
                Block::Colophon(inlines) => {
                    let indent = indent_of(options.colophon_indent);
                    if options.colophon_left_end && prev != Some(Kind::Colophon) {
                        // 连续的卷尾题 / 落款各占一列，整体靠最左；正文已占到那里就顺延到下一叶
                        let run = doc.blocks[index..]
                            .iter()
                            .take_while(|b| matches!(b, Block::Colophon(_)))
                            .count()
                            .min(leaf_cols);
                        let mut leaf = placer.next_free_col() / leaf_cols;
                        while (leaf + 1) * leaf_cols - run < placer.next_free_col() {
                            leaf += 1;
                        }
                        placer.indent = indent;
                        placer.jump_to((leaf + 1) * leaf_cols - run);
                    }
                    placer.start_block(indent);
                    placer.run(&tk.inlines(inlines, inline_spans));
                    placer.indent = 0.0;
                    Kind::Colophon
                }
            };
            prev = Some(kind);
        }

        let note_chars = |text: &str, spans: &[Span]| -> (Vec<NoteChar>, Vec<Option<Span>>) {
            tk.smalls(text, spans)
                .into_iter()
                .map(|s| ((s.ch, s.mark), s.span))
                .unzip()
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
            let mut sides: Vec<SideNote> = Vec::new();
            let mut side_spans: Vec<Vec<Option<Span>>> = Vec::new();
            for (kind, text, ids, spans) in &placer.notes {
                if *kind != NoteKind::Side {
                    continue;
                }
                let Some((col, y)) = ids
                    .clone()
                    .find_map(|id| placer.glyphs.get(id).copied().flatten())
                else {
                    continue;
                };
                let (chars, char_spans) = note_chars(text, spans);
                sides.push(SideNote { col, y, chars });
                side_spans.push(char_spans);
            }
            let mut trace: Vec<NoteTrace> = Vec::new();
            let items = notes::place_side(&sides, &mut occupied, &side, tk.gap, cap, &mut trace);
            placer.out.extend(items);
            for t in trace {
                if let Some(&Some(span)) = side_spans.get(t.note).and_then(|s| s.get(t.ch)) {
                    placer.spots.push((t.at, t.rect, span));
                }
            }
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
            let item = if stretched { &stretch(item, k) } else { item };
            pages[page].items.push(transform(item, font, ox, oy));
        }
        if let Some(color) = options.title_lines {
            // 字格上缘按正文同一规则拉开：top' = k·y + (k − 1)/2
            let top = |y: f32| {
                if stretched {
                    k * y + (k - 1.0) / 2.0
                } else {
                    y
                }
            };
            let room = self.grid.column_inset() / font;
            for (wavy, ids) in &placer.lines {
                let cells: Vec<(usize, f32)> = ids
                    .clone()
                    .filter_map(|id| placer.glyphs.get(id).copied().flatten())
                    .collect();
                for run in cells.chunk_by(|a, b| a.0 == b.0) {
                    let (col, first) = run[0];
                    let last = run[run.len() - 1].1;
                    let (page, ox, oy) = origin(col);
                    let x = ox + font * (1.0 + TITLE_LINE_OFFSET.min(room * 0.45));
                    let y0 = oy + font * (top(first) + TITLE_LINE_INSET);
                    let y1 = oy + font * (top(last) + 1.0 - TITLE_LINE_INSET);
                    pages[page]
                        .items
                        .extend(title_line(*wavy, x, y0, y1, font, color));
                }
            }
        }
        let mut source_map: Vec<GlyphSpot> = placer
            .spots
            .iter()
            .map(|&(col, r, span)| {
                let (page, ox, oy) = origin(col);
                let r = if stretched { stretch_rect(r, k) } else { r };
                GlyphSpot {
                    page,
                    bounds: Rect {
                        x: ox + r.x * font,
                        y: oy + r.y * font,
                        width: r.width * font,
                        height: r.height * font,
                    },
                    span,
                }
            })
            .collect();
        // 锚点与批注锚字都是「字格上缘」：按正文字格同一规则拉开
        let at = |col: usize, y: f32| {
            let (page, ox, oy) = origin(col);
            let y = if stretched {
                y + (k - 1.0) * (y + 0.5)
            } else {
                y
            };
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
            .map(|(kind, text, ids, _)| NoteSpot {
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
        let note_spans: Vec<Vec<Span>> = placer.notes.iter().map(|n| n.3.clone()).collect();
        source_map.extend(self.place_margin_notes(
            &mut pages,
            &notes,
            &note_spans,
            &options.notes,
            &note_chars,
        ));
        DocumentLayout {
            pages,
            anchors,
            notes,
            source_map,
        }
    }

    /// 眉批排天头、脚注排地脚，各自防重叠。
    fn place_margin_notes(
        &self,
        pages: &mut [DisplayList],
        spots: &[NoteSpot],
        note_spans: &[Vec<Span>],
        options: &NoteOptions,
        note_chars: &NoteCharsFn,
    ) -> Vec<GlyphSpot> {
        let mut source_map = Vec::new();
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
            let mut list: Vec<MarginNote> = Vec::new();
            let mut list_spans: Vec<Vec<Option<Span>>> = Vec::new();
            for (index, spot) in spots.iter().enumerate() {
                if spot.kind != kind {
                    continue;
                }
                let Some(&(page, rect)) = spot.targets.first() else {
                    continue;
                };
                let half = (1..self.halves())
                    .rev()
                    .find(|&h| rect.x >= self.half_right(h) - EPS)
                    .unwrap_or(0);
                let lo = self.half_right(half);
                let spans = note_spans.get(index).map_or(&[][..], |s| s.as_slice());
                let (chars, char_spans) = note_chars(&spot.text, spans);
                list.push(MarginNote {
                    page,
                    center: rect.x + rect.width / 2.0,
                    bounds: (lo, lo + half_w),
                    chars,
                });
                list_spans.push(char_spans);
            }
            let mut trace: Vec<NoteTrace> = Vec::new();
            for (page, item) in notes::place_margin(&list, area, &style, font, &mut trace) {
                if let Some(list) = pages.get_mut(page) {
                    list.items.push(item);
                }
            }
            for t in trace {
                if let Some(&Some(span)) = list_spans.get(t.note).and_then(|s| s.get(t.ch)) {
                    source_map.push(GlyphSpot {
                        page: t.at,
                        bounds: t.rect,
                        span,
                    });
                }
            }
        }
        source_map
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::{FrameStyle, RulingKind, RulingSpec};
    use crate::source::{parse, parse_with_spans};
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
                frame_color: None,
                line_color: None,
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

    // ———————————————————————— 源文本映射（SourceMap） ————————————————————————

    fn spanned(rows: u32, src: &str, opts: LayoutOptions) -> DocumentLayout {
        let (doc, spans) = crate::source::parse_with_spans(src).unwrap();
        book(rows).place_spanned(&doc, Some(&spans), &opts)
    }

    fn mapped_opts() -> LayoutOptions {
        LayoutOptions::new(PunctMode::Judou)
            .with_revision(RevisionMode::Annotated)
            .with_notes(NoteOptions::all())
    }

    /// 每个字格都压在一个同字的 Glyph 上（位置、字号一致），且字取自源文本的那一段。
    fn assert_spots_sit_on_glyphs(layout: &DocumentLayout, src: &str) {
        assert!(!layout.source_map.is_empty());
        for spot in &layout.source_map {
            let raw = &src[spot.span.start..spot.span.end];
            let ch = raw.chars().last().unwrap();
            let page = &layout.pages[spot.page];
            let hit = page.glyphs().any(|g| {
                close(g.origin.x, spot.bounds.x)
                    && close(g.origin.y, spot.bounds.y)
                    && close(g.size, spot.bounds.width)
                    && g.ch == punct::vertical_form(ch)
            });
            assert!(hit, "字格 {spot:?}（{raw}）下面没有对应的字");
        }
    }

    fn spot_of<'a>(layout: &'a DocumentLayout, src: &str, text: &str) -> &'a GlyphSpot {
        layout
            .source_map
            .iter()
            .find(|s| &src[s.span.start..s.span.end] == text)
            .unwrap_or_else(|| panic!("找不到「{text}」的字格"))
    }

    const MIXED: &str = "甲{{乙丙}}[丁>戊]己[>庚][辛>]子{侧:壬}丑{眉:癸}寅{脚:卯}";

    #[test]
    fn source_map_covers_body_jiazhu_revisions_and_notes() {
        let layout = spanned(8, MIXED, mapped_opts());
        assert_spots_sit_on_glyphs(&layout, MIXED);
        // 正文、夹注、原字与旁注改字、增补、删除、侧批、眉批、脚注都有字格
        for ch in [
            "甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "子", "壬", "丑", "癸", "寅", "卯",
        ] {
            spot_of(&layout, MIXED, ch);
        }
        // 夹注小字、旁注改字是小字格；眉批在版框之上，脚注在页高之下
        assert!(spot_of(&layout, MIXED, "乙").bounds.width < 10.0);
        assert!(spot_of(&layout, MIXED, "戊").bounds.width < 10.0);
        assert!(close(spot_of(&layout, MIXED, "甲").bounds.width, 10.0));
        assert!(spot_of(&layout, MIXED, "癸").bounds.y < 0.0);
        let page_h = book(8).page_size().1;
        assert!(spot_of(&layout, MIXED, "卯").bounds.y > page_h);
    }

    #[test]
    fn clean_revision_maps_only_the_revised_side() {
        let layout = spanned(8, MIXED, normal().with_notes(NoteOptions::all()));
        assert_spots_sit_on_glyphs(&layout, MIXED);
        spot_of(&layout, MIXED, "戊");
        spot_of(&layout, MIXED, "庚");
        for gone in ["丁", "辛"] {
            assert!(
                !layout
                    .source_map
                    .iter()
                    .any(|s| &MIXED[s.span.start..s.span.end] == gone),
                "净本不该给「{gone}」记字格"
            );
        }
    }

    #[test]
    fn source_map_follows_pull_back_and_page_breaks() {
        // 每列 3 格、每叶 2 半叶 × 3 列：避头推出与跨叶都要跟着走
        let src =
            "天地玄，黃宇宙洪荒。日月盈昃，辰宿列張。寒來暑往，秋收冬藏。閏餘成歲，律呂調陽。";
        let layout = spanned(3, src, normal());
        assert!(layout.pages.len() > 1);
        assert_spots_sit_on_glyphs(&layout, src);
        assert!(layout.source_map.iter().any(|s| s.page == 1));
        // 标点也有字格（现代标点占格）
        assert_eq!(layout.source_map.len(), src.chars().count());
    }

    #[test]
    fn the_golden_sample_maps_every_preset() {
        let src = include_str!("../../../samples/xinjing.txt");
        for opts in [
            mapped_opts(),
            normal().with_notes(NoteOptions::hidden().show(false, false, true)),
            LayoutOptions::new(PunctMode::None),
        ] {
            assert_spots_sit_on_glyphs(&spanned(10, src, opts), src);
        }
    }

    #[test]
    fn spot_at_hits_cells_and_prefers_small_glyphs() {
        let layout = spanned(8, MIXED, mapped_opts());
        let jia = spot_of(&layout, MIXED, "甲");
        let center = |s: &GlyphSpot| Point {
            x: s.bounds.x + s.bounds.width / 2.0,
            y: s.bounds.y + s.bounds.height / 2.0,
        };
        assert_eq!(layout.spot_at(jia.page, center(jia)), Some(jia));
        let yi = spot_of(&layout, MIXED, "乙");
        assert_eq!(layout.spot_at(yi.page, center(yi)), Some(yi));
        let wu = spot_of(&layout, MIXED, "戊");
        assert_eq!(layout.spot_at(wu.page, center(wu)), Some(wu));
        assert_eq!(layout.spot_at(jia.page, Point { x: -50.0, y: -50.0 }), None);
        assert_eq!(layout.spot_at(jia.page + 9, center(jia)), None);
    }

    #[test]
    fn spots_for_range_covers_every_overlapping_glyph() {
        let layout = spanned(8, MIXED, mapped_opts());
        let at = |t: &str| MIXED.find(t).unwrap();
        let spots = layout.spots_for_range(at("甲"), at("乙") + "乙".len());
        let texts: Vec<&str> = spots
            .iter()
            .map(|s| &MIXED[s.span.start..s.span.end])
            .collect();
        assert!(texts.contains(&"甲") && texts.contains(&"乙"), "{texts:?}");
        // collapsed
        assert_eq!(
            layout
                .spots_for_range(at("戊"), at("戊"))
                .into_iter()
                .map(|s| &MIXED[s.span.start..s.span.end])
                .collect::<Vec<_>>(),
            layout
                .spot_for_offset(at("戊"))
                .into_iter()
                .map(|s| &MIXED[s.span.start..s.span.end])
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn spot_for_offset_finds_the_char_or_the_one_before() {
        let layout = spanned(8, MIXED, mapped_opts());
        let at = |text: &str| MIXED.find(text).unwrap();
        let text_of = |s: Option<&GlyphSpot>| s.map(|s| &MIXED[s.span.start..s.span.end]);
        assert_eq!(text_of(layout.spot_for_offset(0)), Some("甲"));
        assert_eq!(text_of(layout.spot_for_offset(at("乙"))), Some("乙"));
        assert_eq!(text_of(layout.spot_for_offset(at("戊"))), Some("戊"));
        assert_eq!(text_of(layout.spot_for_offset(at("壬"))), Some("壬"));
        // 光标在标记 `{{` 上：退到前面的「甲」
        assert_eq!(text_of(layout.spot_for_offset(at("{{"))), Some("甲"));
        // 文末：最后一个字
        assert_eq!(text_of(layout.spot_for_offset(MIXED.len())), Some("卯"));
    }

    #[test]
    fn place_document_leaves_the_source_map_empty_and_pages_unchanged() {
        let (doc, spans) = crate::source::parse_with_spans(MIXED).unwrap();
        let plain = book(8).place_document(&doc, &mapped_opts());
        let mapped = book(8).place_spanned(&doc, Some(&spans), &mapped_opts());
        assert!(plain.source_map.is_empty());
        assert_eq!(plain.pages, mapped.pages);
        assert_eq!(plain.notes, mapped.notes);
    }

    fn hollow() -> LayoutOptions {
        LayoutOptions::new(PunctMode::Judou).with_judou(JudouStyle::HollowRing)
    }

    #[test]
    fn hollow_rings_replace_every_dot_and_stay_inside_the_right_ruling() {
        let src =
            "天地，玄黃。宇宙洪荒，日月盈昃、辰宿列張。寒來暑往{{秋收冬藏。}}閏餘成歲；律呂調陽。";
        let pages = lay(4, src, hollow());
        let mut count = 0;
        for page in &pages {
            let (w, h) = page.size.unwrap();
            let lines: Vec<f32> = page
                .strokes()
                .filter(|s| close(s.from.x, s.to.x))
                .map(|s| s.from.x)
                .collect();
            for m in page.marks() {
                count += 1;
                assert!(!m.filled, "细朱圈一律空心");
                assert_eq!(m.color, Color::Vermilion);
                let stroke = m.stroke_width.expect("细朱圈自带描边宽");
                assert!(stroke < 0.25 * m.radius, "描边要细");
                assert!(m.radius <= 0.13 * 10.0 + EPS);
                // 不越过右侧最近的界行 / 版框线
                let right = lines
                    .iter()
                    .copied()
                    .filter(|&x| x <= m.center.x)
                    .fold(f32::MIN, f32::max);
                assert!(m.center.x - m.radius > right, "{m:?} 压到右界行 {right}");
                assert!(m.center.x + m.radius < w && m.center.y + m.radius < h);
                assert!(m.center.x - m.radius > 0.0 && m.center.y - m.radius > 0.0);
            }
        }
        assert!(count >= 8, "{count}");
        // 经典画法不受影响：读仍是实心点
        assert!(
            lay(4, src, LayoutOptions::new(PunctMode::Judou))
                .iter()
                .flat_map(|p| p.marks())
                .any(|m| m.filled && m.stroke_width.is_none())
        );
    }

    #[test]
    fn row_pitch_spreads_document_glyphs_and_rings_sit_in_the_gap() {
        let spec = BookSpec::new(
            PageSpec::new(3, 4, 10.0)
                .with_column_pitch(12.0)
                .with_row_pitch_em(1.1),
        )
        .with_ruling(book(4).ruling)
        .with_padding(2.0);
        // 版框厚 6、留白 2：页高 4 × 11 + 4 + 12 = 60
        assert!(close(spec.page_size().1, 60.0));
        let doc = parse("天地，玄黃。").unwrap();
        let pages = spec.layout_document(&doc, &hollow());
        let glyphs: Vec<&Glyph> = pages[0].glyphs().filter(|g| g.size == 10.0).collect();
        assert_eq!(glyphs.len(), 4);
        // 首字在步进内居中：8 + 0.5；之后每字步进 11
        assert!(close(glyphs[0].origin.y, 8.5));
        assert!(
            glyphs
                .windows(2)
                .all(|w| close(w[1].origin.y - w[0].origin.y, 11.0))
        );
        let marks: Vec<_> = pages[0].marks().collect();
        assert_eq!(marks.len(), 2);
        // 「地」后的圈落在「地」「玄」两字的字缝正中
        let (di, xuan) = (glyphs[1], glyphs[2]);
        let mid = (di.origin.y + di.size + xuan.origin.y) / 2.0;
        assert!(close(marks[0].center.y, mid), "{:?} vs {mid}", marks[0]);
        // 默认行距（1em）逐位不变
        let plain = book(4).layout_document(&doc, &hollow());
        let again = BookSpec::new(
            PageSpec::new(3, 4, 10.0)
                .with_column_pitch(12.0)
                .with_row_pitch_em(1.0),
        )
        .with_ruling(book(4).ruling)
        .with_padding(2.0)
        .layout_document(&doc, &hollow());
        assert_eq!(plain, again);
    }
    // ---- 阶段 B2：古籍体例 ----

    /// 筒子页：每半叶 3 列、中间版心，一叶 6 列。
    fn spread_lay(rows: u32, src: &str, opts: LayoutOptions) -> Vec<DisplayList> {
        book(rows)
            .spread(BanxinSpec::new(16.0, "經"))
            .layout_document(&parse(src).unwrap(), &opts)
    }

    fn titled() -> LayoutOptions {
        LayoutOptions::new(PunctMode::Judou).with_title_lines(Color::Vermilion)
    }

    /// 本页所有朱色书名线 / 专名线线段（不含句读、版框）。
    fn title_strokes(page: &DisplayList) -> Vec<&Stroke> {
        page.strokes()
            .filter(|s| s.color == Color::Vermilion && close(s.width, TITLE_LINE_WIDTH * 10.0))
            .collect()
    }

    #[test]
    fn title_marks_are_invisible_unless_title_lines_are_on() {
        let opts = LayoutOptions::new(PunctMode::Judou);
        let plain = lay(8, "讀通鑑見林甫", opts);
        let marked = lay(8, "讀《通鑑》見_林甫_", opts);
        assert_eq!(plain, marked, "关闭时 `《》` 照句读删除、`_` 不占格也不画");
    }

    #[test]
    fn modern_mode_keeps_vertical_book_title_brackets() {
        let p = &lay(8, "讀《通鑑》見_林甫_", normal())[0];
        assert_eq!(p.text(), "讀︽通鑑︾見林甫");
        assert!(title_strokes(p).is_empty());
    }

    #[test]
    fn book_title_becomes_a_wavy_line_left_of_the_glyphs_without_cells() {
        let p = &lay(8, "讀《通鑑》見", titled())[0];
        assert_eq!(p.text(), "讀通鑑見", "書名號不占格");
        assert_eq!(cell(find(p, '見')), (0, 3.0));
        let lines = title_strokes(p);
        assert!(lines.len() > 4, "波浪线由多段组成");
        let (top, bottom) = (find(p, '通').origin.y, find(p, '鑑').origin.y + 10.0);
        let left = find(p, '通').origin.x + 10.0;
        let xs: Vec<f32> = lines.iter().flat_map(|s| [s.from.x, s.to.x]).collect();
        assert!(xs.iter().any(|x| *x > left + 0.45 + EPS), "确实起伏");
        for s in &lines {
            for q in [s.from, s.to] {
                // 紧贴字格左缘，留在左界行（列距 12、字 10：界行在字格左缘外 1 处）之内
                assert!(q.x > left && q.x < left + 1.0 - 0.1, "x = {}", q.x);
                assert!(q.y > top && q.y < bottom, "只覆盖书名二字");
            }
        }
    }

    #[test]
    fn proper_name_is_one_straight_line_and_distinct_from_the_wave() {
        let p = &lay(8, "曰_林甫_之爲", titled())[0];
        assert_eq!(p.text(), "曰林甫之爲");
        let lines = title_strokes(p);
        assert_eq!(lines.len(), 1);
        let line = lines[0];
        assert!(close(line.from.x, line.to.x), "直线");
        assert!(close(line.from.y, find(p, '林').origin.y + 0.6));
        assert!(close(line.to.y, find(p, '甫').origin.y + 10.0 - 0.6));
    }

    #[test]
    fn title_line_breaks_at_the_column_foot_and_continues_at_the_next_top() {
        // 每列 4 字：「讀書通鑑」排满首列，「紀事」续到第二列
        let p = &lay(4, "讀書《通鑑紀事》本末", titled())[0];
        assert_eq!(cell(find(p, '鑑')), (0, 3.0));
        assert_eq!(cell(find(p, '紀')), (1, 0.0));
        let lines = title_strokes(p);
        let in_col = |c: usize| {
            let left = 7.0 + 12.0 * c as f32 + 10.0;
            lines
                .iter()
                .filter(|s| s.from.x > left && s.from.x < left + 1.0)
                .collect::<Vec<_>>()
        };
        let (first, second) = (in_col(0), in_col(1));
        assert!(!first.is_empty() && !second.is_empty());
        assert_eq!(first.len() + second.len(), lines.len());
        let max_y = first
            .iter()
            .map(|s| s.to.y.max(s.from.y))
            .fold(0.0, f32::max);
        let min_y = second
            .iter()
            .map(|s| s.to.y.min(s.from.y))
            .fold(f32::MAX, f32::min);
        assert!(
            max_y < find(p, '鑑').origin.y + 10.0,
            "首列在末字底端前断开"
        );
        assert!(min_y > find(p, '紀').origin.y, "次列从首字顶端续画");
        assert!(min_y < find(p, '紀').origin.y + 1.0);
    }

    #[test]
    fn title_line_follows_the_row_pitch() {
        let book = BookSpec::new(
            PageSpec::new(3, 8, 10.0)
                .with_column_pitch(15.5)
                .with_row_pitch(11.0),
        );
        let p = &book.layout_document(&parse("讀_林甫_").unwrap(), &titled())[0];
        let line = title_strokes(p)[0];
        let (lin, fu) = (find(p, '林'), find(p, '甫'));
        assert!(close(line.from.y, lin.origin.y + 0.6));
        assert!(close(line.to.y, fu.origin.y + 10.0 - 0.6));
    }

    #[test]
    fn source_map_stays_exact_when_title_brackets_and_name_marks_are_dropped() {
        let src = "初，讀《通鑑》見_林甫_。";
        let layout = book(8).place_spanned(
            &parse_with_spans(src).unwrap().0,
            Some(&parse_with_spans(src).unwrap().1),
            &titled(),
        );
        assert_eq!(
            layout.source_map.len(),
            7,
            "初讀通鑑見林甫：标记与标点都不进映射"
        );
        for spot in &layout.source_map {
            let ch = src[spot.span.start..spot.span.end].chars().next().unwrap();
            assert!(!"《》_，。".contains(ch), "区间不落在标记上");
        }
        let p = &layout.pages[0];
        for g in big(p) {
            let spot = layout
                .source_map
                .iter()
                .find(|s| s.bounds.x == g.origin.x && s.bounds.y == g.origin.y)
                .unwrap();
            assert_eq!(&src[spot.span.start..spot.span.end], g.ch.to_string());
        }
    }

    #[test]
    fn heading_and_subheading_default_to_flush_top_without_a_circle() {
        let p = &lay(8, "# 卷一\n\n## 篇題\n\n天地", normal())[0];
        assert_eq!(cell(find(p, '卷')), (0, 0.0));
        assert_eq!(cell(find(p, '篇')), (1, 0.0));
        assert_eq!(p.marks().count(), 0, "现代本：清爽标题，没有圈记");
    }

    #[test]
    fn heading_starts_low_and_the_text_still_takes_the_next_column() {
        let opts = normal().with_heading_indent(2);
        let p = &lay(8, "# 心經\n\n觀自在", opts)[0];
        assert_eq!(cell(find(p, '心')), (0, 2.0));
        assert_eq!(cell(find(p, '經')), (0, 3.0));
        assert_eq!(cell(find(p, '觀')), (1, 0.0), "正文不受卷首题缩进影响");
    }

    #[test]
    fn heading_indent_continues_on_wrapped_columns_and_is_capped() {
        let p = &lay(4, "# 一二三四\n\n正", normal().with_heading_indent(2))[0];
        assert_eq!(cell(find(p, '一')), (0, 2.0));
        assert_eq!(cell(find(p, '三')), (1, 2.0));
        assert_eq!(cell(find(p, '正')), (2, 0.0));
        // 缩进不超过一列：至少留一格
        let p = &lay(4, "# 一", normal().with_heading_indent(99))[0];
        assert_eq!(cell(find(p, '一')), (0, 3.0));
    }

    #[test]
    fn subheading_draws_a_vermilion_double_circle_before_the_title() {
        let opts = normal().with_subheading(1, Some(Color::Vermilion));
        let p = &lay(8, "## 篇題\n\n天地", opts)[0];
        // 低一格：◎ 占第 1 格，题自第 2 格起
        assert_eq!(cell(find(p, '篇')), (0, 2.0));
        assert_eq!(cell(find(p, '題')), (0, 3.0));
        assert_eq!(cell(find(p, '天')), (1, 0.0));
        let marks: Vec<_> = p.marks().collect();
        assert_eq!(marks.len(), 2, "外圈 + 内点");
        assert!(marks.iter().all(|m| m.color == Color::Vermilion));
        let (ring, dot) = (marks[0], marks[1]);
        assert!(!ring.filled && ring.stroke_width.is_some());
        assert!(dot.filled && dot.radius < ring.radius);
        // 同心，落在第 1 格正中（字格 x 7..17、y 18..28）
        assert_eq!(ring.center, dot.center);
        assert!(close(ring.center.x, 12.0) && close(ring.center.y, 23.0));
        assert!(ring.radius < 5.0, "圈不出格");
    }

    #[test]
    fn subheading_circle_can_be_crimson_and_flush_top() {
        let opts = normal().with_subheading(0, Some(Color::Crimson));
        let p = &lay(8, "## 篇", opts)[0];
        assert_eq!(cell(find(p, '篇')), (0, 1.0));
        assert!(p.marks().all(|m| m.color == Color::Crimson));
        assert_eq!(p.marks().count(), 2);
    }

    #[test]
    fn subheading_circle_follows_the_row_pitch() {
        let tall = BookSpec::new(
            PageSpec::new(3, 8, 10.0)
                .with_column_pitch(12.0)
                .with_row_pitch(11.0),
        );
        let opts = normal().with_subheading(0, Some(Color::Vermilion));
        let p = &tall.layout_document(&parse("## 篇").unwrap(), &opts)[0];
        let (glyph, ring) = (find(p, '篇'), p.marks().next().unwrap());
        // 圈心与下一格字心同轴：圈是第 0 格、字是第 1 格，相隔一个行距
        let step = glyph.origin.y + 5.0 - ring.center.y;
        assert!(close(step, 11.0), "{step}");
    }

    /// 最左一列的 x（引擎坐标 x 向左增长，所以是最大值）。
    fn leftmost_x(page: &DisplayList) -> f32 {
        page.glyphs().map(|g| g.origin.x).fold(f32::MIN, f32::max)
    }

    /// 正文字（字号 10）所在的列序号：自右向左 0、1、2……，跨版心的筒子页也适用。
    fn col_of(page: &DisplayList, ch: char) -> usize {
        let mut xs: Vec<f32> = big(page).iter().map(|g| g.origin.x).collect();
        xs.sort_by(|a, b| a.total_cmp(b));
        xs.dedup_by(|a, b| close(*a, *b));
        let x = find(page, ch).origin.x;
        xs.iter().position(|&v| close(v, x)).unwrap()
    }

    #[test]
    fn colophon_left_end_goes_to_the_last_column_of_the_leaf() {
        let src = "# 題\n\n天地\n\n> 卷一終";
        let flow = &spread_lay(8, src, normal())[0];
        // 默认：紧接正文另起一列，列序 2
        assert_eq!(cell(find(flow, '卷')), (2, 4.0));
        let pages = spread_lay(8, src, normal().with_colophon_left_end());
        assert_eq!(pages.len(), 1);
        let p = &pages[0];
        let end = find(p, '卷');
        assert!(close(end.origin.x, leftmost_x(p)), "最左列");
        assert_eq!(
            col_of(p, '卷'),
            2,
            "只有三列有字：题、正文、卷尾题（版心列不计）"
        );
        assert!(end.origin.x > find(p, '地').origin.x + 12.0 * 2.0);
        // 仍低四格（colophon_indent 默认 4）
        assert!(close(end.origin.y, 8.0 + 4.0 * 10.0));
        assert_eq!(p.text().matches("卷一終").count(), 1, "不丢字");
    }

    #[test]
    fn colophon_left_end_defers_to_the_next_leaf_when_the_body_reaches_the_last_column() {
        // 每列 4 字：题占第 0 列，20 字正文占第 1～5 列 → 末列已用，卷尾题顺延到下一叶的最左列
        let body: String = "天".repeat(20);
        let src = format!("# 題\n\n{body}\n\n> 終");
        let pages = spread_lay(
            4,
            &src,
            normal().with_colophon_left_end().with_colophon_indent(1),
        );
        assert_eq!(pages.len(), 2);
        assert!(!pages[0].text().contains('終'));
        let end = find(&pages[1], '終');
        assert!(close(end.origin.x, leftmost_x(&pages[1])));
        assert!(close(end.origin.y, 8.0 + 10.0));
        // 正文未占到末列时不顺延：19 字只到第 5 列开头…… 用 15 字（第 1～4 列）验证同叶
        let body: String = "天".repeat(15);
        let src = format!("# 題\n\n{body}\n\n> 終");
        let pages = spread_lay(
            4,
            &src,
            normal().with_colophon_left_end().with_colophon_indent(1),
        );
        assert_eq!(pages.len(), 1);
        assert!(close(find(&pages[0], '終').origin.x, leftmost_x(&pages[0])));
    }

    #[test]
    fn consecutive_colophons_end_flush_left_one_column_each() {
        let src = "天\n\n> 卷一終\n> 淳熙敘";
        let pages = spread_lay(8, src, normal().with_colophon_left_end());
        let p = &pages[0];
        let (tail, sign) = (find(p, '卷'), find(p, '熙'));
        assert!(close(sign.origin.x, leftmost_x(p)), "落款在最左列");
        assert!(
            close(sign.origin.x - tail.origin.x, 12.0),
            "卷尾题在其右一列"
        );
        assert!(tail.origin.x > find(p, '天').origin.x);
    }

    #[test]
    fn paragraph_breaks_start_a_clean_new_column() {
        let src = "甲乙丙丁戊\n\n己庚辛\n\n壬癸";
        let p = &spread_lay(4, src, normal())[0];
        // 第一段 5 字占 2 列（半列空着），第二段另起第 2 列，第三段另起第 3 列
        assert_eq!(col_of(p, '戊'), 1);
        assert_eq!(col_of(p, '己'), 2);
        assert_eq!(col_of(p, '壬'), 3);
        assert!(close(find(p, '己').origin.y, 8.0), "新段顶格");
    }
}
