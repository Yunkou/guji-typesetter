//! 竖排网格：以字格（em square）为单位，从右往左分列、从上往下排字。
//!
//! 坐标原点在版心右上角，x 向左增长。因此第 0 列贴着右边界，x = 0。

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
}

/// 一张纸上的字格。
pub struct VerticalGrid {
    spec: PageSpec,
}

impl VerticalGrid {
    pub fn new(spec: PageSpec) -> Self {
        Self { spec }
    }

    /// 把一段文本排进网格，返回这一页的显示列表。
    ///
    /// 一个 `char` 占一格，不处理标点压缩、避头尾与夹注。超出网格的字丢弃。
    pub fn layout(&self, source: &str) -> DisplayList {
        let mut list = DisplayList::default();
        let size = self.spec.font_size;
        let per_column = self.spec.chars_per_column.max(1) as usize;

        for (index, ch) in source.chars().enumerate() {
            let column = index / per_column;
            if column >= self.spec.columns as usize {
                break;
            }
            let row = index % per_column;
            list.items.push(Item::Glyph(Glyph {
                ch,
                origin: Point {
                    x: column as f32 * size,
                    y: row as f32 * size,
                },
                size,
            }));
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
}
