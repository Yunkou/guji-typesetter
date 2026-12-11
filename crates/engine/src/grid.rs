//! 竖排网格：以字格（em square）为单位，从右往左分列、从上往下排字。
//!
//! 坐标原点在版心右上角，x 向左增长。因此第 0 列贴着右边界，x = 0。

use crate::display_list::Mark;
use crate::punct::{self, classify, Class, PunctMode};
use crate::{DisplayList, Glyph, Item, Point};

/// 版式参数。第一版只够排字，夹注、版心、鱼尾都不在这里。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSpec {
    /// 每页列数
    pub columns: u32,
    /// 每列字数
    pub chars_per_column: u32,
    /// 字号，同时是字格边长与列宽
    pub font_size: f32,
}

impl PageSpec {
    pub fn new(columns: u32, chars_per_column: u32, font_size: f32) -> Self {
        Self {
            columns,
            chars_per_column,
            font_size,
        }
    }

    /// 版心尺寸（宽, 高）
    pub fn block_size(&self) -> (f32, f32) {
        (
            self.columns as f32 * self.font_size,
            self.chars_per_column as f32 * self.font_size,
        )
    }

    /// 一页装得下多少格
    pub fn cells(&self) -> usize {
        self.columns as usize * self.chars_per_column.max(1) as usize
    }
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

    /// 第 `index` 格的左上角。超出网格返回 `None`。
    pub fn cell_origin(&self, index: usize) -> Option<Point> {
        let per_column = self.spec.chars_per_column.max(1) as usize;
        if index >= self.spec.cells() {
            return None;
        }
        let (column, row) = (index / per_column, index % per_column);
        Some(Point {
            x: column as f32 * self.spec.font_size,
            y: row as f32 * self.spec.font_size,
        })
    }

    /// 版心内某点落在哪一格（引擎坐标）。
    pub fn cell_at(&self, point: Point) -> Option<usize> {
        let size = self.spec.font_size;
        let (column, row) = ((point.x / size).floor(), (point.y / size).floor());
        if column < 0.0
            || row < 0.0
            || column >= self.spec.columns as f32
            || row >= self.spec.chars_per_column as f32
        {
            return None;
        }
        Some(column as usize * self.spec.chars_per_column.max(1) as usize + row as usize)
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

    /// 按 `mode` 排进网格。超出网格的字丢弃。
    pub fn layout_punct(&self, source: &str, mode: PunctMode) -> DisplayList {
        let mut list = DisplayList::default();
        let size = self.spec.font_size;
        let cells = self.spec.cells();
        // 当前格
        let mut cell = 0usize;
        // 句读标记挂在最近排下的字上
        let mut last_glyph: Option<usize> = None;

        for ch in source.chars() {
            let class = classify(ch);
            match mode {
                PunctMode::Normal => {
                    if cell >= cells {
                        break;
                    }
                    // 竖排标点用竖排替代形，否则墨迹落在格子底边。
                    let shape = punct::vertical_form(ch);
                    list.items.push(Item::Glyph(self.glyph(shape, cell, size)));
                    cell += 1;
                    // 避头尾还没做：标点只可能被挤到下一列行首以外的位置，先照排。
                }
                PunctMode::None => {
                    if class != Class::Text {
                        continue;
                    }
                    if cell >= cells {
                        break;
                    }
                    list.items.push(Item::Glyph(self.glyph(ch, cell, size)));
                    cell += 1;
                }
                PunctMode::Judou => match class {
                    // 成对标点在句读模式下直接消失
                    Class::Pair => {}
                    // 标记不占格：挂在最近一个字上。一列开头没有锚字，就丢掉。
                    Class::Ju | Class::Dou => {
                        if let Some(anchor) = last_glyph {
                            let mark = self.mark(anchor, class, size);
                            list.items.push(Item::Mark(mark));
                        }
                    }
                    Class::Text => {
                        if cell >= cells {
                            break;
                        }
                        list.items.push(Item::Glyph(self.glyph(ch, cell, size)));
                        last_glyph = Some(cell);
                        cell += 1;
                    }
                },
            }
        }

        list
    }

    fn glyph(&self, ch: char, cell: usize, size: f32) -> Glyph {
        Glyph {
            ch,
            origin: self.cell_origin(cell).unwrap_or(Point { x: 0.0, y: 0.0 }),
            size,
        }
    }

    /// 锚字右下角的小圈/小点。中心放在格子右下四分之一处，半径 0.12em。
    fn mark(&self, anchor: usize, class: Class, size: f32) -> Mark {
        let origin = self.cell_origin(anchor).unwrap_or(Point { x: 0.0, y: 0.0 });
        Mark {
            center: Point {
                x: origin.x + 0.25 * size,
                y: origin.y + 0.72 * size,
            },
            radius: 0.12 * size,
            filled: class == Class::Dou,
        }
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
}
