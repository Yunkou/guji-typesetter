//! `DisplayList` → SVG 写出器。
//!
//! 只依赖 `guji-engine` 的显示列表，不碰 NSH。引擎坐标（原点在版心右上角、x 向左增长）
//! 在这里换算成 SVG 坐标（原点在左上角、x 向右增长）。
//!
//! 换算：版心左上角在纸上 `(margins.left, margins.top)`，所以
//! `svg_x = margins.left + block_width - engine_x`，`svg_y = margins.top + engine_y`。
//! 字格在引擎坐标里向 x 增长方向（即向左）占一个字号，所以字格中心是
//! `svg_x(origin.x) - size / 2`。

use guji_engine::{DisplayList, Glyph, Item, Mark, Stroke};
use std::fmt::Write;

/// 字形基线在字格里的位置（占字号的比例）。思源宋体 ascent 0.88、descent 0.12，
/// 把字面放在字格正中。
pub const BASELINE_RATIO: f32 = 0.88;

/// 句读圈的描边宽度（占半径的比例）。
const HOLLOW_STROKE_RATIO: f32 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Margins {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Margins {
    pub const fn uniform(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SvgOptions {
    /// 版心宽、高（引擎单位）
    pub block_width: f32,
    pub block_height: f32,
    /// 版心之外的留白
    pub margins: Margins,
    /// 纸色。`None` 不画底，透明。
    pub paper: Option<String>,
    /// 正文与笔画的墨色
    pub ink: String,
    /// 句读圈点的朱色
    pub vermilion: String,
    /// CSS `font-family` 回退链
    pub font_family: String,
}

impl SvgOptions {
    /// 宣纸底、墨色正文、朱红句读，思源宋体优先。
    pub fn new(block_width: f32, block_height: f32) -> Self {
        Self {
            block_width,
            block_height,
            margins: Margins::uniform(0.0),
            paper: Some("#f3e9d2".to_owned()),
            ink: "#1b1612".to_owned(),
            vermilion: "#c0392b".to_owned(),
            font_family:
                "Source Han Serif SC, Noto Serif CJK SC, Songti SC, STSong, SimSun, Songti TC, serif"
                    .to_owned(),
        }
    }

    pub fn with_margins(mut self, margins: Margins) -> Self {
        self.margins = margins;
        self
    }

    /// 整张纸的尺寸（宽, 高）
    pub fn paper_size(&self) -> (f32, f32) {
        (
            self.margins.left + self.block_width + self.margins.right,
            self.margins.top + self.block_height + self.margins.bottom,
        )
    }
}

/// 把一页显示列表写成独立的 SVG 文档。
pub fn render(list: &DisplayList, options: &SvgOptions) -> String {
    let (width, height) = options.paper_size();
    let mut out = String::new();
    let _ = writeln!(out, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#,
        w = num(width),
        h = num(height)
    );
    if let Some(paper) = &options.paper {
        let _ = writeln!(
            out,
            r#"  <rect width="100%" height="100%" fill="{}"/>"#,
            escape_attr(paper)
        );
    }
    let _ = writeln!(
        out,
        r#"  <g font-family="{}" fill="{}" text-anchor="middle">"#,
        escape_attr(&options.font_family),
        escape_attr(&options.ink)
    );
    let frame = Frame { options };
    for item in &list.items {
        match item {
            Item::Glyph(glyph) => frame.glyph(&mut out, glyph),
            Item::Stroke(stroke) => frame.stroke(&mut out, stroke),
            Item::Mark(mark) => frame.mark(&mut out, mark),
        }
    }
    out.push_str("  </g>\n</svg>\n");
    out
}

/// 引擎坐标 → SVG 坐标。
struct Frame<'a> {
    options: &'a SvgOptions,
}

impl Frame<'_> {
    fn x(&self, engine_x: f32) -> f32 {
        self.options.margins.left + self.options.block_width - engine_x
    }

    fn y(&self, engine_y: f32) -> f32 {
        self.options.margins.top + engine_y
    }

    fn glyph(&self, out: &mut String, glyph: &Glyph) {
        // 控制字符不是合法 XML，也画不出东西
        if !is_xml_char(glyph.ch) {
            return;
        }
        let center_x = self.x(glyph.origin.x) - glyph.size / 2.0;
        let baseline = self.y(glyph.origin.y) + BASELINE_RATIO * glyph.size;
        let mut text = String::new();
        escape_char(glyph.ch, &mut text);
        let _ = writeln!(
            out,
            r#"    <text x="{}" y="{}" font-size="{}">{}</text>"#,
            num(center_x),
            num(baseline),
            num(glyph.size),
            text
        );
    }

    fn stroke(&self, out: &mut String, stroke: &Stroke) {
        let _ = writeln!(
            out,
            r#"    <line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="{}" stroke-linecap="round"/>"#,
            num(self.x(stroke.from.x)),
            num(self.y(stroke.from.y)),
            num(self.x(stroke.to.x)),
            num(self.y(stroke.to.y)),
            escape_attr(&self.options.ink),
            num(stroke.width)
        );
    }

    fn mark(&self, out: &mut String, mark: &Mark) {
        let (cx, cy, r) = (
            num(self.x(mark.center.x)),
            num(self.y(mark.center.y)),
            num(mark.radius),
        );
        let color = escape_attr(&self.options.vermilion);
        if mark.filled {
            let _ = writeln!(
                out,
                r#"    <circle cx="{cx}" cy="{cy}" r="{r}" fill="{color}"/>"#
            );
        } else {
            let _ = writeln!(
                out,
                r#"    <circle cx="{cx}" cy="{cy}" r="{r}" fill="none" stroke="{color}" stroke-width="{}"/>"#,
                num(mark.radius * HOLLOW_STROKE_RATIO)
            );
        }
    }
}

/// 最多 3 位小数，去掉多余的 0；不输出 `-0`。
fn num(value: f32) -> String {
    let mut s = format!("{value:.3}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" { "0".to_owned() } else { s }
}

fn is_xml_char(ch: char) -> bool {
    matches!(ch, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

fn escape_char(ch: char, out: &mut String) {
    match ch {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&apos;"),
        c if is_xml_char(c) => out.push(c),
        _ => {}
    }
}

fn escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    value.chars().for_each(|c| escape_char(c, &mut out));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use guji_engine::{PageSpec, Point, PunctMode, VerticalGrid};

    fn opts(width: f32, height: f32) -> SvgOptions {
        SvgOptions::new(width, height)
    }

    fn list(items: Vec<Item>) -> DisplayList {
        DisplayList { items }
    }

    fn glyph(ch: char, x: f32, y: f32, size: f32) -> Item {
        Item::Glyph(Glyph {
            ch,
            origin: Point { x, y },
            size,
        })
    }

    #[test]
    fn numbers_are_short_and_never_negative_zero() {
        assert_eq!(num(10.0), "10");
        assert_eq!(num(0.12), "0.12");
        assert_eq!(num(1.0 / 3.0), "0.333");
        assert_eq!(num(-0.0), "0");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(13.8), "13.8");
    }

    #[test]
    fn paper_is_block_plus_margins() {
        let o = opts(60.0, 100.0).with_margins(Margins {
            top: 1.0,
            right: 2.0,
            bottom: 3.0,
            left: 4.0,
        });
        assert_eq!(o.paper_size(), (66.0, 104.0));
        let svg = render(&DisplayList::default(), &o);
        assert!(
            svg.contains(r#"width="66" height="104" viewBox="0 0 66 104""#),
            "{svg}"
        );
    }

    #[test]
    fn first_column_lands_at_the_right_edge() {
        // 版心 60 宽、边距 5：引擎第 0 列（x=0）贴右边，字格中心在 5+60-5=60
        let o = opts(60.0, 100.0).with_margins(Margins::uniform(5.0));
        let svg = render(&list(vec![glyph('天', 0.0, 0.0, 10.0)]), &o);
        assert!(
            svg.contains(r#"<text x="60" y="13.8" font-size="10">天</text>"#),
            "{svg}"
        );
    }

    #[test]
    fn later_columns_move_left() {
        let o = opts(60.0, 100.0).with_margins(Margins::uniform(5.0));
        let svg = render(
            &list(vec![
                glyph('天', 0.0, 0.0, 10.0),
                glyph('地', 10.0, 20.0, 10.0),
            ]),
            &o,
        );
        // 第 1 列、第 2 行：x = 5+60-10-5 = 50，基线 = 5+20+8.8
        assert!(
            svg.contains(r#"<text x="50" y="33.8" font-size="10">地</text>"#),
            "{svg}"
        );
        // 先画的先出现
        assert!(svg.find('天').unwrap() < svg.find('地').unwrap());
    }

    #[test]
    fn last_column_stays_inside_the_block() {
        // 6 列 × 10：最左一列（第 5 列）的字格左缘应正好是版心左缘
        let o = opts(60.0, 100.0);
        let svg = render(&list(vec![glyph('黄', 50.0, 0.0, 10.0)]), &o);
        assert!(svg.contains(r#"<text x="5" "#), "{svg}"); // 中心 5 → 左缘 0
    }

    #[test]
    fn stroke_is_mirrored_too() {
        let o = opts(60.0, 100.0).with_margins(Margins {
            top: 2.0,
            right: 0.0,
            bottom: 0.0,
            left: 3.0,
        });
        let svg = render(
            &list(vec![Item::Stroke(Stroke {
                from: Point { x: 10.0, y: 0.0 },
                to: Point { x: 10.0, y: 100.0 },
                width: 0.5,
            })]),
            &o,
        );
        assert!(
            svg.contains(r##"<line x1="53" y1="2" x2="53" y2="102" stroke="#1b1612" stroke-width="0.5" stroke-linecap="round"/>"##),
            "{svg}"
        );
    }

    #[test]
    fn filled_mark_is_a_solid_vermilion_dot() {
        let o = opts(20.0, 20.0);
        let svg = render(
            &list(vec![Item::Mark(Mark {
                center: Point { x: 2.5, y: 7.2 },
                radius: 1.2,
                filled: true,
            })]),
            &o,
        );
        assert!(
            svg.contains(r##"<circle cx="17.5" cy="7.2" r="1.2" fill="#c0392b"/>"##),
            "{svg}"
        );
    }

    #[test]
    fn hollow_mark_is_a_stroked_ring() {
        let o = opts(20.0, 20.0);
        let svg = render(
            &list(vec![Item::Mark(Mark {
                center: Point { x: 2.5, y: 7.2 },
                radius: 1.2,
                filled: false,
            })]),
            &o,
        );
        assert!(
            svg.contains(r##"<circle cx="17.5" cy="7.2" r="1.2" fill="none" stroke="#c0392b" stroke-width="0.42"/>"##),
            "{svg}"
        );
    }

    #[test]
    fn xml_special_characters_are_escaped() {
        let o = opts(30.0, 30.0);
        let svg = render(
            &list(vec![
                glyph('&', 0.0, 0.0, 10.0),
                glyph('<', 10.0, 0.0, 10.0),
                glyph('>', 20.0, 0.0, 10.0),
                glyph('"', 0.0, 10.0, 10.0),
                glyph('\'', 10.0, 10.0, 10.0),
            ]),
            &o,
        );
        for escaped in [
            "&amp;</text>",
            "&lt;</text>",
            "&gt;</text>",
            "&quot;</text>",
            "&apos;</text>",
        ] {
            assert!(svg.contains(escaped), "缺 {escaped}\n{svg}");
        }
        assert!(!svg.contains(">&<"), "{svg}");
    }

    #[test]
    fn invalid_xml_characters_are_dropped() {
        let svg = render(
            &list(vec![
                glyph('\u{1}', 0.0, 0.0, 10.0),
                glyph('天', 0.0, 10.0, 10.0),
            ]),
            &opts(10.0, 20.0),
        );
        assert_eq!(svg.matches("<text ").count(), 1);
    }

    #[test]
    fn colors_and_fonts_come_from_options_and_are_escaped() {
        let mut o = opts(10.0, 10.0);
        o.font_family = r#"A "B" & C"#.to_owned();
        o.paper = None;
        let svg = render(&list(vec![glyph('天', 0.0, 0.0, 10.0)]), &o);
        assert!(
            svg.contains(r#"font-family="A &quot;B&quot; &amp; C""#),
            "{svg}"
        );
        assert!(!svg.contains("<rect"), "无纸色时不画底：{svg}");
        assert!(svg.contains(r##"fill="#1b1612""##));
    }

    #[test]
    fn default_font_chain_prefers_source_han_and_ends_in_serif() {
        let o = opts(10.0, 10.0);
        assert!(o.font_family.starts_with("Source Han Serif SC"));
        assert!(o.font_family.contains("Songti SC"));
        assert!(o.font_family.ends_with("serif"));
        assert!(
            render(&DisplayList::default(), &o)
                .contains(r##"<rect width="100%" height="100%" fill="#f3e9d2"/>"##)
        );
    }

    // —— 与引擎端到端：同一段文字，三种标点模式 ——

    const SRC: &str = "天，地。";

    fn page(mode: PunctMode) -> String {
        let grid = VerticalGrid::new(PageSpec::new(2, 4, 10.0));
        let (w, h) = grid.spec().block_size();
        render(&grid.layout_punct(SRC, mode), &opts(w, h))
    }

    #[test]
    fn normal_mode_draws_punctuation_as_vertical_glyphs() {
        let svg = page(PunctMode::Normal);
        assert_eq!(svg.matches("<text ").count(), 4);
        assert!(
            svg.contains("︐</text>") && svg.contains("︒</text>"),
            "{svg}"
        );
        assert_eq!(svg.matches("<circle").count(), 0);
    }

    #[test]
    fn judou_mode_draws_a_dot_and_a_ring_instead_of_glyphs() {
        let svg = page(PunctMode::Judou);
        assert_eq!(svg.matches("<text ").count(), 2);
        assert_eq!(svg.matches("<circle").count(), 2);
        // 逗：实心；句：空心。顺序跟原文一致
        let dot = svg.find(r##"fill="#c0392b"/>"##).unwrap();
        let ring = svg.find(r#"fill="none""#).unwrap();
        assert!(dot < ring, "{svg}");
        assert!(!svg.contains("︐"));
    }

    #[test]
    fn baiwen_mode_draws_text_only() {
        let svg = page(PunctMode::None);
        assert_eq!(svg.matches("<text ").count(), 2);
        assert_eq!(svg.matches("<circle").count(), 0);
        assert!(svg.contains(">天</text>") && svg.contains(">地</text>"));
    }

    #[test]
    fn document_is_well_framed() {
        let svg = page(PunctMode::Judou);
        assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg "));
        assert!(svg.ends_with("  </g>\n</svg>\n"));
        assert_eq!(
            svg.matches("<text ").count(),
            svg.matches("</text>").count()
        );
    }
}
