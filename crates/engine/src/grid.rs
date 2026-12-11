//! 竖排网格：以字格（em square）为单位，从右往左分列、从上往下排字。
//!
//! 坐标原点在版心右上角，x 向左增长。因此第 0 列贴着右边界。
//!
//! 「流排」（[`flow`]）与「落格」分开：流排只决定每个字落在第几格、句读挂在哪个字上，
//! 不关心页面；单网格（[`VerticalGrid`]）和整叶分页（[`crate::BookSpec`]）共用同一条流。

use crate::display_list::Mark;
use crate::punct::{self, Class, PunctMode, classify};
use crate::{DisplayList, Glyph, Item, Point};

/// 版式参数：列数、每列字数、字号与列距。夹注、版心、鱼尾不在这里（见 [`crate::BookSpec`]）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSpec {
    /// 每页（整叶排版时为每半叶）列数
    pub columns: u32,
    /// 每列字数
    pub chars_per_column: u32,
    /// 字号，同时是字格边长与行高
    pub font_size: f32,
    /// 列距：相邻两列中线的距离（含界行与列间留白）。不小于字号；字在列内居中。
    pub column_pitch: f32,
    /// 行距：同列相邻两字的竖向步进（含字间留白）。不小于字号，默认等于字号（字格上下紧挨）；
    /// 大于字号时字在步进内上下居中，字间留出 `row_pitch - font_size` 的呼吸
    pub row_pitch: f32,
}

impl PageSpec {
    /// 列距等于字号（字格紧挨着），与阶段 0 的行为一致。
    pub fn new(columns: u32, chars_per_column: u32, font_size: f32) -> Self {
        Self {
            columns,
            chars_per_column,
            font_size,
            column_pitch: font_size,
            row_pitch: font_size,
        }
    }

    /// 设定行距（引擎单位）。小于字号时按字号算。
    pub fn with_row_pitch(mut self, pitch: f32) -> Self {
        self.row_pitch = pitch.max(self.font_size);
        self
    }

    /// 以字号倍数设定行距，对应侧车的 `row_pitch_em`（默认 1.0）。
    pub fn with_row_pitch_em(self, em: f32) -> Self {
        self.with_row_pitch(em * self.font_size)
    }

    /// 实际行距（防御直接改字段写进比字号小的值）。
    pub fn row_step(&self) -> f32 {
        self.row_pitch.max(self.font_size)
    }

    /// 字在步进内上下居中时，字格离步进上缘的距离。
    pub(crate) fn row_inset(&self) -> f32 {
        (self.row_step() - self.font_size) / 2.0
    }

    /// 设定列距（引擎单位）。小于字号时按字号算，免得字格重叠。
    pub fn with_column_pitch(mut self, pitch: f32) -> Self {
        self.column_pitch = pitch.max(self.font_size);
        self
    }

    /// 以字号倍数设定列距，对应侧车的 `column_pitch_em`。
    pub fn with_column_pitch_em(self, em: f32) -> Self {
        self.with_column_pitch(em * self.font_size)
    }

    /// 实际列距（防御直接改字段写进比字号小的值）。
    pub fn pitch(&self) -> f32 {
        self.column_pitch.max(self.font_size)
    }

    /// 版心尺寸（宽, 高）
    pub fn block_size(&self) -> (f32, f32) {
        (
            self.columns as f32 * self.pitch(),
            self.chars_per_column as f32 * self.row_step(),
        )
    }

    /// 一页装得下多少格
    pub fn cells(&self) -> usize {
        self.columns as usize * self.rows()
    }

    /// 每列格数，至少 1。
    pub(crate) fn rows(&self) -> usize {
        self.chars_per_column.max(1) as usize
    }

    /// 字在列内居中时，字格离列右缘的距离。
    pub(crate) fn column_inset(&self) -> f32 {
        (self.pitch() - self.font_size) / 2.0
    }
}

/// 流排结果，按源文本顺序。格号是一条无限长的格子带上的序号，不分页。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placed {
    /// 一个占格的字（或现代标点的竖排替代形）
    Glyph { ch: char, cell: usize },
    /// 句读：挂在第 `anchor` 格的字上；`filled` 为读（实心点）
    Mark { anchor: usize, filled: bool },
}

/// 把源文本流排成格号序列。`\n` 是强制换列：当前列已有字时跳到下一列列首。
pub(crate) fn flow(source: &str, mode: PunctMode, rows: usize) -> Vec<Placed> {
    let rows = rows.max(1);
    let mut placed = Vec::new();
    let mut cell = 0usize;
    // 句读标记挂在最近排下的字上
    let mut last_glyph: Option<usize> = None;

    for ch in source.chars() {
        if ch == '\n' {
            if !cell.is_multiple_of(rows) {
                cell = (cell / rows + 1) * rows;
            }
            continue;
        }
        if ch == '\r' {
            continue;
        }
        let class = classify(ch);
        match mode {
            PunctMode::Normal => {
                // 竖排标点用竖排替代形，否则墨迹落在格子底边。
                // 避头尾还没做：标点照排。
                placed.push(Placed::Glyph {
                    ch: punct::vertical_form(ch),
                    cell,
                });
                cell += 1;
            }
            PunctMode::None => {
                if class == Class::Text {
                    placed.push(Placed::Glyph { ch, cell });
                    cell += 1;
                }
            }
            PunctMode::Judou => match class {
                // 成对标点在句读模式下直接消失
                Class::Pair => {}
                // 标记不占格：挂在最近一个字上。全文开头没有锚字，就丢掉。
                // 同一锚字上连续的句读只留一个，句（空心）压过读（实心）。
                Class::Ju | Class::Dou => {
                    let Some(anchor) = last_glyph else { continue };
                    let filled = class == Class::Dou;
                    match placed.last_mut() {
                        Some(Placed::Mark {
                            anchor: prev,
                            filled: prev_filled,
                        }) if *prev == anchor => {
                            *prev_filled &= filled;
                        }
                        _ => placed.push(Placed::Mark { anchor, filled }),
                    }
                }
                Class::Text => {
                    placed.push(Placed::Glyph { ch, cell });
                    last_glyph = Some(cell);
                    cell += 1;
                }
            },
        }
    }
    placed
}

/// 锚字右下角的小圈/小点。中心放在格子右下四分之一处，半径 0.12em。
pub(crate) fn judou_mark(glyph_origin: Point, size: f32, filled: bool) -> Mark {
    Mark::new(
        Point {
            x: glyph_origin.x + 0.25 * size,
            y: glyph_origin.y + 0.72 * size,
        },
        0.12 * size,
        filled,
    )
}

/// 一张纸上的字格。
#[derive(Debug, Clone, Copy)]
pub struct VerticalGrid {
    spec: PageSpec,
}

impl VerticalGrid {
    pub fn new(spec: PageSpec) -> Self {
        Self { spec }
    }

    pub fn spec(&self) -> PageSpec {
        self.spec
    }

    /// 第 `index` 格（字形）的原点。超出网格返回 `None`。
    pub fn cell_origin(&self, index: usize) -> Option<Point> {
        if index >= self.spec.cells() {
            return None;
        }
        let rows = self.spec.rows();
        let (column, row) = (index / rows, index % rows);
        Some(Point {
            x: column as f32 * self.spec.pitch() + self.spec.column_inset(),
            y: row as f32 * self.spec.row_step() + self.spec.row_inset(),
        })
    }

    /// 版心内某点落在哪一格（引擎坐标）。按整列宽判定，列间留白归该列。
    pub fn cell_at(&self, point: Point) -> Option<usize> {
        let (column, row) = (
            (point.x / self.spec.pitch()).floor(),
            (point.y / self.spec.row_step()).floor(),
        );
        if column < 0.0
            || row < 0.0
            || column >= self.spec.columns as f32
            || row >= self.spec.chars_per_column as f32
        {
            return None;
        }
        Some(column as usize * self.spec.rows() + row as usize)
    }

    /// 第 `cell` 个正文字在源文本里的字节位置。`Normal` 模式下标点也占格，
    /// 所以每个字都是正文；`Judou` / `None` 模式下标点不占格，要跳过。
    ///
    /// 用来把编辑落回源文本：光标停在第 3 格，写进去的应是第 3 个字之前。
    pub fn source_index(&self, source: &str, cell: usize, mode: PunctMode) -> usize {
        if mode == PunctMode::Normal {
            return source
                .char_indices()
                .nth(cell)
                .map_or(source.len(), |(byte, _)| byte);
        }
        let mut seen = 0;
        for (byte, ch) in source.char_indices() {
            if classify(ch) == Class::Text {
                if seen == cell {
                    return byte;
                }
                seen += 1;
            }
        }
        source.len()
    }

    /// 把一段文本按现代标点排进网格。
    pub fn layout(&self, source: &str) -> DisplayList {
        self.layout_punct(source, PunctMode::Normal)
    }

    /// 按 `mode` 排进网格。超出网格的字丢弃（要分页用 [`crate::BookSpec::layout`]）。
    pub fn layout_punct(&self, source: &str, mode: PunctMode) -> DisplayList {
        let size = self.spec.font_size;
        let mut list = DisplayList {
            size: Some(self.spec.block_size()),
            items: Vec::new(),
        };
        for placed in flow(source, mode, self.spec.rows()) {
            match placed {
                Placed::Glyph { ch, cell } => {
                    let Some(origin) = self.cell_origin(cell) else {
                        break;
                    };
                    list.items.push(Item::Glyph(Glyph::new(ch, origin, size)));
                }
                Placed::Mark { anchor, filled } => {
                    if let Some(origin) = self.cell_origin(anchor) {
                        list.items
                            .push(Item::Mark(judou_mark(origin, size, filled)));
                    }
                }
            }
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(columns: u32, chars_per_column: u32) -> VerticalGrid {
        VerticalGrid::new(PageSpec::new(columns, chars_per_column, 10.0))
    }

    #[test]
    fn first_column_starts_at_top_right() {
        let page = grid(2, 4).layout("天地");
        let glyphs: Vec<_> = page.glyphs().collect();

        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs[0].ch, '天');
        assert_eq!(glyphs[0].origin, Point { x: 0.0, y: 0.0 });
        assert_eq!(glyphs[1].origin, Point { x: 0.0, y: 10.0 });
    }

    #[test]
    fn columns_run_right_to_left() {
        let page = grid(2, 4).layout("天地玄黄宇宙洪荒");
        let glyphs: Vec<_> = page.glyphs().collect();

        assert_eq!(page.text(), "天地玄黄宇宙洪荒");
        // 第五个字换列，x 增加一个字号
        assert_eq!(glyphs[4].ch, '宇');
        assert_eq!(glyphs[4].origin, Point { x: 10.0, y: 0.0 });
    }

    #[test]
    fn text_past_the_grid_is_dropped() {
        let page = grid(2, 2).layout("天地玄黄宇宙洪荒");
        assert_eq!(page.text(), "天地玄黄");
    }

    #[test]
    fn block_size_is_columns_by_rows() {
        assert_eq!(PageSpec::new(3, 8, 12.0).block_size(), (36.0, 96.0));
    }

    #[test]
    fn judou_punctuation_takes_no_cell() {
        let page = grid(2, 4).layout_punct("天，地。", PunctMode::Judou);
        // 字只剩两个，且挨着
        let glyphs: Vec<_> = page.glyphs().collect();
        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs[1].origin, Point { x: 0.0, y: 10.0 });
        // 两个标记，挂在各自的锚字右下角
        assert_eq!(page.marks().count(), 2);
    }

    #[test]
    fn dou_is_filled_ju_is_hollow() {
        let page = grid(3, 4).layout_punct("天，地。", PunctMode::Judou);
        let marks: Vec<_> = page.marks().collect();
        assert!(marks[0].filled, "『，』是读，应为实心点");
        assert!(!marks[1].filled, "『。』是句，应为空心圈");
    }

    #[test]
    fn judou_mark_sits_at_anchor_bottom_right() {
        let page = grid(2, 4).layout_punct("天。", PunctMode::Judou);
        let mark = page.marks().next().unwrap();
        assert!((mark.center.x - 2.5).abs() < 1e-3);
        assert!((mark.center.y - 7.2).abs() < 1e-3);
    }

    #[test]
    fn consecutive_judou_on_one_anchor_keep_a_single_mark() {
        // 「！？」都是句：只留一个空心圈
        let page = grid(2, 4).layout_punct("天！？", PunctMode::Judou);
        assert_eq!(page.marks().count(), 1);
        // 读后接句：句压过读
        let page = grid(2, 4).layout_punct("天，。地", PunctMode::Judou);
        let marks: Vec<_> = page.marks().collect();
        assert_eq!(marks.len(), 1);
        assert!(!marks[0].filled);
        // 句后接读：仍是句
        let page = grid(2, 4).layout_punct("天。，", PunctMode::Judou);
        assert!(!page.marks().next().unwrap().filled);
    }

    #[test]
    fn judou_drops_pairs() {
        let page = grid(4, 4).layout_punct("「天」", PunctMode::Judou);
        assert_eq!(page.text(), "天");
        assert_eq!(page.marks().count(), 0);
    }

    #[test]
    fn baiwen_drops_all_punctuation() {
        let page = grid(4, 4).layout_punct("天，地。", PunctMode::None);
        assert_eq!(page.text(), "天地");
        assert_eq!(page.marks().count(), 0);
    }

    #[test]
    fn normal_mode_keeps_punctuation_in_cells() {
        let page = grid(2, 4).layout_punct("天，地", PunctMode::Normal);
        // 竖排用的是竖排替代形，不是源字符
        assert_eq!(page.text(), "天︐地");
    }

    #[test]
    fn cell_at_round_trips() {
        let g = grid(3, 4);
        for index in 0..g.spec().cells() {
            let origin = g.cell_origin(index).unwrap();
            let center = Point {
                x: origin.x + 5.0,
                y: origin.y + 5.0,
            };
            assert_eq!(g.cell_at(center), Some(index));
        }
        assert_eq!(g.cell_at(Point { x: -1.0, y: 0.0 }), None);
        assert_eq!(g.cell_at(Point { x: 0.0, y: 40.0 }), None);
    }

    #[test]
    fn source_index_counts_only_text_in_judou() {
        let g = grid(4, 4);
        let source = "天，地。";
        // 『地』是第 2 个正文字；『天』『，』各占 3 字节，所以它在字节 6
        assert_eq!(g.source_index(source, 1, PunctMode::Judou), 6);
        // 越过最后一个字就落到末尾，供追加用
        assert_eq!(g.source_index(source, 2, PunctMode::Judou), source.len());
    }

    #[test]
    fn source_index_counts_every_cell_in_normal() {
        let g = grid(4, 4);
        let source = "天，地";
        // 标点也占格：第 1 格是『，』，它在字节 3
        assert_eq!(g.source_index(source, 1, PunctMode::Normal), 3);
    }

    #[test]
    fn column_pitch_widens_the_block_and_centers_glyphs() {
        let spec = PageSpec::new(3, 4, 10.0).with_column_pitch_em(1.4);
        assert_eq!(spec.block_size(), (42.0, 40.0));
        let g = VerticalGrid::new(spec);
        // 第 1 列：列右缘 14，字格居中缩进 (14-10)/2 = 2
        assert_eq!(g.cell_origin(4), Some(Point { x: 16.0, y: 0.0 }));
        // 列间留白也算这一列
        assert_eq!(g.cell_at(Point { x: 14.5, y: 1.0 }), Some(4));
        assert_eq!(g.cell_at(Point { x: 27.9, y: 1.0 }), Some(4));
    }

    #[test]
    fn column_pitch_never_shrinks_below_font_size() {
        let spec = PageSpec::new(2, 2, 10.0).with_column_pitch(6.0);
        assert_eq!(spec.pitch(), 10.0);
        assert_eq!(spec.block_size(), (20.0, 20.0));
    }

    #[test]
    fn row_pitch_spreads_rows_and_centres_glyphs_in_each_step() {
        let spec = PageSpec::new(2, 3, 10.0).with_row_pitch_em(1.1);
        assert!((spec.row_step() - 11.0).abs() < 1e-4);
        assert!((spec.block_size().1 - 33.0).abs() < 1e-4);
        let g = VerticalGrid::new(spec);
        // 第 2 行：步进 11 × 2 + 居中 0.5
        let o = g.cell_origin(2).unwrap();
        assert!((o.y - 22.5).abs() < 1e-4);
        assert_eq!(g.cell_at(Point { x: 1.0, y: 21.9 }), Some(1));
        assert_eq!(g.cell_at(Point { x: 1.0, y: 22.1 }), Some(2));
        // 默认行距等于字号，小于字号时按字号算
        assert_eq!(PageSpec::new(2, 3, 10.0).row_step(), 10.0);
        assert_eq!(
            PageSpec::new(2, 3, 10.0).with_row_pitch(4.0).row_step(),
            10.0
        );
    }

    #[test]
    fn grid_layout_declares_its_block_size() {
        let page = grid(3, 4).layout("天");
        assert_eq!(page.size, Some((30.0, 40.0)));
    }

    #[test]
    fn newline_forces_a_column_break() {
        let page = grid(3, 4).layout("天地\n玄");
        let glyphs: Vec<_> = page.glyphs().collect();
        assert_eq!(page.text(), "天地玄");
        assert_eq!(glyphs[2].origin, Point { x: 10.0, y: 0.0 });
    }

    #[test]
    fn newline_at_column_start_adds_no_blank_column() {
        // 正好排满一列后换行，不应再空出一列
        let page = grid(3, 2).layout("天地\n玄");
        assert_eq!(
            page.glyphs().nth(2).unwrap().origin,
            Point { x: 10.0, y: 0.0 }
        );
    }

    #[test]
    fn layout_glyphs_and_marks_have_default_colors() {
        let page = grid(2, 4).layout_punct("天。", PunctMode::Judou);
        assert_eq!(page.glyphs().next().unwrap().color, crate::Color::Ink);
        assert_eq!(page.marks().next().unwrap().color, crate::Color::Vermilion);
    }
}
