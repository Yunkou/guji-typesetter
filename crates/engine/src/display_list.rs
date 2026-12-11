//! 显示列表：引擎与渲染器之间唯一的约定。

/// 排版点，原点在版心右上角，x 向左增长（竖排从右往左读）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// 一个已定位的字形。`ch` 保留源字符，渲染器负责选字体。
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub ch: char,
    /// 字格左上角
    pub origin: Point,
    /// 字号（字格的边长为 1em）
    pub size: f32,
}

/// 笔画：第 i 列第 j 行的一条线。
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub from: Point,
    pub to: Point,
    pub width: f32,
}

/// 句读标记：不占格，画在锚字字格的右下角。句是空心圈，读是实心点。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    /// 圆心
    pub center: Point,
    pub radius: f32,
    /// 实心为读（●），空心为句（○）
    pub filled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Glyph(Glyph),
    Stroke(Stroke),
    Mark(Mark),
}

/// 一页的绘制指令。渲染顺序即列表顺序。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayList {
    pub items: Vec<Item>,
}

impl DisplayList {
    pub fn glyphs(&self) -> impl Iterator<Item = &Glyph> {
        self.items.iter().filter_map(|item| match item {
            Item::Glyph(glyph) => Some(glyph),
            _ => None,
        })
    }

    pub fn marks(&self) -> impl Iterator<Item = &Mark> {
        self.items.iter().filter_map(|item| match item {
            Item::Mark(mark) => Some(mark),
            _ => None,
        })
    }

    /// 「天地」排成的可读文本，按列表顺序。测试用。
    pub fn text(&self) -> String {
        self.glyphs().map(|glyph| glyph.ch).collect()
    }
}
