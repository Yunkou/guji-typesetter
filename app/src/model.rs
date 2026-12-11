//! 应用状态模型：左文右纸的「源文本 + 侧车印章 + 预设」，不碰任何 UI。
//!
//! 画面层（`lib.rs`）只读这里算好的 [`Workspace::layout`]，再把点击、拖拽、
//! 按钮转成这里的方法调用。所以交互规则（预设切换、翻叶、落印、拖章、
//! 缩放倾角、导出）都能在 `cargo test` 里钉住，不依赖 Canvas。
//!
//! 坐标：与引擎一致，原点在版框外缘右上角、x 向左增长；纸面上另有
//! [`PAPER_MARGINS`] 的天头地脚与左右留白，换算由 [`Workspace::to_page`] /
//! [`Workspace::to_paper`] 负责。
//!
//! 左文右纸双向定位：引擎排版时给每个字记下源文本字节区间（`DocumentLayout::source_map`）。
//! - **右 → 左**：[`Workspace::click`] 点中纸面上的字，返回它在源文本里的 `(行, 列)`，
//!   画面层据此把编辑器光标挪过去、滚到那一行并聚焦。
//! - **左 → 右**：编辑器光标一动就调 [`Workspace::set_caret`]，按光标的字节偏移找字格；
//!   字不在当前叶就翻过去，纸面用淡琥珀底框标出它（[`Workspace::highlight`]）。
//!
//! 编辑器（NSH `Editor`）的位置是「行（从 0 起）+ 行内 UTF-16 码元数」，引擎的是 UTF-8 字节偏移，
//! 换算见 [`offset_to_position`] / [`position_to_offset`]。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use guji_engine::{
    BanxinSpec, BookSpec, DocumentLayout, FrameStyle, GlyphSpot, LayoutOptions, NoteOptions,
    PageSpec, Point, PunctMode, RevisionMode, RulingKind, RulingSpec, Span, StampAnchor,
    StampBlend, StampSpec, parse_with_spans,
};
use guji_svg::{Margins, SvgOptions, parse_overlays, render_pages};

/// 黄金样例《心经》：源文本、侧车与印章素材都编进应用。
pub const SAMPLE_SOURCE: &str = include_str!("../../samples/xinjing.txt");
pub const SAMPLE_SIDECAR: &str = include_str!("../../samples/xinjing.tenglu.json");
pub const SAMPLE_STAMPS: [(&str, &str); 3] = [
    (
        "stamps/yinshou.svg",
        include_str!("../../samples/stamps/yinshou.svg"),
    ),
    (
        "stamps/yajiao.svg",
        include_str!("../../samples/stamps/yajiao.svg"),
    ),
    (
        "stamps/luokuan.svg",
        include_str!("../../samples/stamps/luokuan.svg"),
    ),
];

/// 正文字号（引擎单位）。侧车字号 7.5mm，1mm = 4 单位，与 `xinjing_svg` 示例一致。
pub const FONT: f32 = 30.0;
const MM: f32 = FONT / 7.5;
const TOP_MM: f32 = 32.0;
const BOTTOM_MM: f32 = 24.0;
const SIDE_MM: f32 = 14.0;

/// 纸面留白（引擎单位）：天头、地脚、左右，取侧车 `page.margins_mm`。
pub const PAPER_MARGINS: Margins = Margins {
    top: TOP_MM * MM,
    right: SIDE_MM * MM,
    bottom: BOTTOM_MM * MM,
    left: SIDE_MM * MM,
};

/// 侧车里的三个渲染预设。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Modern,
    Annotated,
    Baiwen,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Annotated, Preset::Modern, Preset::Baiwen];

    /// 侧车 `presets` 里的键名，也是印章 `visible_in` 用的名字。
    pub fn key(self) -> &'static str {
        match self {
            Preset::Modern => "modern",
            Preset::Annotated => "annotated",
            Preset::Baiwen => "baiwen",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Preset::Modern => "现代整理本",
            Preset::Annotated => "古籍批校本",
            Preset::Baiwen => "影刻白文本",
        }
    }

    /// 对应侧车 `presets.<key>` 的 punct / revision / show。
    pub fn options(self) -> LayoutOptions {
        let notes = NoteOptions::all().with_rooms(TOP_MM / 7.5, BOTTOM_MM / 7.5);
        let (punct, revision, notes) = match self {
            Preset::Modern => (
                PunctMode::Normal,
                RevisionMode::Clean,
                notes.show(false, false, true),
            ),
            Preset::Annotated => (PunctMode::Judou, RevisionMode::Annotated, notes),
            Preset::Baiwen => (
                PunctMode::None,
                RevisionMode::Clean,
                notes.show(false, false, false),
            ),
        };
        LayoutOptions::new(punct)
            .with_revision(revision)
            .with_notes(notes)
            .run_on()
    }

    /// 对应侧车 `show.ruling / show.banxin` 的版式：
    /// 现代本无框无界行无版心（`HalfLeaf`），其余两个仍是双边乌丝栏筒子页。
    pub fn book(self) -> BookSpec {
        match self {
            Preset::Modern => modern_book(),
            Preset::Annotated | Preset::Baiwen => book(),
        }
    }

    /// `show.overlays`：现代本不盖章。
    pub fn shows_stamps(self) -> bool {
        !matches!(self, Preset::Modern)
    }
}

/// 《心经》样例的版式：八行十六字、四周双边乌丝栏、双黑鱼尾版心（同 `xinjing_svg`）。
pub fn book() -> BookSpec {
    let grid = PageSpec::new(8, 16, FONT).with_column_pitch_em(1.35);
    let mut ruling = RulingSpec::wusi(FONT);
    ruling.outer_width = 0.7 * MM;
    ruling.inner_width = 0.25 * MM;
    ruling.gap = 1.2 * MM;
    ruling.line_width = 0.2 * MM;
    BookSpec::new(grid)
        .with_ruling(ruling)
        .spread(BanxinSpec::new(1.6 * FONT, "心經"))
}

/// 现代整理本的版式（侧车 `presets.modern.show.ruling = false, banxin = false`）：
/// 单页连续 16 列 × 16 字、列距 1.35em——与筒子页 8 + 8 列同容量，同一份《心经》仍是两叶；
/// 不画版框、界行与鱼尾版心，只留正文、夹注与地脚脚注。
pub fn modern_book() -> BookSpec {
    let grid = PageSpec::new(16, 16, FONT).with_column_pitch_em(1.35);
    BookSpec::new(grid).with_ruling(
        RulingSpec::wusi(FONT)
            .with_kind(RulingKind::None)
            .with_frame(FrameStyle::None),
    )
}

/// 印匣里的一方印：可以反复盖到纸面上。
#[derive(Debug, Clone, PartialEq)]
pub struct StampTemplate {
    pub key: &'static str,
    pub label: &'static str,
    pub asset: &'static str,
    pub size_em: f32,
}

/// 印匣：样例自带的三方印。
pub const STAMP_BOX: [StampTemplate; 3] = [
    StampTemplate {
        key: "yinshou",
        label: "引首章",
        asset: "stamps/yinshou.svg",
        size_em: 2.2,
    },
    StampTemplate {
        key: "yajiao",
        label: "压角章",
        asset: "stamps/yajiao.svg",
        size_em: 1.8,
    },
    StampTemplate {
        key: "luokuan",
        label: "落款章",
        asset: "stamps/luokuan.svg",
        size_em: 1.6,
    },
];

/// 缩放与倾角的单步与边界。
pub const SCALE_STEP: f32 = 1.1;
pub const MIN_STAMP_EM: f32 = 0.6;
pub const MAX_STAMP_EM: f32 = 6.0;
pub const ROTATE_STEP_DEG: f32 = 2.0;
pub const MAX_TILT_DEG: f32 = 30.0;

/// 左文右纸的工作区。
#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    source: String,
    stamps: Vec<StampSpec>,
    assets: BTreeMap<String, String>,
    preset: Preset,
    leaf: usize,
    selected: Option<String>,
    armed: Option<usize>,
    /// 最近一次能排出来的结果；源文本写坏时保留它，右侧不白屏
    layout: DocumentLayout,
    error: Option<String>,
    placed: usize,
    /// 编辑器光标（行, UTF-16 列）；每次按当前源文本换成字节偏移
    caret: Option<(u32, u32)>,
    /// 源文本写坏、右侧还是上一版时为真：旧版面的区间对不上新文本，不做定位
    map_stale: bool,
}

impl Workspace {
    /// 打开《心经》黄金样例。
    pub fn sample() -> Self {
        let stamps = parse_overlays(SAMPLE_SIDECAR).expect("样例侧车必须能解析");
        let assets = SAMPLE_STAMPS
            .iter()
            .map(|(path, svg)| (path.to_string(), svg.to_string()))
            .collect();
        Self::new(SAMPLE_SOURCE, stamps, assets)
    }

    pub fn new(source: &str, stamps: Vec<StampSpec>, assets: BTreeMap<String, String>) -> Self {
        let mut ws = Self {
            source: source.to_owned(),
            stamps,
            assets,
            preset: Preset::Annotated,
            leaf: 0,
            selected: None,
            armed: None,
            layout: DocumentLayout::default(),
            error: None,
            placed: 0,
            caret: None,
            map_stale: false,
        };
        ws.relayout();
        ws
    }

    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn stamps(&self) -> &[StampSpec] {
        &self.stamps
    }
    pub fn assets(&self) -> &BTreeMap<String, String> {
        &self.assets
    }
    pub fn preset(&self) -> Preset {
        self.preset
    }
    pub fn layout(&self) -> &DocumentLayout {
        &self.layout
    }
    pub fn leaf(&self) -> usize {
        self.leaf
    }
    pub fn leaves(&self) -> usize {
        self.layout.pages.len().max(1)
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn selected(&self) -> Option<&StampSpec> {
        let id = self.selected.as_deref()?;
        self.stamps.iter().find(|s| s.id == id)
    }
    pub fn armed(&self) -> Option<&StampTemplate> {
        self.armed.map(|i| &STAMP_BOX[i])
    }

    /// 左侧编辑：换源文本并立即重排。写坏了就报错并保留上一版排版。
    pub fn set_source(&mut self, source: &str) {
        if self.source != source {
            self.source = source.to_owned();
            self.relayout();
            self.follow_caret();
        }
    }

    /// 编辑器光标所在的源文本字节偏移。
    pub fn cursor(&self) -> Option<usize> {
        let (line, column) = self.caret?;
        Some(position_to_offset(&self.source, line, column))
    }

    /// 左 → 右：编辑器光标移到 `(line, column)`（UTF-16 列）。对应的字不在当前叶就翻过去。
    pub fn set_caret(&mut self, line: u32, column: u32) {
        self.caret = Some((line, column));
        self.follow_caret();
    }

    fn follow_caret(&mut self) {
        if let Some(page) = self.caret_spot().map(|s| s.page) {
            self.leaf = page.min(self.leaves() - 1);
        }
    }

    /// 光标对应的字格（不论在哪一叶）。
    pub fn caret_spot(&self) -> Option<&GlyphSpot> {
        if self.map_stale {
            return None;
        }
        self.layout.spot_for_offset(self.cursor()?)
    }

    /// 纸面要高亮的字格：光标对应的字，且在当前叶上。
    pub fn highlight(&self) -> Option<&GlyphSpot> {
        self.caret_spot().filter(|s| s.page == self.leaf)
    }

    /// 右 → 左：纸面点击。印章优先（选中、拖拽、印匣落印照旧）；否则点中字就把光标
    /// 挪到它在源文本里的起点，返回 `(行, UTF-16 列)` 与字节区间，供编辑器跳转。
    pub fn click(&mut self, at: Point) -> Option<(u32, u32, Span)> {
        if self.preset.shows_stamps() && (self.armed.is_some() || self.stamp_at(at).is_some()) {
            self.press(at);
            return None;
        }
        self.selected = None;
        if self.map_stale {
            return None;
        }
        let span = self.layout.spot_at(self.leaf, at)?.span;
        let (line, column) = offset_to_position(&self.source, span.start);
        self.caret = Some((line, column));
        Some((line, column, span))
    }

    pub fn set_preset(&mut self, preset: Preset) {
        if self.preset != preset {
            self.preset = preset;
            if !preset.shows_stamps() {
                self.selected = None;
                self.armed = None;
            }
            self.relayout();
        }
    }

    pub fn next_leaf(&mut self) {
        self.leaf = (self.leaf + 1).min(self.leaves() - 1);
    }
    pub fn prev_leaf(&mut self) {
        self.leaf = self.leaf.saturating_sub(1);
    }

    /// 印匣：选一方印准备盖（再点一次同一方取消）。
    pub fn arm(&mut self, index: usize) {
        self.armed = if self.armed == Some(index) || index >= STAMP_BOX.len() {
            None
        } else {
            Some(index)
        };
    }

    /// 当前预设的页面尺寸（含版框，引擎单位）。
    pub fn page_size(&self) -> (f32, f32) {
        self.preset.book().page_size()
    }

    /// 桌面端纸面（页面 + 留白）的尺寸：取三个预设里最大的一张，
    /// 切预设时画布不变；更窄的现代本在纸上居中。
    pub fn paper_size(&self) -> (f32, f32) {
        let (w, h) = Preset::ALL
            .iter()
            .map(|p| p.book().page_size())
            .fold((0.0_f32, 0.0_f32), |a, b| (a.0.max(b.0), a.1.max(b.1)));
        let m = PAPER_MARGINS;
        (w + m.left + m.right, h + m.top + m.bottom)
    }

    /// 当前页面在纸上的水平偏移（比最宽的页面窄时居中）。
    fn page_offset(&self) -> f32 {
        let (paper_w, _) = self.paper_size();
        let (w, _) = self.page_size();
        (paper_w - PAPER_MARGINS.left - PAPER_MARGINS.right - w) / 2.0
    }

    /// 纸面坐标（左上原点、x 向右）→ 版框坐标（右上原点、x 向左）。
    pub fn to_page(&self, x: f32, y: f32) -> Point {
        let (w, _) = self.page_size();
        Point {
            x: PAPER_MARGINS.left + self.page_offset() + w - x,
            y: y - PAPER_MARGINS.top,
        }
    }

    /// 版框坐标 → 纸面坐标。
    pub fn to_paper(&self, at: Point) -> (f32, f32) {
        let (w, _) = self.page_size();
        (
            PAPER_MARGINS.left + self.page_offset() + w - at.x,
            at.y + PAPER_MARGINS.top,
        )
    }

    /// 当前叶上落在 `at`（版框坐标）的印章，取最上面那枚。
    pub fn stamp_at(&self, at: Point) -> Option<String> {
        let page = self.layout.pages.get(self.leaf)?;
        page.stamps()
            .filter(|s| {
                // 倾角不大，按外接正方形判定就够
                let half = s.width.max(s.height) / 2.0;
                (at.x - s.center.x).abs() <= half && (at.y - s.center.y).abs() <= half
            })
            .max_by_key(|s| s.z)
            .map(|s| s.id.clone())
    }

    /// 右侧纸面按下：有印就选中它（返回 true 表示开始拖拽）；
    /// 印匣里选着印就在这里落一方；否则取消选择。
    pub fn press(&mut self, at: Point) -> bool {
        if !self.preset.shows_stamps() {
            return false;
        }
        if let Some(id) = self.stamp_at(at) {
            self.selected = Some(id);
            return true;
        }
        if let Some(index) = self.armed.take() {
            self.place(index, at);
            return false;
        }
        self.selected = None;
        false
    }

    /// 从印匣落一方印：纸面锚点，只在当前预设可见。
    fn place(&mut self, index: usize, at: Point) {
        let template = &STAMP_BOX[index];
        let (w, h) = self.page_size();
        self.placed += 1;
        let id = format!("{}-{}", template.key, self.placed);
        let z = self.stamps.iter().map(|s| s.z).max().unwrap_or(0) + 1;
        self.stamps.push(StampSpec {
            id: id.clone(),
            asset: template.asset.to_owned(),
            width_em: template.size_em,
            height_em: template.size_em,
            rotation_deg: 0.0,
            opacity: 0.9,
            color: guji_engine::Color::Vermilion,
            blend: StampBlend::Multiply,
            z,
            anchor: StampAnchor::Page {
                page: self.leaf as u32 + 1,
                x: at.x / w,
                y: at.y / h,
            },
            visible_in: vec![self.preset.key().to_owned()],
        });
        self.selected = Some(id);
        self.relayout();
    }

    /// 拖拽选中的印：平移 `(dx, dy)`（版框坐标，x 向左为正）。
    /// 纸面锚点改比例，语义锚点改 em 偏移——锚点类型不变，落款章仍跟着落款走。
    pub fn drag_selected(&mut self, dx: f32, dy: f32) {
        let (w, h) = self.page_size();
        let Some(spec) = self.selected_mut() else {
            return;
        };
        match &mut spec.anchor {
            StampAnchor::Page { x, y, .. } => {
                *x = (*x + dx / w).clamp(-0.2, 1.2);
                *y = (*y + dy / h).clamp(-0.4, 1.3);
            }
            StampAnchor::Semantic { dx_em, dy_em, .. } | StampAnchor::Cell { dx_em, dy_em, .. } => {
                *dx_em += dx / FONT;
                *dy_em += dy / FONT;
            }
        }
        self.relayout();
    }

    /// 缩放选中的印（`factor` > 1 放大），宽高同比，夹在 [MIN, MAX] em。
    pub fn scale_selected(&mut self, factor: f32) {
        let Some(spec) = self.selected_mut() else {
            return;
        };
        let target = (spec.width_em * factor).clamp(MIN_STAMP_EM, MAX_STAMP_EM);
        let k = target / spec.width_em;
        spec.width_em = target;
        spec.height_em *= k;
        self.relayout();
    }

    /// 微调倾角（顺时针为正），夹在 ±[`MAX_TILT_DEG`]。
    pub fn rotate_selected(&mut self, delta_deg: f32) {
        let Some(spec) = self.selected_mut() else {
            return;
        };
        spec.rotation_deg = (spec.rotation_deg + delta_deg).clamp(-MAX_TILT_DEG, MAX_TILT_DEG);
        self.relayout();
    }

    pub fn remove_selected(&mut self) {
        if let Some(id) = self.selected.take() {
            self.stamps.retain(|s| s.id != id);
            self.relayout();
        }
    }

    fn selected_mut(&mut self) -> Option<&mut StampSpec> {
        let id = self.selected.clone()?;
        self.stamps.iter_mut().find(|s| s.id == id)
    }

    fn relayout(&mut self) {
        let (doc, spans) = match parse_with_spans(&self.source) {
            Ok(parsed) => parsed,
            Err(e) => {
                self.error = Some(format!("第 {} 行：{}", e.line, e.message));
                // 右侧保留上一版的画面，但它的源文本区间已对不上新文本，定位先停掉
                self.map_stale = true;
                return;
            }
        };
        let book = self.preset.book();
        self.map_stale = false;
        let mut layout = book.place_spanned(&doc, Some(&spans), &self.preset.options());
        if self.preset.shows_stamps()
            && let Err(e) = book.place_overlays(&mut layout, &self.stamps, Some(self.preset.key()))
        {
            self.error = Some(e.to_string());
            self.layout = layout;
            self.clamp_leaf();
            return;
        }
        self.error = None;
        self.layout = layout;
        self.clamp_leaf();
    }

    fn clamp_leaf(&mut self) {
        self.leaf = self.leaf.min(self.leaves() - 1);
    }

    /// SVG 写出器的选项：纸色、留白、印章素材。
    pub fn svg_options(&self) -> SvgOptions {
        SvgOptions::new(0.0, 0.0)
            .with_margins(PAPER_MARGINS)
            .with_stamp_assets(self.assets.clone())
    }

    /// 导出：三个预设各排一遍，每叶一份 SVG，另写一份侧车 `overlays`。
    /// 返回写出的文件。导出不改变当前预设。
    pub fn export_all(&self, dir: &Path) -> std::io::Result<Vec<PathBuf>> {
        std::fs::create_dir_all(dir)?;
        let mut written = Vec::new();
        for preset in Preset::ALL {
            let mut ws = self.clone();
            ws.set_preset(preset);
            if let Some(error) = ws.error() {
                return Err(std::io::Error::other(error.to_owned()));
            }
            for (i, svg) in render_pages(&ws.layout.pages, &ws.svg_options())
                .iter()
                .enumerate()
            {
                let path = dir.join(format!("xinjing-{}-leaf-{}.svg", preset.key(), i + 1));
                std::fs::write(&path, svg)?;
                written.push(path);
            }
        }
        let path = dir.join("xinjing.overlays.json");
        std::fs::write(&path, overlays_json(&self.stamps))?;
        written.push(path);
        Ok(written)
    }
}

/// 把印章写回侧车 `overlays` 的 JSON（`{"tenglu":1,"overlays":[…]}`），
/// 能被 `guji_svg::parse_overlays` 原样读回。
/// UTF-8 字节偏移 → 编辑器位置 `(行, 行内 UTF-16 码元数)`。偏移越界或落在字中间时向前取整。
pub fn offset_to_position(source: &str, offset: usize) -> (u32, u32) {
    let mut offset = offset.min(source.len());
    while !source.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &source[..offset];
    let line = before.matches('\n').count();
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let column: usize = source[line_start..offset]
        .chars()
        .map(char::len_utf16)
        .sum();
    (line as u32, column as u32)
}

/// 编辑器位置 `(行, UTF-16 列)` → UTF-8 字节偏移。行、列越界时夹到行尾 / 文末。
pub fn position_to_offset(source: &str, line: u32, column: u32) -> usize {
    let mut start = 0;
    for _ in 0..line {
        match source[start..].find('\n') {
            Some(i) => start += i + 1,
            None => return source.len(),
        }
    }
    let end = source[start..]
        .find('\n')
        .map_or(source.len(), |i| start + i);
    let mut units = 0u32;
    for (i, ch) in source[start..end].char_indices() {
        if units >= column {
            return start + i;
        }
        units += ch.len_utf16() as u32;
    }
    end
}

pub fn overlays_json(stamps: &[StampSpec]) -> String {
    let mut out = String::from("{\n  \"tenglu\": 1,\n  \"overlays\": [");
    for (i, s) in stamps.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let anchor = match &s.anchor {
            StampAnchor::Page { page, x, y } => format!(
                "{{ \"type\": \"page\", \"page\": {page}, \"origin\": \"frame\", \"x\": {}, \"y\": {} }}",
                num(*x),
                num(*y)
            ),
            StampAnchor::Semantic { name, dx_em, dy_em } => format!(
                "{{ \"type\": \"semantic\", \"anchor\": {}, \"dx_em\": {}, \"dy_em\": {} }}",
                json_str(name),
                num(*dx_em),
                num(*dy_em)
            ),
            StampAnchor::Cell {
                page,
                col,
                row,
                dx_em,
                dy_em,
            } => format!(
                "{{ \"type\": \"cell\", \"page\": {page}, \"col\": {col}, \"row\": {row}, \"dx_em\": {}, \"dy_em\": {} }}",
                num(*dx_em),
                num(*dy_em)
            ),
        };
        let visible: Vec<String> = s.visible_in.iter().map(|p| json_str(p)).collect();
        out.push_str(&format!(
            "\n    {{\n      \"id\": {},\n      \"kind\": \"stamp\",\n      \"asset\": {},\n      \"color\": \"#c0392b\",\n      \"size_em\": {{ \"width\": {}, \"height\": {} }},\n      \"anchor\": {anchor},\n      \"rotation_deg\": {},\n      \"opacity\": {},\n      \"blend\": \"{}\",\n      \"z\": {},\n      \"visible_in\": [{}]\n    }}",
            json_str(&s.id),
            json_str(&s.asset),
            num(s.width_em),
            num(s.height_em),
            num(s.rotation_deg),
            num(s.opacity),
            match s.blend {
                StampBlend::Multiply => "multiply",
                StampBlend::Normal => "normal",
            },
            s.z,
            visible.join(", ")
        ));
    }
    out.push_str("\n  ]\n}\n");
    out
}

/// 四位小数够用，去掉尾随 0。
fn num(v: f32) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 印章素材 → Canvas `draw_image` 能吃的 `data:` URI（百分号编码）。
pub fn svg_data_uri(svg: &str) -> String {
    let mut out = String::from("data:image/svg+xml,");
    for b in svg.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~ =:/;,".contains(&b) {
            out.push(if b == b' ' { ' ' } else { b as char });
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out.replace(' ', "%20")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp_ids(ws: &Workspace) -> Vec<String> {
        ws.layout()
            .pages
            .iter()
            .flat_map(|p| p.stamps().map(|s| s.id.clone()))
            .collect()
    }

    #[test]
    fn sample_opens_as_annotated_with_two_leaves_and_three_stamps() {
        let ws = Workspace::sample();
        assert_eq!(ws.preset(), Preset::Annotated);
        assert!(ws.error().is_none());
        assert_eq!(ws.leaves(), 2);
        assert_eq!(stamp_ids(&ws), ["yinshou", "yajiao", "luokuan"]);
        // 卷首题、句读、批注都在
        let first = &ws.layout().pages[0];
        assert!(first.text().contains('觀'));
        assert!(first.marks().count() > 0);
    }

    #[test]
    fn presets_follow_the_sidecar() {
        let mut ws = Workspace::sample();
        ws.set_preset(Preset::Modern);
        assert!(stamp_ids(&ws).is_empty(), "现代本不盖章");
        assert_eq!(ws.layout().pages[0].marks().count(), 0, "现代本无句读圈点");
        ws.set_preset(Preset::Baiwen);
        assert_eq!(
            stamp_ids(&ws),
            ["yajiao"],
            "白文本只留 visible_in 含 baiwen 的压角章"
        );
        let text: String = ws.layout().pages.iter().map(|p| p.text()).collect();
        assert!(
            !text.contains('，') && !text.contains('。'),
            "白文本不出标点"
        );
        ws.set_preset(Preset::Annotated);
        assert_eq!(stamp_ids(&ws).len(), 3);
    }

    #[test]
    fn modern_preset_is_bare_two_leaves_with_text_jiazhu_and_footnote() {
        let mut ws = Workspace::sample();
        ws.set_preset(Preset::Modern);
        assert!(ws.error().is_none());
        assert_eq!(ws.leaves(), 2, "16 列 × 16 字与筒子页同容量，仍是两叶");
        for page in &ws.layout().pages {
            assert_eq!(page.strokes().count(), 0, "无版框、无界行");
            assert_eq!(page.polygons().count(), 0, "无鱼尾");
        }
        let text: String = ws.layout().pages.iter().map(|p| p.text()).collect();
        for want in ['觀', '謂'] {
            assert!(text.contains(want));
        }
        let small = ws
            .layout()
            .pages
            .iter()
            .flat_map(|p| p.glyphs())
            .filter(|g| g.size < FONT * 0.7)
            .count();
        assert!(small > 0, "夹注与脚注都在");
        // 现代本比筒子页窄，在固定纸面上居中，坐标仍能来回换算
        let (w, _) = ws.page_size();
        let (paper_w, _) = ws.paper_size();
        assert!(w < paper_w - PAPER_MARGINS.left - PAPER_MARGINS.right);
        let at = Point { x: 77.0, y: 12.0 };
        let (px, py) = ws.to_paper(at);
        assert_eq!(ws.to_page(px, py), at);
        let (left, _) = ws.to_paper(Point { x: w, y: 0.0 });
        let (right, _) = ws.to_paper(Point { x: 0.0, y: 0.0 });
        assert!(
            ((left - PAPER_MARGINS.left) - (paper_w - PAPER_MARGINS.right - right)).abs() < 1e-3,
            "左右留白对称"
        );
    }

    #[test]
    fn leaves_turn_within_bounds() {
        let mut ws = Workspace::sample();
        ws.prev_leaf();
        assert_eq!(ws.leaf(), 0);
        ws.next_leaf();
        ws.next_leaf();
        assert_eq!(ws.leaf(), 1);
    }

    #[test]
    fn editing_relayouts_and_bad_source_keeps_last_layout() {
        let mut ws = Workspace::sample();
        let before = ws.layout().pages[0].text();
        ws.set_source(&SAMPLE_SOURCE.replace("觀自在菩薩", "觀自在大菩薩"));
        assert!(ws.error().is_none());
        assert_ne!(ws.layout().pages[0].text(), before);
        let good = ws.layout().clone();
        ws.set_source("未閉合{{夾注");
        assert!(ws.error().unwrap().contains('行'));
        assert_eq!(ws.layout(), &good, "写坏时右侧保留上一版");
    }

    #[test]
    fn deleting_the_colophon_anchor_reports_the_semantic_stamp() {
        let mut ws = Workspace::sample();
        ws.set_source(&SAMPLE_SOURCE.replace("{锚:落款}", ""));
        assert!(ws.error().unwrap().contains("落款"));
        // 换到不盖落款章的白文本就恢复正常
        ws.set_preset(Preset::Baiwen);
        assert!(ws.error().is_none());
    }

    #[test]
    fn paper_and_page_coordinates_round_trip() {
        let ws = Workspace::sample();
        let at = Point { x: 123.0, y: -40.0 };
        let (px, py) = ws.to_paper(at);
        assert_eq!(ws.to_page(px, py), at);
        // 版框右上角在纸面上是 (左留白 + 页宽, 天头)
        let (w, _) = ws.page_size();
        assert_eq!(
            ws.to_paper(Point { x: 0.0, y: 0.0 }),
            (PAPER_MARGINS.left + w, PAPER_MARGINS.top)
        );
    }

    fn center_of(ws: &Workspace, id: &str) -> Point {
        ws.layout()
            .pages
            .iter()
            .flat_map(|p| p.stamps())
            .find(|s| s.id == id)
            .unwrap()
            .center
    }

    #[test]
    fn pressing_a_stamp_selects_it_and_dragging_moves_it() {
        let mut ws = Workspace::sample();
        let c = center_of(&ws, "yinshou");
        assert!(ws.press(c));
        assert_eq!(ws.selected().unwrap().id, "yinshou");
        ws.drag_selected(15.0, 30.0);
        let moved = center_of(&ws, "yinshou");
        assert!((moved.x - (c.x + 15.0)).abs() < 0.01);
        assert!((moved.y - (c.y + 30.0)).abs() < 0.01);
        // 按空白处取消选择
        assert!(!ws.press(Point { x: 300.0, y: 200.0 }));
        assert!(ws.selected().is_none());
    }

    #[test]
    fn dragging_a_semantic_stamp_keeps_it_on_the_colophon() {
        let mut ws = Workspace::sample();
        ws.next_leaf();
        let c = center_of(&ws, "luokuan");
        assert!(ws.press(c));
        ws.drag_selected(-30.0, 0.0);
        let StampAnchor::Semantic { name, dx_em, .. } = &ws.selected().unwrap().anchor else {
            panic!("落款章仍是语义锚点");
        };
        assert_eq!(name, "落款");
        assert!((*dx_em - (-2.0)).abs() < 1e-4);
        // 前面加字让落款挪动，印跟着走
        let before = center_of(&ws, "luokuan");
        ws.set_source(
            &SAMPLE_SOURCE
                .replace("{锚:落款}", "")
                .replace("敬書。", "敬書。謹識。{锚:落款}"),
        );
        assert!(ws.error().is_none());
        assert_ne!(center_of(&ws, "luokuan"), before);
    }

    #[test]
    fn scale_and_tilt_are_clamped() {
        let mut ws = Workspace::sample();
        let c = center_of(&ws, "yajiao");
        ws.press(c);
        ws.scale_selected(SCALE_STEP);
        assert!((ws.selected().unwrap().width_em - 1.98).abs() < 1e-4);
        for _ in 0..100 {
            ws.scale_selected(SCALE_STEP);
            ws.rotate_selected(ROTATE_STEP_DEG);
        }
        let s = ws.selected().unwrap();
        assert_eq!(s.width_em, MAX_STAMP_EM);
        assert_eq!(s.width_em, s.height_em);
        assert_eq!(s.rotation_deg, MAX_TILT_DEG);
        let placed = ws.layout().pages[0]
            .stamps()
            .find(|s| s.id == "yajiao")
            .unwrap();
        assert_eq!(placed.width, MAX_STAMP_EM * FONT);
        assert_eq!(placed.rotation_deg, MAX_TILT_DEG);
    }

    #[test]
    fn stamp_box_places_a_new_stamp_where_pressed() {
        let mut ws = Workspace::sample();
        ws.next_leaf();
        ws.arm(1);
        assert_eq!(ws.armed().unwrap().label, "压角章");
        let at = Point { x: 200.0, y: 150.0 };
        assert!(!ws.press(at));
        assert!(ws.armed().is_none(), "盖一次就收回印匣");
        let id = ws.selected().unwrap().id.clone();
        assert_eq!(id, "yajiao-1");
        let placed = ws.layout().pages[1]
            .stamps()
            .find(|s| s.id == id)
            .unwrap()
            .clone();
        assert!((placed.center.x - at.x).abs() < 0.01 && (placed.center.y - at.y).abs() < 0.01);
        // 新章只属于当前预设
        ws.set_preset(Preset::Baiwen);
        assert!(!stamp_ids(&ws).contains(&id));
        ws.set_preset(Preset::Annotated);
        ws.press(placed.center);
        ws.remove_selected();
        assert!(!stamp_ids(&ws).contains(&id));
    }

    #[test]
    fn arming_twice_disarms_and_modern_preset_ignores_presses() {
        let mut ws = Workspace::sample();
        ws.arm(0);
        ws.arm(0);
        assert!(ws.armed().is_none());
        ws.set_preset(Preset::Modern);
        ws.arm(0);
        assert!(!ws.press(Point { x: 100.0, y: 100.0 }));
        assert_eq!(ws.stamps().len(), 3);
    }

    #[test]
    fn overlays_json_round_trips_through_the_sidecar_parser() {
        let mut ws = Workspace::sample();
        ws.arm(2);
        ws.press(Point { x: 80.0, y: 90.0 });
        let json = overlays_json(ws.stamps());
        let back = parse_overlays(&json).unwrap();
        assert_eq!(back.len(), 4);
        for (a, b) in back.iter().zip(ws.stamps()) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.anchor_kind(), b.anchor_kind());
            assert!((a.width_em - b.width_em).abs() < 1e-3);
            assert!((a.rotation_deg - b.rotation_deg).abs() < 1e-3);
            assert_eq!(a.visible_in, b.visible_in);
            assert_eq!(a.blend, b.blend);
        }
    }

    trait AnchorKind {
        fn anchor_kind(&self) -> &'static str;
    }
    impl AnchorKind for StampSpec {
        fn anchor_kind(&self) -> &'static str {
            match self.anchor {
                StampAnchor::Page { .. } => "page",
                StampAnchor::Semantic { .. } => "semantic",
                StampAnchor::Cell { .. } => "cell",
            }
        }
    }

    #[test]
    fn export_writes_every_preset_and_the_overlays() {
        let dir = std::env::temp_dir().join(format!("tenglu-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ws = Workspace::sample();
        let files = ws.export_all(&dir).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        for preset in ["annotated", "modern", "baiwen"] {
            assert!(names.contains(&format!("xinjing-{preset}-leaf-1.svg")));
        }
        assert!(names.contains(&"xinjing.overlays.json".to_owned()));
        let annotated = std::fs::read_to_string(dir.join("xinjing-annotated-leaf-1.svg")).unwrap();
        assert!(annotated.contains("data-stamp"));
        let modern = std::fs::read_to_string(dir.join("xinjing-modern-leaf-1.svg")).unwrap();
        assert!(!modern.contains("data-stamp"));
        assert!(!modern.contains("<line") && !modern.contains("<polygon"));
        assert!(modern.contains('觀'));
        assert_eq!(ws.preset(), Preset::Annotated, "导出不改当前预设");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn data_uri_escapes_markup() {
        let uri = svg_data_uri("<svg fill=\"#c0392b\">心</svg>");
        assert!(uri.starts_with("data:image/svg+xml,%3Csvg%20fill"));
        assert!(uri.contains("%23c0392b"));
        assert!(!uri.contains('<') && !uri.contains('#') && !uri.contains('"'));
    }

    // ———————————————————————— 左文右纸双向定位 ————————————————————————

    fn spot_text<'a>(ws: &'a Workspace, spot: &GlyphSpot) -> &'a str {
        &ws.source()[spot.span.start..spot.span.end]
    }

    fn position_of(ws: &Workspace, needle: &str, last: bool) -> (u32, u32) {
        let at = if last {
            ws.source().rfind(needle)
        } else {
            ws.source().find(needle)
        };
        offset_to_position(ws.source(), at.unwrap())
    }

    #[test]
    fn offsets_and_editor_positions_round_trip_in_utf16() {
        let src = "甲乙\n𠀀丙a\n";
        assert_eq!(offset_to_position(src, 0), (0, 0));
        assert_eq!(offset_to_position(src, 3), (0, 1));
        assert_eq!(offset_to_position(src, 7), (1, 0));
        // 𠀀 是 4 字节、2 个 UTF-16 码元
        assert_eq!(offset_to_position(src, 11), (1, 2));
        assert_eq!(offset_to_position(src, 12), (1, 2), "字中间向前取整");
        for offset in [0, 3, 6, 7, 11, 14, 15, src.len()] {
            let (line, column) = offset_to_position(src, offset);
            assert_eq!(position_to_offset(src, line, column), offset);
        }
        assert_eq!(position_to_offset(src, 0, 99), 6, "列越界夹到行尾");
        assert_eq!(position_to_offset(src, 9, 0), src.len(), "行越界夹到文末");
    }

    #[test]
    fn caret_on_a_char_highlights_its_cell() {
        let mut ws = Workspace::sample();
        assert!(ws.highlight().is_none());
        let (line, column) = position_of(&ws, "觀自在", false);
        ws.set_caret(line, column);
        let spot = *ws.highlight().expect("光标所在的字要高亮");
        assert_eq!(spot_text(&ws, &spot), "觀");
        assert_eq!((ws.leaf(), spot.page), (0, 0));
        // 光标停在夹注小字上：高亮小字格
        let (line, column) = position_of(&ws, "即觀世音", false);
        ws.set_caret(line, column);
        let small = *ws.highlight().unwrap();
        assert_eq!(spot_text(&ws, &small), "即");
        assert!(small.bounds.width < FONT);
    }

    #[test]
    fn caret_on_a_later_leaf_turns_the_page() {
        let mut ws = Workspace::sample();
        let (line, column) = position_of(&ws, "揭", true);
        ws.set_caret(line, column);
        assert_eq!(ws.leaf(), 1, "字在第 2 叶就翻过去");
        let spot = *ws.highlight().unwrap();
        assert_eq!(spot_text(&ws, &spot), "揭");
        ws.prev_leaf();
        assert!(ws.highlight().is_none(), "翻离那一叶就不画高亮");
        // 光标回到首叶的字：自动翻回
        ws.set_caret(position_of(&ws, "舍利子", false).0, 0);
        assert_eq!(ws.leaf(), 0);
    }

    #[test]
    fn editing_keeps_the_caret_following_the_text() {
        let mut ws = Workspace::sample();
        let (line, column) = position_of(&ws, "觀自在", false);
        ws.set_caret(line, column);
        // 在光标所在行前面插一段很长的文字：同一光标位置换成别的字，照样能定位
        let longer = ws
            .source()
            .replacen("# 般若", &format!("{}\n\n# 般若", "天".repeat(300)), 1);
        ws.set_source(&longer);
        let spot = *ws.highlight().expect("编辑后照样定位");
        assert_eq!(ws.leaf(), spot.page);
        // 写坏源文本：右侧保留上一版，但不再拿旧区间定位
        ws.set_source("{{");
        assert!(ws.error().is_some());
        assert!(ws.highlight().is_none());
        let first = ws.layout().source_map[0];
        let center = Point {
            x: first.bounds.x + 1.0,
            y: first.bounds.y + 1.0,
        };
        assert!(ws.click(center).is_none());
    }

    #[test]
    fn clicking_a_char_moves_the_editor_caret_to_it() {
        let mut ws = Workspace::sample();
        let target = *ws
            .layout()
            .source_map
            .iter()
            .find(|s| ws.source()[s.span.start..s.span.end] == *"照")
            .unwrap();
        let center = Point {
            x: target.bounds.x + target.bounds.width / 2.0,
            y: target.bounds.y + target.bounds.height / 2.0,
        };
        let (line, column, span) = ws.click(center).expect("点中字");
        assert_eq!(span, target.span);
        assert_eq!((line, column), offset_to_position(ws.source(), span.start));
        assert_eq!(ws.cursor(), Some(span.start));
        assert_eq!(ws.highlight().map(|s| s.span), Some(span));
        // 点空白处：不动光标
        assert!(
            ws.click(Point {
                x: -500.0,
                y: -500.0
            })
            .is_none()
        );
        assert_eq!(ws.cursor(), Some(span.start));
    }

    #[test]
    fn clicking_a_char_on_the_second_leaf_maps_to_its_line() {
        let mut ws = Workspace::sample();
        ws.set_preset(Preset::Modern);
        ws.next_leaf();
        let target = *ws.layout().source_map.iter().find(|s| s.page == 1).unwrap();
        let center = Point {
            x: target.bounds.x + target.bounds.width / 2.0,
            y: target.bounds.y + target.bounds.height / 2.0,
        };
        let (line, _, span) = ws.click(center).unwrap();
        assert_eq!(span, target.span);
        let expected = ws.source()[..span.start].matches('\n').count() as u32;
        assert_eq!(line, expected);
    }

    #[test]
    fn stamps_win_over_text_when_clicking() {
        let mut ws = Workspace::sample();
        let id = ws.stamps()[0].id.clone();
        let at = center_of(&ws, &id);
        assert!(ws.click(at).is_none(), "点在印上是选印，不是定位");
        assert_eq!(ws.selected().map(|s| s.id.clone()), Some(id));
        // 印匣选着印：点纸面是落印
        let before = ws.stamps().len();
        ws.arm(0);
        let glyph = ws.layout().source_map[5];
        let at = Point {
            x: glyph.bounds.x + 1.0,
            y: glyph.bounds.y + 1.0,
        };
        assert!(ws.click(at).is_none());
        assert_eq!(ws.stamps().len(), before + 1);
    }
}
