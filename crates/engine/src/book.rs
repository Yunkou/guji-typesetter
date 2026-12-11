//! 整叶排版：乌丝栏（版框 + 界行）、版心（鱼尾、书名、叶码）与多页分页。
//!
//! 坐标原点在**版框外缘右上角**，x 向左增长，与侧车 `overlays` 的 `"origin": "frame"` 一致。
//! 天头、地脚、左右留白属于纸张，由渲染器加在外面。
//!
//! 筒子页（[`LeafLayout::Spread`]）从右往左依次是：**右半叶（前叶）→ 版心 → 左半叶（后叶）**。
//! 正文排满右半叶流向左半叶，排满一叶开下一叶，叶码递增。

use crate::grid::{Placed, flow, judou_mark};
use crate::{Color, DisplayList, Glyph, Item, PageSpec, Point, Polygon, PunctMode, Stroke};

/// 界行（栏线）种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RulingKind {
    /// 乌丝栏：墨线
    #[default]
    Wusi,
    /// 朱丝栏：朱线
    Zhusi,
    /// 无界行（版框照画，墨色）
    None,
}

impl RulingKind {
    /// 界行颜色；`None` 不画界行。
    pub fn line_color(self) -> Option<Color> {
        match self {
            RulingKind::Wusi => Some(Color::Ink),
            RulingKind::Zhusi => Some(Color::Vermilion),
            RulingKind::None => None,
        }
    }

    /// 版框、版心边线与鱼尾的颜色：跟界行同色，无界行时用墨。
    pub fn frame_color(self) -> Color {
        self.line_color().unwrap_or(Color::Ink)
    }
}

/// 版框样式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameStyle {
    /// 四周双边：外粗内细两道框
    #[default]
    DoubleAll,
    /// 左右双边：左右两道，上下单边
    DoubleSides,
    /// 四周单边
    Single,
    /// 不画版框
    None,
}

/// 乌丝栏：版框与界行的线型。长度均为引擎单位。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RulingSpec {
    pub kind: RulingKind,
    pub frame: FrameStyle,
    /// 外框线宽（粗）
    pub outer_width: f32,
    /// 内框线宽（细）
    pub inner_width: f32,
    /// 外框与内框之间的净空
    pub gap: f32,
    /// 界行线宽
    pub line_width: f32,
    /// 版框、版心边线与鱼尾的颜色。`None` 跟 `kind` 走（见 [`RulingKind::frame_color`]）
    pub frame_color: Option<Color>,
    /// 界行颜色。`None` 跟 `kind` 走；`kind` 为 [`RulingKind::None`] 时始终不画界行
    pub line_color: Option<Color>,
}

impl RulingSpec {
    /// 四周双边乌丝栏，线宽按字号比例取（对齐样例侧车：字号 7.5mm 时外 0.7、内 0.25、距 1.2、界行 0.2）。
    pub fn wusi(font_size: f32) -> Self {
        Self {
            kind: RulingKind::Wusi,
            frame: FrameStyle::DoubleAll,
            outer_width: 0.09 * font_size,
            inner_width: 0.035 * font_size,
            gap: 0.16 * font_size,
            line_width: 0.03 * font_size,
            frame_color: None,
            line_color: None,
        }
    }

    /// 刻本朱印本式：四周单边**深绛粗框** + **发丝淡灰界行**，框与界行色差、线宽层级分明
    /// （对齐《通鑑紀事本末》：框约 0.08em，界行约 0.012em）。
    pub fn zhusi_fine(font_size: f32) -> Self {
        Self {
            kind: RulingKind::Zhusi,
            frame: FrameStyle::Single,
            outer_width: 0.08 * font_size,
            inner_width: 0.03 * font_size,
            gap: 0.12 * font_size,
            line_width: 0.012 * font_size,
            frame_color: Some(Color::Crimson),
            line_color: Some(Color::Hairline),
        }
    }

    /// 雅墨刻本式：四周单边**清瘦墨框** + **发丝淡灰界行**（对齐《心經》雅墨刻本：框约 0.055em，界行约 0.012em）。
    /// 与 [`RulingSpec::zhusi_fine`] 同一套线宽层级，只是框换成墨色、更细，不抢正文。
    pub fn wusi_fine(font_size: f32) -> Self {
        Self {
            kind: RulingKind::Wusi,
            frame: FrameStyle::Single,
            outer_width: 0.055 * font_size,
            inner_width: 0.03 * font_size,
            gap: 0.12 * font_size,
            line_width: 0.012 * font_size,
            frame_color: Some(Color::Ink),
            line_color: Some(Color::Hairline),
        }
    }

    /// 单独指定版框（含版心边线、鱼尾）颜色。
    pub fn with_frame_color(mut self, color: Color) -> Self {
        self.frame_color = Some(color);
        self
    }

    /// 单独指定界行颜色。
    pub fn with_line_color(mut self, color: Color) -> Self {
        self.line_color = Some(color);
        self
    }

    /// 单独指定界行线宽。
    pub fn with_line_width(mut self, width: f32) -> Self {
        self.line_width = width;
        self
    }

    /// 实际的版框色：显式指定优先，否则跟 `kind`。
    pub fn resolved_frame_color(&self) -> Color {
        self.frame_color.unwrap_or(self.kind.frame_color())
    }

    /// 实际的界行色；`None` 不画界行（`kind` 为 `None`）。
    pub fn resolved_line_color(&self) -> Option<Color> {
        self.kind.line_color().map(|c| self.line_color.unwrap_or(c))
    }

    pub fn with_kind(mut self, kind: RulingKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn with_frame(mut self, frame: FrameStyle) -> Self {
        self.frame = frame;
        self
    }

    fn double_band(&self) -> f32 {
        self.outer_width + self.gap + self.inner_width
    }

    /// 版框占去的厚度（左右, 上下）：版框外缘到版框内侧面的距离。
    pub fn insets(&self) -> (f32, f32) {
        match self.frame {
            FrameStyle::DoubleAll => (self.double_band(), self.double_band()),
            FrameStyle::DoubleSides => (self.double_band(), self.outer_width),
            FrameStyle::Single => (self.outer_width, self.outer_width),
            FrameStyle::None => (0.0, 0.0),
        }
    }
}

/// 鱼尾样式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FishtailStyle {
    /// 黑鱼尾：实心
    Black,
    /// 白鱼尾：只勾轮廓
    White,
    /// 扁平轻量黑鱼尾：实心，但只有黑鱼尾约六成高、缺口浅而窄，不抢正文视觉
    Flat,
}

impl FishtailStyle {
    /// 鱼尾高度占版心宽的比例。
    pub fn height_ratio(self) -> f32 {
        match self {
            FishtailStyle::Black | FishtailStyle::White => FISHTAIL_HEIGHT,
            FishtailStyle::Flat => FLAT_FISHTAIL_HEIGHT,
        }
    }

    /// 分叉缺口深度占鱼尾高度的比例。
    pub fn notch_ratio(self) -> f32 {
        match self {
            FishtailStyle::Black | FishtailStyle::White => FISHTAIL_NOTCH,
            FishtailStyle::Flat => FLAT_FISHTAIL_NOTCH,
        }
    }
}

/// 版心（中缝）。上下各一只鱼尾即「双鱼尾」。
#[derive(Debug, Clone, PartialEq)]
pub struct BanxinSpec {
    /// 版心宽（引擎单位）
    pub width: f32,
    /// 上鱼尾：平边朝上、分叉朝下（`None` 不画）
    pub upper: Option<FishtailStyle>,
    /// 下鱼尾：平边朝下、分叉朝上（`None` 不画）
    pub lower: Option<FishtailStyle>,
    /// 版心书名 / 篇名，竖排小字，排在上鱼尾之下
    pub title: String,
    /// 版心字号
    pub title_size: f32,
    /// 是否在下鱼尾之下印汉字叶码
    pub leaf_number: bool,
    /// 鱼尾颜色。`None` 跟版框色（旧版行为）；三段式版心用 [`Color::Ink`]，深绛框里的鱼尾仍是墨黑
    pub fishtail_color: Option<Color>,
    /// 上、下鱼尾顶边 / 底边在版框内高中的位置（自上而下的比例）
    pub upper_at: f32,
    pub lower_at: f32,
    /// 上鱼尾上方的短栏题（如书名简称）。`None` 留白
    pub top_label: Option<String>,
    /// 下鱼尾下方、叶码之上的总书名。`None` 不印
    pub book_title: Option<String>,
    /// 短栏题与总书名的字号
    pub label_size: f32,
    /// 叶码字号。`None` 同 `title_size`（旧版行为）；给了就按「小号叶码」排在总书名之后
    pub leaf_size: Option<f32>,
}

impl BanxinSpec {
    /// 双黑鱼尾、带叶码，版心字号取版心宽的 0.6。
    pub fn new(width: f32, title: &str) -> Self {
        Self {
            width,
            upper: Some(FishtailStyle::Black),
            lower: Some(FishtailStyle::Black),
            title: title.to_owned(),
            title_size: 0.6 * width,
            leaf_number: true,
            fishtail_color: None,
            upper_at: UPPER_FISHTAIL_AT,
            lower_at: LOWER_FISHTAIL_AT,
            top_label: None,
            book_title: None,
            label_size: 0.42 * width,
            leaf_size: None,
        }
    }

    /// 三段式版心：上鱼尾之上留白（或放短栏题）、两鱼尾之间印卷名 / 篇名、
    /// 下鱼尾之下印总书名（可选）与小号叶码；两只扁平墨黑鱼尾。
    pub fn three_section(width: f32, title: &str) -> Self {
        Self {
            upper: Some(FishtailStyle::Flat),
            lower: Some(FishtailStyle::Flat),
            fishtail_color: Some(Color::Ink),
            upper_at: 0.20,
            lower_at: 0.72,
            leaf_size: Some(0.5 * width),
            ..Self::new(width, title)
        }
    }

    /// 上鱼尾上方的短栏题。
    pub fn with_top_label(mut self, label: &str) -> Self {
        self.top_label = Some(label.to_owned());
        self
    }

    /// 下鱼尾下方的总书名。
    pub fn with_book_title(mut self, title: &str) -> Self {
        self.book_title = Some(title.to_owned());
        self
    }

    /// 单独指定鱼尾颜色。
    pub fn with_fishtail_color(mut self, color: Color) -> Self {
        self.fishtail_color = Some(color);
        self
    }

    /// 小号叶码的字号。
    pub fn with_leaf_size(mut self, size: f32) -> Self {
        self.leaf_size = Some(size);
        self
    }

    /// 上、下鱼尾在版框内高中的位置（自上而下的比例）。
    pub fn with_fishtail_positions(mut self, upper_at: f32, lower_at: f32) -> Self {
        self.upper_at = upper_at;
        self.lower_at = lower_at;
        self
    }

    pub fn with_fishtails(
        mut self,
        upper: Option<FishtailStyle>,
        lower: Option<FishtailStyle>,
    ) -> Self {
        self.upper = upper;
        self.lower = lower;
        self
    }
}

/// 一页是单个半叶还是整个筒子页。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LeafLayout {
    /// 单半叶：一块版框，不画版心
    HalfLeaf,
    /// 筒子页：右半叶 + 版心 + 左半叶
    #[default]
    Spread,
}

/// 鱼尾高度占版心宽的比例；分叉深度占鱼尾高度的比例。
const FISHTAIL_HEIGHT: f32 = 0.55;
const FISHTAIL_NOTCH: f32 = 0.5;
/// 扁平鱼尾：高度占版心宽的比例、缺口占高度的比例。
const FLAT_FISHTAIL_HEIGHT: f32 = 0.3;
const FLAT_FISHTAIL_NOTCH: f32 = 0.45;
/// 上鱼尾顶边、下鱼尾底边在版框内高中的位置（自上而下的比例）。
const UPPER_FISHTAIL_AT: f32 = 0.18;
const LOWER_FISHTAIL_AT: f32 = 0.82;

/// 整叶版式：行款 + 乌丝栏 + 版心 + 半叶/筒子页。
#[derive(Debug, Clone, PartialEq)]
pub struct BookSpec {
    /// 行款。`columns` 是**每半叶**的列数。
    pub grid: PageSpec,
    pub layout: LeafLayout,
    pub ruling: RulingSpec,
    /// 版心；只在 `Spread` 下绘制
    pub banxin: Option<BanxinSpec>,
    /// 版框内侧到首字 / 末字的上下留白
    pub padding: f32,
}

impl BookSpec {
    /// 单半叶、四周双边乌丝栏、无版心，上下留白 0.25em。
    pub fn new(grid: PageSpec) -> Self {
        Self {
            grid,
            layout: LeafLayout::HalfLeaf,
            ruling: RulingSpec::wusi(grid.font_size),
            banxin: None,
            padding: 0.25 * grid.font_size,
        }
    }

    /// 改为筒子页，并设置版心。
    pub fn spread(mut self, banxin: BanxinSpec) -> Self {
        self.layout = LeafLayout::Spread;
        self.banxin = Some(banxin);
        self
    }

    pub fn with_ruling(mut self, ruling: RulingSpec) -> Self {
        self.ruling = ruling;
        self
    }

    pub fn with_padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }

    /// 一页有几个半叶。
    pub fn halves(&self) -> usize {
        match self.layout {
            LeafLayout::HalfLeaf => 1,
            LeafLayout::Spread => 2,
        }
    }

    /// 实际绘制的版心宽（半叶模式为 0）。
    pub fn banxin_width(&self) -> f32 {
        match (self.layout, &self.banxin) {
            (LeafLayout::Spread, Some(banxin)) => banxin.width,
            _ => 0.0,
        }
    }

    fn half_width(&self) -> f32 {
        self.grid.block_size().0
    }

    /// 版框内的尺寸（宽, 高）。
    pub fn content_size(&self) -> (f32, f32) {
        (
            self.halves() as f32 * self.half_width() + self.banxin_width(),
            self.grid.block_size().1 + 2.0 * self.padding,
        )
    }

    /// 整页（含版框）的尺寸（宽, 高）——即 `DisplayList::size`。
    pub fn page_size(&self) -> (f32, f32) {
        let (w, h) = self.content_size();
        let (ih, iv) = self.ruling.insets();
        (w + 2.0 * ih, h + 2.0 * iv)
    }

    /// 一页装得下多少格。
    pub fn cells_per_page(&self) -> usize {
        self.halves() * self.grid.cells()
    }

    /// 第 `half` 个半叶（0 = 右/前叶）的右缘 x。
    pub(crate) fn half_right(&self, half: usize) -> f32 {
        self.ruling.insets().0 + half as f32 * (self.half_width() + self.banxin_width())
    }

    /// 页内第 `index` 格（字形）的原点。超出一页返回 `None`。
    pub fn cell_origin(&self, index: usize) -> Option<Point> {
        let per_half = self.grid.cells();
        if index >= self.cells_per_page() || per_half == 0 {
            return None;
        }
        let rows = self.grid.rows();
        let (half, local) = (index / per_half, index % per_half);
        let (column, row) = (local / rows, local % rows);
        Some(Point {
            x: self.half_right(half) + column as f32 * self.grid.pitch() + self.grid.column_inset(),
            y: self.ruling.insets().1
                + self.padding
                + row as f32 * self.grid.row_step()
                + self.grid.row_inset(),
        })
    }

    /// 排版并分页：返回每页一份显示列表（至少一页）。第 `i` 页的叶码是 `i + 1`。
    ///
    /// 每页先画版框、界行、版心，再画正文与句读。不丢字。
    pub fn layout(&self, source: &str, mode: PunctMode) -> Vec<DisplayList> {
        let per_page = self.cells_per_page().max(1);
        let placed = flow(source, mode, self.grid.rows());
        let last_cell = placed
            .iter()
            .filter_map(|p| match p {
                Placed::Glyph { cell, .. } => Some(*cell),
                Placed::Mark { .. } => None,
            })
            .max();
        let page_count = last_cell.map_or(1, |cell| cell / per_page + 1);

        let mut pages: Vec<DisplayList> = (0..page_count)
            .map(|index| self.skeleton(index as u32 + 1))
            .collect();
        let size = self.grid.font_size;
        for p in placed {
            match p {
                Placed::Glyph { ch, cell } => {
                    if let Some(origin) = self.cell_origin(cell % per_page) {
                        pages[cell / per_page]
                            .items
                            .push(Item::Glyph(Glyph::new(ch, origin, size)));
                    }
                }
                Placed::Mark { anchor, filled } => {
                    if let Some(origin) = self.cell_origin(anchor % per_page) {
                        pages[anchor / per_page]
                            .items
                            .push(Item::Mark(judou_mark(origin, size, filled)));
                    }
                }
            }
        }
        pages
    }

    /// 一页的骨架：版框、界行、版心（叶码 `leaf`）。
    pub fn skeleton(&self, leaf: u32) -> DisplayList {
        let mut list = DisplayList {
            size: Some(self.page_size()),
            items: Vec::new(),
        };
        self.frame(&mut list);
        self.column_lines(&mut list);
        self.banxin_items(&mut list, leaf);
        list
    }

    fn frame(&self, list: &mut DisplayList) {
        let r = &self.ruling;
        let color = r.resolved_frame_color();
        let (w, h) = self.page_size();
        let (_, inset_v) = r.insets();
        let o = r.outer_width / 2.0;
        let i = r.outer_width + r.gap + r.inner_width / 2.0;
        match r.frame {
            FrameStyle::None => {}
            FrameStyle::Single => rect(list, o, o, w - o, h - o, r.outer_width, color),
            FrameStyle::DoubleAll => {
                rect(list, o, o, w - o, h - o, r.outer_width, color);
                rect(list, i, i, w - i, h - i, r.inner_width, color);
            }
            FrameStyle::DoubleSides => {
                rect(list, o, o, w - o, h - o, r.outer_width, color);
                for x in [i, w - i] {
                    line(list, (x, inset_v), (x, h - inset_v), r.inner_width, color);
                }
            }
        }
    }

    /// 列间界行：每半叶 `columns - 1` 条；筒子页无版心时两半叶之间再加一条。
    fn column_lines(&self, list: &mut DisplayList) {
        let r = &self.ruling;
        let Some(color) = r.resolved_line_color() else {
            return;
        };
        let (_, h) = self.page_size();
        let (_, inset_v) = r.insets();
        let pitch = self.grid.pitch();
        for half in 0..self.halves() {
            let right = self.half_right(half);
            for k in 1..self.grid.columns {
                let x = right + k as f32 * pitch;
                line(list, (x, inset_v), (x, h - inset_v), r.line_width, color);
            }
        }
        if self.layout == LeafLayout::Spread && self.banxin_width() == 0.0 {
            let x = self.half_right(1);
            line(list, (x, inset_v), (x, h - inset_v), r.line_width, color);
        }
    }

    fn banxin_items(&self, list: &mut DisplayList, leaf: u32) {
        let (LeafLayout::Spread, Some(banxin)) = (self.layout, &self.banxin) else {
            return;
        };
        let r = &self.ruling;
        let color = r.resolved_frame_color();
        let (_, h) = self.page_size();
        let (_, inset_v) = r.insets();
        let content_h = h - 2.0 * inset_v;
        let right = self.half_right(0) + self.half_width();
        let left = right + banxin.width;
        let mid = (right + left) / 2.0;

        // 版心左右边线
        for x in [right, left] {
            line(list, (x, inset_v), (x, h - inset_v), r.line_width, color);
        }

        let tail_color = banxin.fishtail_color.unwrap_or(color);
        let upper_top = inset_v + banxin.upper_at * content_h;
        let lower_bottom = inset_v + banxin.lower_at * content_h;
        // 两只鱼尾可以是不同样式（扁平 / 黑），各自取高与缺口
        let tail_h_of = |style: FishtailStyle| style.height_ratio() * banxin.width;
        let upper_h = banxin.upper.map_or(0.0, tail_h_of);

        if let Some(style) = banxin.upper {
            // 平边在上，分叉朝下
            let tail_h = tail_h_of(style);
            let notch = style.notch_ratio() * tail_h;
            let pts = [
                (right, upper_top),
                (left, upper_top),
                (left, upper_top + tail_h),
                (mid, upper_top + tail_h - notch),
                (right, upper_top + tail_h),
            ];
            list.items.push(Item::Polygon(fishtail(
                &pts,
                style,
                tail_color,
                r.line_width,
            )));
        }
        if let Some(style) = banxin.lower {
            // 平边在下，分叉朝上
            let tail_h = tail_h_of(style);
            let notch = style.notch_ratio() * tail_h;
            let pts = [
                (right, lower_bottom),
                (left, lower_bottom),
                (left, lower_bottom - tail_h),
                (mid, lower_bottom - tail_h + notch),
                (right, lower_bottom - tail_h),
            ];
            list.items.push(Item::Polygon(fishtail(
                &pts,
                style,
                tail_color,
                r.line_width,
            )));
        }

        let column = |text: &str, top: f32, size: f32, list: &mut DisplayList| -> f32 {
            let x = right + (banxin.width - size) / 2.0;
            let mut n = 0;
            for (k, ch) in text.chars().enumerate() {
                let y = top + k as f32 * size;
                list.items
                    .push(Item::Glyph(Glyph::new(ch, Point { x, y }, size)));
                n = k + 1;
            }
            top + n as f32 * size
        };
        let ts = banxin.title_size;
        // 上段：短栏题自版框顶端往下排，不压上鱼尾
        if let Some(label) = &banxin.top_label {
            column(
                label,
                inset_v + 0.4 * banxin.label_size,
                banxin.label_size,
                list,
            );
        }
        // 中段：书名 / 篇名，排在上鱼尾之下
        let title_top = upper_top + upper_h + 0.4 * ts;
        column(&banxin.title, title_top, ts, list);
        // 下段：总书名，再小号叶码（没给 `leaf_size` 时是旧版：叶码同书名字号、紧贴下鱼尾）
        let ls = banxin.leaf_size.unwrap_or(ts);
        let mut below = lower_bottom
            + if banxin.leaf_size.is_some() {
                0.5 * ls
            } else {
                0.4 * ts
            };
        if let Some(book) = &banxin.book_title {
            below = column(
                book,
                lower_bottom + 0.5 * banxin.label_size,
                banxin.label_size,
                list,
            ) + 0.6 * ls;
        }
        if banxin.leaf_number {
            column(&hanzi_numeral(leaf), below, ls, list);
        }
    }
}

fn fishtail(pts: &[(f32, f32)], style: FishtailStyle, color: Color, width: f32) -> Polygon {
    Polygon {
        points: pts.iter().map(|&(x, y)| Point { x, y }).collect(),
        fill: match style {
            FishtailStyle::Black | FishtailStyle::Flat => Some(color),
            FishtailStyle::White => None,
        },
        stroke: match style {
            FishtailStyle::Black | FishtailStyle::Flat => None,
            FishtailStyle::White => Some((color, width)),
        },
    }
}

fn line(list: &mut DisplayList, from: (f32, f32), to: (f32, f32), width: f32, color: Color) {
    list.items.push(Item::Stroke(Stroke {
        from: Point {
            x: from.0,
            y: from.1,
        },
        to: Point { x: to.0, y: to.1 },
        width,
        color,
    }));
}

/// 四条边：上、左（x 大）、下、右（x 小）。
fn rect(list: &mut DisplayList, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color) {
    line(list, (x0, y0), (x1, y0), width, color);
    line(list, (x1, y0), (x1, y1), width, color);
    line(list, (x1, y1), (x0, y1), width, color);
    line(list, (x0, y1), (x0, y0), width, color);
}

const DIGITS: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];

/// 汉字数字，用于叶码、卷次：`1 → 一`、`10 → 十`、`105 → 一百零五`、`10010 → 一万零一十`。
/// `0 → 零`。适用于一亿以下。
pub fn hanzi_numeral(n: u32) -> String {
    if n == 0 {
        return "零".to_owned();
    }
    let mut out = String::new();
    let (high, low) = (n / 10_000, n % 10_000);
    if high > 0 {
        out.push_str(&hanzi_numeral(high));
        out.push('万');
        if low > 0 && low < 1000 {
            out.push('零');
        }
    }
    if low > 0 {
        section(low, &mut out);
    }
    out
}

/// 一万以内的一节。开头的「一十」省作「十」。
fn section(n: u32, out: &mut String) {
    let mut started = false;
    let mut pending_zero = false;
    for (base, unit) in [
        (1000, Some('千')),
        (100, Some('百')),
        (10, Some('十')),
        (1, None),
    ] {
        let digit = (n / base % 10) as usize;
        if digit == 0 {
            pending_zero |= started;
            continue;
        }
        if pending_zero {
            out.push('零');
            pending_zero = false;
        }
        if !(digit == 1 && base == 10 && out.is_empty()) {
            out.push(DIGITS[digit]);
        }
        if let Some(unit) = unit {
            out.push(unit);
        }
        started = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-3;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < EPS
    }

    /// 字号 10、列距 12，每半叶 3 列 × 4 字；线宽取整数好算。
    fn ruling() -> RulingSpec {
        RulingSpec {
            kind: RulingKind::Wusi,
            frame: FrameStyle::DoubleAll,
            outer_width: 2.0,
            inner_width: 1.0,
            gap: 3.0,
            line_width: 0.5,
            frame_color: None,
            line_color: None,
        }
    }

    fn half_leaf() -> BookSpec {
        BookSpec::new(PageSpec::new(3, 4, 10.0).with_column_pitch(12.0))
            .with_ruling(ruling())
            .with_padding(2.0)
    }

    fn spread() -> BookSpec {
        half_leaf().spread(BanxinSpec::new(16.0, "心經"))
    }

    #[test]
    fn hanzi_numerals() {
        let cases = [
            (0, "零"),
            (1, "一"),
            (9, "九"),
            (10, "十"),
            (11, "十一"),
            (20, "二十"),
            (21, "二十一"),
            (100, "一百"),
            (105, "一百零五"),
            (110, "一百一十"),
            (1001, "一千零一"),
            (1010, "一千零一十"),
            (10000, "一万"),
            (10010, "一万零一十"),
            (23456, "二万三千四百五十六"),
        ];
        for (n, want) in cases {
            assert_eq!(hanzi_numeral(n), want, "{n}");
        }
    }

    #[test]
    fn double_frame_insets_and_page_size() {
        let b = half_leaf();
        assert_eq!(b.ruling.insets(), (6.0, 6.0));
        // 内容 36 × (40 + 2×2)，再加两侧 6
        assert_eq!(b.content_size(), (36.0, 44.0));
        assert_eq!(b.page_size(), (48.0, 56.0));
    }

    #[test]
    fn double_frame_draws_thick_outer_and_thin_inner_rectangles() {
        let page = half_leaf().skeleton(1);
        let frame: Vec<_> = page.strokes().take(8).collect();
        // 外框中线在 1（=2/2），内框中线在 2+3+0.5 = 5.5
        assert!(frame[..4].iter().all(|s| s.width == 2.0));
        assert!(frame[4..].iter().all(|s| s.width == 1.0));
        assert_eq!(frame[0].from, Point { x: 1.0, y: 1.0 });
        assert_eq!(frame[0].to, Point { x: 47.0, y: 1.0 });
        assert_eq!(frame[4].from, Point { x: 5.5, y: 5.5 });
        assert_eq!(frame[6].from, Point { x: 42.5, y: 50.5 });
    }

    #[test]
    fn double_sides_frame_is_single_on_top_and_bottom() {
        let b = half_leaf().with_ruling(ruling().with_frame(FrameStyle::DoubleSides));
        assert_eq!(b.ruling.insets(), (6.0, 2.0));
        let page = b.skeleton(1);
        // 外框 4 + 左右内线 2 + 界行 2
        assert_eq!(page.strokes().count(), 8);
        let inner: Vec<_> = page.strokes().skip(4).take(2).collect();
        assert!(inner.iter().all(|s| s.from.x == s.to.x && s.width == 1.0));
    }

    #[test]
    fn single_and_none_frames() {
        let single = half_leaf().with_ruling(ruling().with_frame(FrameStyle::Single));
        assert_eq!(single.ruling.insets(), (2.0, 2.0));
        assert_eq!(single.skeleton(1).strokes().count(), 4 + 2);
        let none = half_leaf().with_ruling(ruling().with_frame(FrameStyle::None));
        assert_eq!(none.ruling.insets(), (0.0, 0.0));
        assert_eq!(none.skeleton(1).strokes().count(), 2);
    }

    #[test]
    fn column_lines_sit_between_columns_and_span_the_frame() {
        let page = half_leaf().skeleton(1);
        let lines: Vec<_> = page.strokes().skip(8).collect();
        assert_eq!(lines.len(), 2, "3 列只有 2 条界行");
        // 右缘 6，列距 12
        assert_eq!(lines[0].from, Point { x: 18.0, y: 6.0 });
        assert_eq!(lines[0].to, Point { x: 18.0, y: 50.0 });
        assert_eq!(lines[1].from.x, 30.0);
        assert!(
            lines
                .iter()
                .all(|s| s.width == 0.5 && s.color == Color::Ink)
        );
    }

    #[test]
    fn zhusi_is_vermilion_and_no_ruling_draws_no_column_lines() {
        let zhusi = half_leaf().with_ruling(ruling().with_kind(RulingKind::Zhusi));
        assert!(
            zhusi
                .skeleton(1)
                .strokes()
                .all(|s| s.color == Color::Vermilion)
        );
        let bare = half_leaf().with_ruling(ruling().with_kind(RulingKind::None));
        let page = bare.skeleton(1);
        assert_eq!(page.strokes().count(), 8, "只剩双边框");
        assert!(page.strokes().all(|s| s.color == Color::Ink));
    }

    #[test]
    fn frame_and_column_lines_take_independent_colors_and_widths() {
        let spec = half_leaf().with_ruling(
            ruling()
                .with_frame(FrameStyle::Single)
                .with_frame_color(Color::Crimson)
                .with_line_color(Color::Hairline)
                .with_line_width(0.1),
        );
        let page = spec.skeleton(1);
        let strokes: Vec<_> = page.strokes().collect();
        // 单边框 4 条 + 3 列 2 条界行
        assert_eq!(strokes.len(), 6);
        assert!(
            strokes[..4]
                .iter()
                .all(|s| s.color == Color::Crimson && s.width == 2.0)
        );
        assert!(
            strokes[4..]
                .iter()
                .all(|s| s.color == Color::Hairline && s.width == 0.1)
        );
        // 无界行时显式界行色也不会把界行画出来
        let bare = half_leaf().with_ruling(
            ruling()
                .with_kind(RulingKind::None)
                .with_line_color(Color::Hairline),
        );
        assert_eq!(bare.skeleton(1).strokes().count(), 8);
        // 不指定时仍跟 kind 走
        assert_eq!(ruling().resolved_frame_color(), Color::Ink);
        assert_eq!(
            ruling().with_kind(RulingKind::Zhusi).resolved_line_color(),
            Some(Color::Vermilion)
        );
    }

    #[test]
    fn wusi_fine_is_a_slim_ink_single_frame_over_hairline_columns() {
        let r = RulingSpec::wusi_fine(10.0);
        assert_eq!(r.kind, RulingKind::Wusi);
        assert_eq!(r.frame, FrameStyle::Single);
        assert_eq!(r.resolved_frame_color(), Color::Ink);
        assert_eq!(r.resolved_line_color(), Some(Color::Hairline));
        // 比朱丝栏的深绛框更清瘦，界行同为发丝
        let z = RulingSpec::zhusi_fine(10.0);
        assert!(r.outer_width < z.outer_width);
        assert_eq!(r.line_width, z.line_width);
        assert!(r.outer_width > 4.0 * r.line_width, "框与界行层级分明");
        let spread = BookSpec::new(PageSpec::new(3, 4, 10.0).with_column_pitch(15.0))
            .with_ruling(r)
            .spread(BanxinSpec::new(16.0, "敘"));
        let page = spread.skeleton(1);
        // 外框、版心边线与鱼尾是墨色实体，界行是发丝淡灰
        assert!(page.polygons().all(|p| p.fill == Some(Color::Ink)));
        let lines = page
            .strokes()
            .filter(|s| s.color == Color::Hairline)
            .count();
        assert_eq!(lines, 4, "两个半叶各 2 条界行");
        assert!(page.strokes().all(|s| s.color != Color::Crimson));
    }

    #[test]
    fn zhusi_fine_is_a_heavy_crimson_single_frame_over_hairline_columns() {
        let r = RulingSpec::zhusi_fine(10.0);
        assert_eq!(r.frame, FrameStyle::Single);
        assert_eq!(r.resolved_frame_color(), Color::Crimson);
        assert_eq!(r.resolved_line_color(), Some(Color::Hairline));
        assert!(r.outer_width > 4.0 * r.line_width, "框与界行线宽层级要分明");
        let spread = BookSpec::new(PageSpec::new(3, 4, 10.0).with_column_pitch(15.0))
            .with_ruling(r)
            .spread(BanxinSpec::new(16.0, "敘"));
        let page = spread.skeleton(1);
        assert!(page.polygons().all(|p| p.fill == Some(Color::Crimson)));
        let lines: Vec<_> = page
            .strokes()
            .filter(|s| s.color == Color::Hairline)
            .collect();
        assert_eq!(lines.len(), 4, "两个半叶各 2 条界行");
    }

    #[test]
    fn row_pitch_grows_the_page_and_steps_cells_down() {
        let spec = BookSpec::new(
            PageSpec::new(3, 4, 10.0)
                .with_column_pitch(12.0)
                .with_row_pitch(11.0),
        )
        .with_ruling(ruling())
        .with_padding(2.0);
        // 版框厚 6、留白 2：内高 4 × 11 + 4 = 48，页高 60
        assert!(close(spec.page_size().1, 60.0));
        let a = spec.cell_origin(0).unwrap();
        let b = spec.cell_origin(1).unwrap();
        assert!(close(a.y, 8.5) && close(b.y - a.y, 11.0));
        let pages = spec.layout("天地玄黃", PunctMode::None);
        let ys: Vec<f32> = pages[0].glyphs().map(|g| g.origin.y).collect();
        assert!(ys.windows(2).all(|w| close(w[1] - w[0], 11.0)));
    }

    #[test]
    fn spread_puts_banxin_between_the_two_halves() {
        let b = spread();
        assert_eq!(b.content_size(), (36.0 * 2.0 + 16.0, 44.0));
        assert_eq!(b.page_size(), (100.0, 56.0));
        assert_eq!(b.cells_per_page(), 24);
        // 右半叶第 0 格
        assert_eq!(b.cell_origin(0), Some(Point { x: 7.0, y: 8.0 }));
        // 左半叶第 0 格：右缘 6 + 36 + 16 = 58，居中缩进 1
        assert_eq!(b.cell_origin(12), Some(Point { x: 59.0, y: 8.0 }));
        assert_eq!(b.cell_origin(24), None);
        // 版心左右边线在 42 与 58
        let page = b.skeleton(1);
        let xs: Vec<f32> = page.strokes().skip(8 + 4).map(|s| s.from.x).collect();
        assert_eq!(xs, vec![42.0, 58.0]);
    }

    #[test]
    fn spread_has_column_lines_in_both_halves() {
        let page = spread().skeleton(1);
        // 外框 4 + 内框 4 + 每半叶 2 条界行 ×2 + 版心边线 2
        assert_eq!(page.strokes().count(), 4 + 4 + 4 + 2);
    }

    #[test]
    fn spread_without_banxin_still_separates_the_halves() {
        let mut b = spread();
        b.banxin = None;
        assert_eq!(b.banxin_width(), 0.0);
        let page = b.skeleton(1);
        assert_eq!(page.strokes().count(), 4 + 4 + 4 + 1);
        assert_eq!(page.polygons().count(), 0);
    }

    /// 无框、无界行、无版心的单页（现代整理本）。
    fn bare() -> BookSpec {
        BookSpec::new(PageSpec::new(6, 4, 10.0).with_column_pitch(12.0))
            .with_ruling(
                ruling()
                    .with_kind(RulingKind::None)
                    .with_frame(FrameStyle::None),
            )
            .with_padding(2.0)
    }

    #[test]
    fn bare_half_leaf_skeleton_is_only_a_size() {
        let b = bare();
        assert_eq!(b.halves(), 1);
        assert_eq!(b.banxin_width(), 0.0);
        // 6 列 × 12 宽，4 格 × 10 高 + 上下留白 2×2；没有版框厚度
        assert_eq!(b.page_size(), (72.0, 44.0));
        assert_eq!(b.cells_per_page(), 24);
        assert_eq!(b.cell_origin(0), Some(Point { x: 1.0, y: 2.0 }));
        assert_eq!(b.cell_origin(24), None);
        let page = b.skeleton(1);
        assert_eq!(page.size, Some((72.0, 44.0)));
        assert!(page.items.is_empty(), "0 条线、0 个鱼尾、0 个字");
        assert_eq!(page.strokes().count(), 0);
        assert_eq!(page.polygons().count(), 0);
        // 即便带着版心规格也不会画
        let mut with = b.clone();
        with.banxin = Some(BanxinSpec::new(16.0, "心經"));
        assert!(with.skeleton(1).items.is_empty());
        assert_eq!(with.page_size(), b.page_size());
    }

    #[test]
    fn half_leaf_never_draws_banxin() {
        let b = half_leaf();
        let mut with = b.clone();
        with.banxin = Some(BanxinSpec::new(16.0, "心經"));
        assert_eq!(with.page_size(), b.page_size());
        assert_eq!(with.skeleton(1).polygons().count(), 0);
        assert_eq!(with.skeleton(1).glyphs().count(), 0);
    }

    #[test]
    fn black_fishtails_are_filled_and_point_toward_the_title() {
        let page = spread().skeleton(1);
        let tails: Vec<_> = page.polygons().collect();
        assert_eq!(tails.len(), 2, "双鱼尾");
        let (upper, lower) = (tails[0], tails[1]);
        assert_eq!(upper.fill, Some(Color::Ink));
        assert_eq!(upper.stroke, None);
        assert_eq!(upper.points.len(), 5);
        // 跨满版心宽
        assert!(close(upper.points[0].x, 42.0) && close(upper.points[1].x, 58.0));
        // 上鱼尾：平边在上，分叉点在中线、比两角高
        let notch = upper.points[3];
        assert!(close(notch.x, 50.0));
        assert!(notch.y > upper.points[0].y && notch.y < upper.points[2].y);
        // 下鱼尾：平边在下，分叉点比两角低
        let notch = lower.points[3];
        assert!(notch.y < lower.points[0].y && notch.y > lower.points[2].y);
        assert!(lower.points[0].y > upper.points[0].y);
    }

    #[test]
    fn white_fishtail_is_outlined_only() {
        let b = half_leaf()
            .spread(BanxinSpec::new(16.0, "心經").with_fishtails(Some(FishtailStyle::White), None));
        let page = b.skeleton(1);
        let tails: Vec<_> = page.polygons().collect();
        assert_eq!(tails.len(), 1, "单鱼尾");
        assert_eq!(tails[0].fill, None);
        assert_eq!(tails[0].stroke, Some((Color::Ink, 0.5)));
    }

    #[test]
    fn banxin_prints_title_then_leaf_number_centered() {
        // 版心要排得下书名，列得够长：每列 12 字
        let tall = BookSpec::new(PageSpec::new(3, 12, 10.0).with_column_pitch(12.0))
            .with_ruling(ruling())
            .spread(BanxinSpec::new(16.0, "心經"));
        let page = tall.skeleton(12);
        assert_eq!(page.text(), "心經十二");
        let glyphs: Vec<_> = page.glyphs().collect();
        // 版心字号 0.6×16 = 9.6，居中：42 + (16-9.6)/2 = 45.2
        assert!(
            glyphs
                .iter()
                .all(|g| close(g.origin.x, 45.2) && close(g.size, 9.6))
        );
        // 书名在上鱼尾之下，叶码在下鱼尾之下
        let tails: Vec<_> = page.polygons().collect();
        assert!(glyphs[0].origin.y > tails[0].points[2].y);
        assert!(glyphs[2].origin.y > tails[1].points[0].y);
        // 书名末字的下缘不压下鱼尾
        assert!(glyphs[1].origin.y + glyphs[1].size < tails[1].points[2].y);
    }

    #[test]
    fn layout_draws_skeleton_before_text() {
        let pages = spread().layout("天地", PunctMode::Normal);
        let items = &pages[0].items;
        let first_text = items
            .iter()
            .position(|i| matches!(i, Item::Glyph(g) if g.ch == '天'))
            .unwrap();
        assert!(
            items[..first_text]
                .iter()
                .all(|i| !matches!(i, Item::Mark(_)))
        );
        assert!(matches!(items[0], Item::Stroke(_)));
        assert_eq!(pages[0].size, Some((100.0, 56.0)));
    }

    #[test]
    fn empty_source_still_gives_one_blank_leaf() {
        let pages = spread().layout("", PunctMode::Judou);
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].text(), "心經一");
    }

    /// 正文字（去掉版心书名与叶码）。
    fn body(page: &DisplayList) -> String {
        page.glyphs()
            .filter(|g| g.size == 10.0)
            .map(|g| g.ch)
            .collect()
    }

    #[test]
    fn text_flows_from_right_half_to_left_half() {
        let src = "一二三四五六七八九十甲乙丙";
        let pages = spread().layout(src, PunctMode::None);
        assert_eq!(pages.len(), 1);
        let glyphs: Vec<_> = pages[0].glyphs().filter(|g| g.size == 10.0).collect();
        // 第 12 字（丙）是左半叶第一格
        assert_eq!(glyphs[12].ch, '丙');
        assert_eq!(glyphs[12].origin, Point { x: 59.0, y: 8.0 });
        // 第 11 字（乙）是右半叶最后一格：第 2 列第 3 行
        assert_eq!(glyphs[11].origin, Point { x: 31.0, y: 38.0 });
    }

    #[test]
    fn overflow_opens_a_new_leaf_without_dropping_text() {
        let src: String = "天地玄黄宇宙洪荒".chars().cycle().take(30).collect();
        let pages = spread().layout(&src, PunctMode::None);
        assert_eq!(pages.len(), 2, "24 格一叶，30 字要两叶");
        let all: String = pages.iter().map(body).collect();
        assert_eq!(all, src, "跨叶不断字、不丢字");
        assert_eq!(body(&pages[1]).chars().count(), 6);
        // 第二叶从右半叶首格开始，叶码为二
        let first = pages[1].glyphs().find(|g| g.size == 10.0).unwrap();
        assert_eq!(first.origin, Point { x: 7.0, y: 8.0 });
        assert!(pages[1].text().starts_with("心經二"));
        assert!(pages[0].text().starts_with("心經一"));
    }

    #[test]
    fn half_leaf_paginates_by_half() {
        let src: String = "天".repeat(13);
        let pages = half_leaf().layout(&src, PunctMode::None);
        assert_eq!(pages.len(), 2);
        assert_eq!(body(&pages[0]).chars().count(), 12);
        assert_eq!(body(&pages[1]).chars().count(), 1);
    }

    #[test]
    fn exactly_full_page_does_not_open_an_empty_one() {
        let src: String = "天".repeat(24);
        assert_eq!(spread().layout(&src, PunctMode::None).len(), 1);
        // 尾随换列不算内容
        assert_eq!(
            spread().layout(&format!("{src}\n"), PunctMode::None).len(),
            1
        );
    }

    #[test]
    fn judou_mark_follows_its_anchor_onto_the_next_leaf() {
        // 第 25 字落在第二叶首格，其后的句号也要在第二叶
        let src = format!("{}末。", "天".repeat(24));
        let pages = spread().layout(&src, PunctMode::Judou);
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].marks().count(), 0);
        let mark = pages[1].marks().next().unwrap();
        assert!(!mark.filled);
        // 挂在第二叶首字（原点 7, 8）右下
        assert!(close(mark.center.x, 9.5) && close(mark.center.y, 15.2));
    }

    #[test]
    fn mark_at_end_of_leaf_stays_on_that_leaf() {
        let src = format!("{}，末", "天".repeat(24));
        let pages = spread().layout(&src, PunctMode::Judou);
        assert_eq!(pages[0].marks().count(), 1);
        assert_eq!(pages[1].marks().count(), 0);
    }

    #[test]
    fn newline_breaks_columns_inside_a_leaf() {
        let pages = spread().layout("題\n天", PunctMode::None);
        let glyphs: Vec<_> = pages[0].glyphs().filter(|g| g.size == 10.0).collect();
        // 第二列右缘 6 + 12，居中 +1
        assert_eq!(glyphs[1].origin, Point { x: 19.0, y: 8.0 });
    }
    // ---- 阶段 B2：扁平鱼尾与三段式版心 ----

    fn tall_spread(banxin: BanxinSpec) -> BookSpec {
        BookSpec::new(PageSpec::new(3, 16, 10.0).with_column_pitch(12.0))
            .with_ruling(ruling().with_frame_color(Color::Crimson))
            .with_padding(2.0)
            .spread(banxin)
    }

    #[test]
    fn legacy_banxin_defaults_are_unchanged() {
        let b = BanxinSpec::new(16.0, "心經");
        assert_eq!(
            (b.upper, b.lower),
            (Some(FishtailStyle::Black), Some(FishtailStyle::Black))
        );
        assert_eq!((b.upper_at, b.lower_at), (0.18, 0.82));
        assert!(b.fishtail_color.is_none() && b.top_label.is_none() && b.book_title.is_none());
        assert!(b.leaf_size.is_none());
    }

    #[test]
    fn flat_fishtail_is_a_lighter_solid_notched_band() {
        let flat = FishtailStyle::Flat;
        assert!(flat.height_ratio() < 0.6 * FishtailStyle::Black.height_ratio());
        assert!(flat.notch_ratio() < 1.0 && flat.notch_ratio() > 0.0);
        let book = tall_spread(
            BanxinSpec::new(16.0, "心經")
                .with_fishtails(Some(FishtailStyle::Flat), Some(FishtailStyle::Flat)),
        );
        let page = book.skeleton(1);
        let tails: Vec<_> = page.polygons().collect();
        assert_eq!(tails.len(), 2);
        for t in &tails {
            assert_eq!(t.fill, Some(Color::Crimson), "未指定色时跟版框");
            assert_eq!(t.stroke, None);
            assert_eq!(t.points.len(), 5);
            // 跨满版心宽、仍是带缺口的鱼尾
            assert!(close(t.points[0].x, 42.0) && close(t.points[1].x, 58.0));
        }
        let height = tails[0].points[2].y - tails[0].points[0].y;
        assert!(close(height, 0.3 * 16.0));
        let notch = tails[0].points[3];
        assert!(close(notch.x, 50.0));
        assert!(close(tails[0].points[2].y - notch.y, 0.45 * height));
    }

    #[test]
    fn fishtail_color_is_independent_of_the_frame_color() {
        let book = tall_spread(BanxinSpec::new(16.0, "心經").with_fishtail_color(Color::Ink));
        let page = book.skeleton(1);
        assert!(page.polygons().all(|t| t.fill == Some(Color::Ink)));
        // 版心边线仍是版框的深绛
        let sides: Vec<_> = page
            .strokes()
            .filter(|s| close(s.from.x, 42.0) || close(s.from.x, 58.0))
            .collect();
        assert_eq!(sides.len(), 2);
        assert!(sides.iter().all(|s| s.color == Color::Crimson));
    }

    #[test]
    fn three_section_banxin_stacks_label_title_book_and_small_leaf_number() {
        let banxin = BanxinSpec::three_section(16.0, "心經")
            .with_top_label("般若")
            .with_book_title("藏經");
        assert_eq!(banxin.fishtail_color, Some(Color::Ink));
        let book = tall_spread(banxin);
        let page = book.skeleton(12);
        assert_eq!(page.text(), "般若心經藏經十二", "上段、中段、下段的顺序");
        let g: Vec<_> = page.glyphs().collect();
        let tails: Vec<_> = page.polygons().collect();
        assert_eq!(tails.len(), 2);
        let (upper, lower) = (tails[0], tails[1]);
        let (upper_top, upper_bottom) = (upper.points[0].y, upper.points[2].y);
        let (lower_bottom, lower_top) = (lower.points[0].y, lower.points[2].y);
        // 上段：短栏题在上鱼尾之上
        let label_bottom = g[1].origin.y + g[1].size;
        assert!(close(g[0].size, 0.42 * 16.0));
        assert!(g[0].origin.y > 6.0 && label_bottom < upper_top);
        // 中段：篇名在两只鱼尾之间
        assert!(g[2].origin.y > upper_bottom);
        assert!(g[3].origin.y + g[3].size < lower_top);
        assert!(close(g[2].size, 9.6));
        // 下段：总书名在下鱼尾之下，小号叶码再往下，且都在版框内
        assert!(g[4].origin.y > lower_bottom);
        assert!(g[6].origin.y > g[5].origin.y + g[5].size);
        assert!(close(g[6].size, 8.0) && g[6].size < g[2].size);
        let (_, h) = book.page_size();
        let last = g[7].origin.y + g[7].size;
        assert!(
            last < h - book.ruling.insets().1,
            "叶码不出版框：{last} / {h}"
        );
        // 所有版心字居中于版心
        assert!(g.iter().all(|x| close(x.origin.x + x.size / 2.0, 50.0)));
    }

    #[test]
    fn three_section_without_book_title_puts_the_small_leaf_right_under_the_tail() {
        let book = tall_spread(BanxinSpec::three_section(16.0, "心經"));
        let page = book.skeleton(3);
        assert_eq!(page.text(), "心經三");
        let leaf = page.glyphs().last().unwrap();
        let lower = page.polygons().nth(1).unwrap();
        assert!(close(leaf.size, 8.0));
        assert!(leaf.origin.y > lower.points[0].y);
        assert!(leaf.origin.y < lower.points[0].y + leaf.size);
    }
}
