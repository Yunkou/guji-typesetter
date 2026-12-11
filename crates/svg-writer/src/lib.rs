//! 极简 SVG 写出器：消费 `DisplayList` 产出独立可打开的 SVG 字符串。
//!
//! 坐标系转换：引擎原点在版心右上角、x 向左增长；SVG 原点在左上角、x 向右增长。

use guji_engine::{DisplayList, Glyph, Item, Mark, Point, Stroke};

/// SVG 渲染配置
#[derive(Debug, Clone)]
pub struct SvgConfig {
    /// 版心尺寸（宽, 高），单位与引擎坐标一致
    pub block_size: (f32, f32),
    /// 字体族回退列表
    pub font_family: String,
    /// 是否输出人类可读的缩进与换行
    pub pretty: bool,
}

impl Default for SvgConfig {
    fn default() -> Self {
        Self {
            block_size: (120.0, 240.0),
            font_family: "Noto Serif CJK SC, SimSun, serif".to_string(),
            pretty: true,
        }
    }
}

/// 将 `DisplayList` 渲染为 SVG 字符串
pub fn render_svg(list: &DisplayList, config: &SvgConfig) -> String {
    let (width, height) = config.block_size;
    let mut svg = String::new();

    // SVG 文档头
    svg.push_str(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        width, height, width, height
    ));
    if config.pretty {
        svg.push('\n');
    }

    // 样式定义
    svg.push_str(&format!(
        r#"  <style>
    text {{
      font-family: {};
      text-anchor: start;
      dominant-baseline: hanging;
    }}
  </style>"#,
        escape_xml(&config.font_family)
    ));
    if config.pretty {
        svg.push('\n');
    }

    // 渲染所有 items
    for item in &list.items {
        match item {
            Item::Glyph(glyph) => {
                let svg_elem = render_glyph(glyph, config);
                if config.pretty {
                    svg.push_str("  ");
                }
                svg.push_str(&svg_elem);
                if config.pretty {
                    svg.push('\n');
                }
            }
            Item::Stroke(stroke) => {
                let svg_elem = render_stroke(stroke, config);
                if config.pretty {
                    svg.push_str("  ");
                }
                svg.push_str(&svg_elem);
                if config.pretty {
                    svg.push('\n');
                }
            }
            Item::Mark(mark) => {
                let svg_elem = render_mark(mark, config);
                if config.pretty {
                    svg.push_str("  ");
                }
                svg.push_str(&svg_elem);
                if config.pretty {
                    svg.push('\n');
                }
            }
        }
    }

    svg.push_str("</svg>");
    if config.pretty {
        svg.push('\n');
    }

    svg
}

/// 坐标系转换：引擎坐标（版心右上角原点、x 向左）→ SVG 坐标（左上角原点、x 向右）
fn to_svg_coords(engine_point: Point, block_width: f32) -> (f32, f32) {
    // x: 引擎 x 向左增长，SVG x 向右增长，所以 svg_x = block_width - engine_x
    // y: 两者都向下增长，直接相等
    (block_width - engine_point.x, engine_point.y)
}

/// 渲染单个字形为 `<text>` 元素
fn render_glyph(glyph: &Glyph, config: &SvgConfig) -> String {
    let (svg_x, svg_y) = to_svg_coords(glyph.origin, config.block_size.0);
    
    // SVG text 元素的 x,y 是文本基线左端点
    // 我们需要的是字格左上角，所以 dominant-baseline: hanging
    format!(
        r#"<text x="{:.2}" y="{:.2}" font-size="{:.2}">{}</text>"#,
        svg_x,
        svg_y,
        glyph.size,
        escape_xml(&glyph.ch.to_string())
    )
}

/// 渲染笔画为 `<line>` 元素
fn render_stroke(stroke: &Stroke, config: &SvgConfig) -> String {
    let (x1, y1) = to_svg_coords(stroke.from, config.block_size.0);
    let (x2, y2) = to_svg_coords(stroke.to, config.block_size.0);
    
    format!(
        r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="black" stroke-width="{:.2}"/>"#,
        x1, y1, x2, y2, stroke.width
    )
}

/// 渲染句读标记为 `<circle>` 元素
fn render_mark(mark: &Mark, config: &SvgConfig) -> String {
    let (cx, cy) = to_svg_coords(mark.center, config.block_size.0);
    
    if mark.filled {
        // 实心点（读）
        format!(
            r#"<circle cx="{:.2}" cy="{:.2}" r="{:.2}" fill="black"/>"#,
            cx, cy, mark.radius
        )
    } else {
        // 空心圈（句）
        format!(
            r#"<circle cx="{:.2}" cy="{:.2}" r="{:.2}" fill="none" stroke="black" stroke-width="{:.2}"/>"#,
            cx, cy, mark.radius, mark.radius * 0.15
        )
    }
}

/// XML 字符转义
fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use guji_engine::{PageSpec, PunctMode, VerticalGrid};

    #[test]
    fn coord_transform_flips_x_axis() {
        // 版心宽 100，引擎原点在右上角
        // 引擎 x=0（最右侧）→ SVG x=100
        // 引擎 x=100（最左侧）→ SVG x=0
        assert_eq!(to_svg_coords(Point { x: 0.0, y: 0.0 }, 100.0), (100.0, 0.0));
        assert_eq!(to_svg_coords(Point { x: 100.0, y: 50.0 }, 100.0), (0.0, 50.0));
        assert_eq!(to_svg_coords(Point { x: 50.0, y: 25.0 }, 100.0), (50.0, 25.0));
    }

    #[test]
    fn xml_escaping() {
        assert_eq!(escape_xml("天地"), "天地");
        assert_eq!(escape_xml("<tag>"), "&lt;tag&gt;");
        assert_eq!(escape_xml("A & B"), "A &amp; B");
        assert_eq!(escape_xml(r#""quoted""#), "&quot;quoted&quot;");
    }

    #[test]
    fn renders_valid_svg_document() {
        let grid = VerticalGrid::new(PageSpec::new(2, 2, 10.0));
        let list = grid.layout("天地");
        
        let config = SvgConfig {
            block_size: (20.0, 20.0),
            font_family: "Noto Serif CJK SC, SimSun, serif".to_string(),
            pretty: true,
        };
        
        let svg = render_svg(&list, &config);
        
        // 基本结构检查
        assert!(svg.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg""#));
        assert!(svg.contains("</svg>"));
        assert!(svg.contains("<text"));
        assert!(svg.contains("天"));
        assert!(svg.contains("地"));
    }

    #[test]
    fn glyph_at_right_edge_maps_to_svg_left() {
        let glyph = Glyph {
            ch: '天',
            origin: Point { x: 0.0, y: 0.0 }, // 引擎坐标：最右侧
            size: 10.0,
        };
        
        let config = SvgConfig {
            block_size: (100.0, 200.0),
            ..Default::default()
        };
        
        let svg_elem = render_glyph(&glyph, &config);
        
        // SVG x=100（右边界）对应引擎 x=0（右边界）
        assert!(svg_elem.contains(r#"x="100.00""#));
        assert!(svg_elem.contains("天"));
    }

    #[test]
    fn renders_judou_marks() {
        let grid = VerticalGrid::new(PageSpec::new(3, 4, 12.0));
        let list = grid.layout_punct("天，地。", PunctMode::Judou);
        
        let config = SvgConfig {
            block_size: (36.0, 48.0),
            font_family: "Noto Serif CJK SC, SimSun, serif".to_string(),
            pretty: false,
        };
        
        let svg = render_svg(&list, &config);
        
        // 应包含两个字符
        assert!(svg.contains("天"));
        assert!(svg.contains("地"));
        
        // 应包含两个 circle（一个实心点，一个空心圈）
        let circle_count = svg.matches("<circle").count();
        assert_eq!(circle_count, 2, "应包含 2 个句读标记");
        
        // 实心点有 fill="black"
        assert!(svg.contains(r#"fill="black""#));
        // 空心圈有 fill="none" stroke="black"
        assert!(svg.contains(r#"fill="none""#));
    }

    #[test]
    fn renders_stroke() {
        let stroke = Stroke {
            from: Point { x: 10.0, y: 0.0 },
            to: Point { x: 10.0, y: 100.0 },
            width: 0.5,
        };
        
        let config = SvgConfig {
            block_size: (100.0, 200.0),
            ..Default::default()
        };
        
        let svg_elem = render_stroke(&stroke, &config);
        
        // 引擎 x=10 → SVG x=90
        assert!(svg_elem.contains(r#"x1="90.00""#));
        assert!(svg_elem.contains(r#"x2="90.00""#));
        assert!(svg_elem.contains(r#"<line"#));
    }

    #[test]
    fn normal_mode_outputs_vertical_forms() {
        let grid = VerticalGrid::new(PageSpec::new(2, 3, 10.0));
        let list = grid.layout_punct("天，地", PunctMode::Normal);
        
        let config = SvgConfig {
            block_size: (20.0, 30.0),
            font_family: "Noto Serif CJK SC, SimSun, serif".to_string(),
            pretty: false,
        };
        
        let svg = render_svg(&list, &config);
        
        // 现代标点模式应输出竖排替代形
        assert!(svg.contains("天"));
        assert!(svg.contains("︐")); // 竖排逗号
        assert!(svg.contains("地"));
        
        // Normal 模式不应产生 circle 标记
        assert!(!svg.contains("<circle"));
    }

    #[test]
    fn baiwen_mode_drops_punctuation() {
        let grid = VerticalGrid::new(PageSpec::new(3, 3, 10.0));
        let list = grid.layout_punct("天，地。", PunctMode::None);
        
        let config = SvgConfig {
            block_size: (30.0, 30.0),
            font_family: "Noto Serif CJK SC, SimSun, serif".to_string(),
            pretty: false,
        };
        
        let svg = render_svg(&list, &config);
        
        // 白文模式：只有正文字符
        assert!(svg.contains("天"));
        assert!(svg.contains("地"));
        
        // 不应包含标点或标记
        assert!(!svg.contains("，"));
        assert!(!svg.contains("︐"));
        assert!(!svg.contains("。"));
        assert!(!svg.contains("<circle"));
    }

    #[test]
    fn pretty_mode_adds_newlines() {
        let grid = VerticalGrid::new(PageSpec::new(1, 1, 10.0));
        let list = grid.layout("天");
        
        let pretty_config = SvgConfig {
            block_size: (10.0, 10.0),
            pretty: true,
            ..Default::default()
        };
        
        let compact_config = SvgConfig {
            block_size: (10.0, 10.0),
            pretty: false,
            ..Default::default()
        };
        
        let pretty_svg = render_svg(&list, &pretty_config);
        let compact_svg = render_svg(&list, &compact_config);
        
        // pretty 模式应包含换行符
        assert!(pretty_svg.contains('\n'));
        // compact 模式应更短
        assert!(compact_svg.len() < pretty_svg.len());
    }
}
