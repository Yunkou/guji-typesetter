//! 显示列表：引擎与渲染器之间唯一的约定。

/// 排版点，原点在版面右上角，x 向左增长（竖排从右往左读）。
///
/// 「版面」对单网格（`VerticalGrid`）是版心，对整叶（`BookSpec`）是版框外缘。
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

/// 语义颜色。引擎只说「这是墨 / 朱 / 淡墨」，具体色值由渲染器（或主题）决定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Color {
    /// 墨：正文、乌丝栏、版框、黑鱼尾
    #[default]
    Ink,
    /// 朱：句读圈点、朱丝栏、朱批、印章
    Vermilion,
    /// 淡墨：辅助线、底本痕迹
    Muted,
    /// 深绛（沉朱）：刻本朱印本的版框、版心饰件。比朱批的 `Vermilion` 更沉，一眼分得出框与批
    Crimson,
    /// 发丝界行：极淡的灰墨，只作列与列之间的分隔，不与正文争色
    Hairline,
}

/// 一个已定位的字形。`ch` 保留源字符，渲染器负责选字体。
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub ch: char,
    /// 字格离原点最近的角（引擎坐标里的右上角）；字格向 x 增长方向（向左）、向下各占 `size`
    pub origin: Point,
    /// 字号（字格的边长为 1em）
    pub size: f32,
    pub color: Color,
}

impl Glyph {
    /// 墨色字形。
    pub fn new(ch: char, origin: Point, size: f32) -> Self {
        Self {
            ch,
            origin,
            size,
            color: Color::Ink,
        }
    }
}

/// 一条直线段：版框、界行、版心边线。
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub from: Point,
    pub to: Point,
    pub width: f32,
    pub color: Color,
}

impl Stroke {
    /// 墨色直线。
    pub fn new(from: Point, to: Point, width: f32) -> Self {
        Self {
            from,
            to,
            width,
            color: Color::Ink,
        }
    }
}

/// 句读标记：不占格，画在锚字字格的右下角。句是空心圈，读是实心点。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    /// 圆心
    pub center: Point,
    pub radius: f32,
    /// 实心为读（●），空心为句（○）
    pub filled: bool,
    pub color: Color,
    /// 空心圈的描边宽（引擎单位）。`None` 由渲染器按半径取默认比例
    pub stroke_width: Option<f32>,
}

impl Mark {
    /// 朱色句读标记。
    pub fn new(center: Point, radius: f32, filled: bool) -> Self {
        Self {
            center,
            radius,
            filled,
            color: Color::Vermilion,
            stroke_width: None,
        }
    }

    /// 朱色细描边空心圈（刻本式句读）：描边宽由引擎给定。
    pub fn ring(center: Point, radius: f32, stroke_width: f32) -> Self {
        Self {
            center,
            radius,
            filled: false,
            color: Color::Vermilion,
            stroke_width: Some(stroke_width),
        }
    }
}

/// 闭合多边形：鱼尾等版心饰件。几何由引擎算好，渲染器只管连点、填色、描边。
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    /// 顶点，按顺序连成闭合路径（至少 3 个）
    pub points: Vec<Point>,
    /// 填充色。`None` 不填（白鱼尾）
    pub fill: Option<Color>,
    /// 描边（颜色, 线宽）。`None` 不描
    pub stroke: Option<(Color, f32)>,
}

/// 印章与纸色的混合方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StampBlend {
    /// 正片叠底：墨迹透过印泥
    #[default]
    Multiply,
    Normal,
}

/// 一枚已落位的印章。素材由渲染器按 `asset` 路径嵌入；引擎只给位置与外观参数。
#[derive(Debug, Clone, PartialEq)]
pub struct Stamp {
    pub id: String,
    /// 印章中心（版框坐标）
    pub center: Point,
    pub width: f32,
    pub height: f32,
    /// 顺时针倾角（度）
    pub rotation_deg: f32,
    pub opacity: f32,
    pub color: Color,
    pub blend: StampBlend,
    /// 相对侧车目录的素材路径
    pub asset: String,
    pub z: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Glyph(Glyph),
    Stroke(Stroke),
    Mark(Mark),
    Polygon(Polygon),
    Stamp(Stamp),
}

/// 一页的绘制指令。渲染顺序即列表顺序。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayList {
    /// 本页版面的逻辑尺寸（宽, 高），与坐标原点同一参照。
    /// 渲染器据此定画布大小；`None` 表示调用方自己知道。
    pub size: Option<(f32, f32)>,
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

    pub fn strokes(&self) -> impl Iterator<Item = &Stroke> {
        self.items.iter().filter_map(|item| match item {
            Item::Stroke(stroke) => Some(stroke),
            _ => None,
        })
    }

    pub fn polygons(&self) -> impl Iterator<Item = &Polygon> {
        self.items.iter().filter_map(|item| match item {
            Item::Polygon(polygon) => Some(polygon),
            _ => None,
        })
    }

    pub fn stamps(&self) -> impl Iterator<Item = &Stamp> {
        self.items.iter().filter_map(|item| match item {
            Item::Stamp(stamp) => Some(stamp),
            _ => None,
        })
    }

    /// 「天地」排成的可读文本，按列表顺序。测试用。
    pub fn text(&self) -> String {
        self.glyphs().map(|glyph| glyph.ch).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const O: Point = Point { x: 0.0, y: 0.0 };

    #[test]
    fn constructors_pick_conventional_colors() {
        assert_eq!(Glyph::new('天', O, 10.0).color, Color::Ink);
        assert_eq!(Stroke::new(O, O, 1.0).color, Color::Ink);
        assert_eq!(Mark::new(O, 1.0, true).color, Color::Vermilion);
        assert_eq!(Color::default(), Color::Ink);
        let ring = Mark::ring(O, 1.0, 0.2);
        assert!(!ring.filled && ring.stroke_width == Some(0.2));
        assert_eq!(Mark::new(O, 1.0, false).stroke_width, None);
    }

    #[test]
    fn typed_iterators_filter_by_variant() {
        let list = DisplayList {
            size: Some((10.0, 10.0)),
            items: vec![
                Item::Stroke(Stroke::new(O, O, 1.0)),
                Item::Glyph(Glyph::new('天', O, 10.0)),
                Item::Polygon(Polygon {
                    points: vec![O, O, O],
                    fill: Some(Color::Ink),
                    stroke: None,
                }),
                Item::Mark(Mark::new(O, 1.0, false)),
                Item::Stamp(Stamp {
                    id: "yinshou".to_owned(),
                    center: O,
                    width: 10.0,
                    height: 10.0,
                    rotation_deg: 0.0,
                    opacity: 1.0,
                    color: Color::Vermilion,
                    blend: StampBlend::Multiply,
                    asset: "stamps/yinshou.svg".to_owned(),
                    z: 10,
                }),
            ],
        };
        assert_eq!(list.strokes().count(), 1);
        assert_eq!(list.glyphs().count(), 1);
        assert_eq!(list.polygons().count(), 1);
        assert_eq!(list.marks().count(), 1);
        assert_eq!(list.stamps().count(), 1);
        assert_eq!(list.text(), "天");
    }
}
