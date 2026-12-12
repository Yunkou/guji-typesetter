//! `DisplayList` → SVG 写出器。
//!
//! 只依赖 `guji-engine` 的显示列表，不碰 NSH。引擎坐标（原点在版心右上角、x 向左增长）
//! 在这里换算成 SVG 坐标（原点在左上角、x 向右增长）。
//!
//! 换算：版心左上角在纸上 `(margins.left, margins.top)`，所以
//! `svg_x = margins.left + block_width - engine_x`，`svg_y = margins.top + engine_y`。
//! 字格在引擎坐标里向 x 增长方向（即向左）占一个字号，所以字格中心是
//! `svg_x(origin.x) - size / 2`。
//!
//! 颜色：显示列表只带语义色（[`Color`]），色值在 [`SvgOptions`] 里定。
//! 多页：整叶分页（`BookSpec::layout`）产出多份显示列表，用 [`render_pages`] 每页写一份 SVG，
//! 画布大小取自各页的 `DisplayList::size`。

use guji_engine::{Color, DisplayList, Glyph, Item, Mark, Polygon, Stamp, StampBlend, Stroke};
use std::collections::BTreeMap;
use std::fmt::Write;

pub mod sidecar;
pub use sidecar::{PageLayout, SidecarError, parse_overlays, parse_page_layout};

/// 字形基线在字格里的位置（占字号的比例）。思源宋体 ascent 0.88、descent 0.12，
/// 把字面放在字格正中。
pub const BASELINE_RATIO: f32 = 0.88;

/// 句读圈的描边宽度（占半径的比例）。引擎给了 `Mark::stroke_width`（刻本细朱圈）时用引擎的。
const HOLLOW_STROKE_RATIO: f32 = 0.35;

/// 刻本楷体字体链：macOS 本机的楷体（`Kaiti TC` / `STKaiti` / `BiauKai` / `Kaiti SC`）优先，
/// 其次方正与开源楷体（Linux 上的 `LXGW WenKai TC`、`AR PL UKai`），最后回退到宋体 / 思源宋体。
pub const KAISHU_FONTS: &str = "Kaiti TC, STKaiti, BiauKai, Kaiti SC, FZKai-Z03, LXGW WenKai TC, LXGW WenKai, AR PL UKai TW, AR PL UKai CN, Songti TC, Noto Serif CJK TC, Source Han Serif TC, Source Han Serif SC, serif";

/// 极浅米宣纸底色（《心經》雅墨刻本）。
pub const XUAN_PAPER: &str = "#faf6ee";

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
    /// 句读圈点、朱丝栏、朱批的朱色
    pub vermilion: String,
    /// 淡墨
    pub muted: String,
    /// 深绛：刻本朱印本的版框、版心饰件
    pub crimson: String,
    /// 发丝界行的淡灰
    pub hairline: String,
    /// CSS `font-family` 回退链
    pub font_family: String,
    /// 印章素材：侧车相对路径 → SVG 文件全文。缺了就跳过该章。
    pub stamp_assets: BTreeMap<String, String>,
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
            muted: "#8a8178".to_owned(),
            crimson: "#8f252c".to_owned(),
            hairline: "#cdc6bc".to_owned(),
            font_family:
                "Source Han Serif SC, Noto Serif CJK SC, Songti SC, STSong, SimSun, Songti TC, serif"
                    .to_owned(),
            stamp_assets: BTreeMap::new(),
        }
    }

    /// 刻本楷体白纸预设（《通鑑紀事本末》基准）：纯白底、[`KAISHU_FONTS`] 楷体链、
    /// 朱砂 `#b3261e` 细圈，其余色值同 [`SvgOptions::new`]。
    pub fn kaishu_white(block_width: f32, block_height: f32) -> Self {
        Self {
            paper: Some("#ffffff".to_owned()),
            vermilion: "#b3261e".to_owned(),
            font_family: KAISHU_FONTS.to_owned(),
            ..Self::new(block_width, block_height)
        }
    }

    /// 雅墨刻本楷体宣纸预设（《心經》雅墨刻本）：[`XUAN_PAPER`] 极浅米宣纸底、[`KAISHU_FONTS`] 楷体链、
    /// 朱砂 `#b3261e` 细圈，其余同 [`SvgOptions::new`]。
    pub fn kaishu_xuan(block_width: f32, block_height: f32) -> Self {
        Self {
            paper: Some(XUAN_PAPER.to_owned()),
            ..Self::kaishu_white(block_width, block_height)
        }
    }

    /// 换纸色（`None` 透明）。
    pub fn with_paper(mut self, paper: Option<&str>) -> Self {
        self.paper = paper.map(str::to_owned);
        self
    }

    /// 换 CSS `font-family` 回退链。
    pub fn with_font_family(mut self, family: &str) -> Self {
        self.font_family = family.to_owned();
        self
    }

    /// 版面尺寸取显示列表自己声明的 `size`（未声明则为 0×0）。
    pub fn fit(list: &DisplayList) -> Self {
        let (width, height) = list.size.unwrap_or((0.0, 0.0));
        Self::new(width, height)
    }

    /// 语义色 → 色值。
    pub fn color(&self, color: Color) -> &str {
        match color {
            Color::Ink => &self.ink,
            Color::Vermilion => &self.vermilion,
            Color::Muted => &self.muted,
            Color::Crimson => &self.crimson,
            Color::Hairline => &self.hairline,
        }
    }

    pub fn with_margins(mut self, margins: Margins) -> Self {
        self.margins = margins;
        self
    }

    pub fn with_stamp_assets(mut self, assets: BTreeMap<String, String>) -> Self {
        self.stamp_assets = assets;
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
            Item::Polygon(polygon) => frame.polygon(&mut out, polygon),
            Item::Stamp(stamp) => frame.stamp(&mut out, stamp),
        }
    }
    out.push_str("  </g>\n</svg>\n");
    out
}

/// 多页：每页一份独立 SVG。版面尺寸取各页的 `DisplayList::size`
/// （未声明则沿用 `options` 的），纸色、留白、字体沿用 `options`。
pub fn render_pages(pages: &[DisplayList], options: &SvgOptions) -> Vec<String> {
    pages
        .iter()
        .map(|page| {
            let mut page_options = options.clone();
            if let Some((width, height)) = page.size {
                page_options.block_width = width;
                page_options.block_height = height;
            }
            render(page, &page_options)
        })
        .collect()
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
        // 墨色继承外层 <g> 的 fill，其它颜色才单写
        let fill = match glyph.color {
            Color::Ink => String::new(),
            other => format!(r#" fill="{}""#, escape_attr(self.options.color(other))),
        };
        let _ = writeln!(
            out,
            r#"    <text x="{}" y="{}" font-size="{}"{fill}>{}</text>"#,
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
            escape_attr(self.options.color(stroke.color)),
            num(stroke.width)
        );
    }

    fn mark(&self, out: &mut String, mark: &Mark) {
        let (cx, cy, r) = (
            num(self.x(mark.center.x)),
            num(self.y(mark.center.y)),
            num(mark.radius),
        );
        let color = escape_attr(self.options.color(mark.color));
        if mark.filled {
            let _ = writeln!(
                out,
                r#"    <circle cx="{cx}" cy="{cy}" r="{r}" fill="{color}"/>"#
            );
        } else {
            let _ = writeln!(
                out,
                r#"    <circle cx="{cx}" cy="{cy}" r="{r}" fill="none" stroke="{color}" stroke-width="{}"/>"#,
                num(mark
                    .stroke_width
                    .unwrap_or(mark.radius * HOLLOW_STROKE_RATIO))
            );
        }
    }

    fn polygon(&self, out: &mut String, polygon: &Polygon) {
        if polygon.points.len() < 3 {
            return;
        }
        let points: Vec<String> = polygon
            .points
            .iter()
            .map(|p| format!("{},{}", num(self.x(p.x)), num(self.y(p.y))))
            .collect();
        let fill = polygon
            .fill
            .map_or("none".to_owned(), |c| escape_attr(self.options.color(c)));
        let stroke = polygon.stroke.map_or(String::new(), |(c, width)| {
            format!(
                r#" stroke="{}" stroke-width="{}" stroke-linejoin="miter""#,
                escape_attr(self.options.color(c)),
                num(width)
            )
        });
        let _ = writeln!(
            out,
            r#"    <polygon points="{}" fill="{fill}"{stroke}/>"#,
            points.join(" ")
        );
    }

    /// 嵌入印章 SVG：按中心点平移、旋转、缩放到 `width`×`height`，带透明度与混合。
    fn stamp(&self, out: &mut String, stamp: &Stamp) {
        let Some(asset) = self.options.stamp_assets.get(&stamp.asset) else {
            return;
        };
        let (view_box, inner) = match split_svg(asset) {
            Some(v) => v,
            None => return,
        };
        let cx = self.x(stamp.center.x);
        let cy = self.y(stamp.center.y);
        let blend = match stamp.blend {
            StampBlend::Multiply => "multiply",
            StampBlend::Normal => "normal",
        };
        // 语义色目前只用来强调朱印；素材本身已是朱色，这里不改 fill。
        let _ = stamp.color;
        let _ = writeln!(
            out,
            r#"    <g data-stamp="{id}" opacity="{opacity}" style="mix-blend-mode:{blend}" transform="translate({cx} {cy}) rotate({rot}) translate({tx} {ty})">"#,
            id = escape_attr(&stamp.id),
            opacity = num(stamp.opacity),
            blend = blend,
            cx = num(cx),
            cy = num(cy),
            rot = num(stamp.rotation_deg),
            tx = num(-stamp.width / 2.0),
            ty = num(-stamp.height / 2.0),
        );
        let _ = writeln!(
            out,
            r#"      <svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{vb}" overflow="visible">{inner}</svg>"#,
            w = num(stamp.width),
            h = num(stamp.height),
            vb = escape_attr(&view_box),
            inner = inner.trim(),
        );
        out.push_str("    </g>\n");
    }
}

/// 拆开印章 SVG：`(viewBox, 内部标记)`。失败返回 `None`。
fn split_svg(svg: &str) -> Option<(String, String)> {
    let start = svg.find("<svg")?;
    let after = &svg[start..];
    let open_end = after.find('>')?;
    let open_tag = &after[..=open_end];
    let inner_start = start + open_end + 1;
    let end = svg.rfind("</svg>")?;
    if end < inner_start {
        return None;
    }
    let inner = svg[inner_start..end].to_owned();
    let view_box = attr_value(open_tag, "viewBox").unwrap_or_else(|| "0 0 100 100".to_owned());
    Some((view_box, inner))
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let i = tag.find(&key)?;
    let rest = &tag[i + key.len()..];
    let j = rest.find('"')?;
    Some(rest[..j].to_owned())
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
        DisplayList { size: None, items }
    }

    fn glyph(ch: char, x: f32, y: f32, size: f32) -> Item {
        Item::Glyph(Glyph::new(ch, Point { x, y }, size))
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
            &list(vec![Item::Stroke(Stroke::new(
                Point { x: 10.0, y: 0.0 },
                Point { x: 10.0, y: 100.0 },
                0.5,
            ))]),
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
            &list(vec![Item::Mark(Mark::new(
                Point { x: 2.5, y: 7.2 },
                1.2,
                true,
            ))]),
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
            &list(vec![Item::Mark(Mark::new(
                Point { x: 2.5, y: 7.2 },
                1.2,
                false,
            ))]),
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

    #[test]
    fn semantic_colors_map_to_option_colors() {
        let o = opts(20.0, 20.0);
        let mut red = Glyph::new('批', Point { x: 0.0, y: 0.0 }, 10.0);
        red.color = Color::Vermilion;
        let mut zhusi = Stroke::new(Point { x: 5.0, y: 0.0 }, Point { x: 5.0, y: 20.0 }, 0.5);
        zhusi.color = Color::Vermilion;
        let mut muted = Mark::new(Point { x: 2.0, y: 2.0 }, 1.0, true);
        muted.color = Color::Muted;
        let svg = render(
            &list(vec![
                Item::Glyph(red),
                Item::Stroke(zhusi),
                Item::Mark(muted),
                glyph('墨', 10.0, 0.0, 10.0),
            ]),
            &o,
        );
        assert!(
            svg.contains(r##"font-size="10" fill="#c0392b">批</text>"##),
            "{svg}"
        );
        assert!(
            svg.contains(r##"stroke="#c0392b" stroke-width="0.5""##),
            "{svg}"
        );
        assert!(svg.contains(r##"r="1" fill="#8a8178"/>"##), "{svg}");
        // 墨字不重复写 fill，继承外层
        assert!(svg.contains(r#"font-size="10">墨</text>"#), "{svg}");
    }

    fn tail(fill: Option<Color>, stroke: Option<(Color, f32)>) -> Item {
        Item::Polygon(Polygon {
            points: vec![
                Point { x: 0.0, y: 0.0 },
                Point { x: 10.0, y: 0.0 },
                Point { x: 5.0, y: 4.0 },
            ],
            fill,
            stroke,
        })
    }

    #[test]
    fn black_fishtail_is_a_filled_mirrored_polygon() {
        let o = opts(20.0, 20.0).with_margins(Margins::uniform(1.0));
        let svg = render(&list(vec![tail(Some(Color::Ink), None)]), &o);
        // x 镜像：1 + 20 - x
        assert!(
            svg.contains(r##"<polygon points="21,1 11,1 16,5" fill="#1b1612"/>"##),
            "{svg}"
        );
    }

    #[test]
    fn white_fishtail_is_outlined_and_unfilled() {
        let svg = render(
            &list(vec![tail(None, Some((Color::Ink, 0.4)))]),
            &opts(20.0, 20.0),
        );
        assert!(
            svg.contains(
                r##"fill="none" stroke="#1b1612" stroke-width="0.4" stroke-linejoin="miter"/>"##
            ),
            "{svg}"
        );
    }

    #[test]
    fn degenerate_polygon_is_skipped() {
        let svg = render(
            &list(vec![Item::Polygon(Polygon {
                points: vec![Point { x: 0.0, y: 0.0 }],
                fill: Some(Color::Ink),
                stroke: None,
            })]),
            &opts(20.0, 20.0),
        );
        assert!(!svg.contains("<polygon"));
    }

    #[test]
    fn fit_and_render_pages_use_each_pages_declared_size() {
        let a = DisplayList {
            size: Some((40.0, 50.0)),
            items: vec![],
        };
        let b = DisplayList {
            size: Some((60.0, 50.0)),
            items: vec![],
        };
        assert_eq!(SvgOptions::fit(&a).paper_size(), (40.0, 50.0));
        let base = SvgOptions::new(1.0, 1.0).with_margins(Margins::uniform(5.0));
        let svgs = render_pages(&[a, b], &base);
        assert_eq!(svgs.len(), 2);
        assert!(svgs[0].contains(r#"width="50" height="60""#), "{}", svgs[0]);
        assert!(svgs[1].contains(r#"width="70" height="60""#), "{}", svgs[1]);
    }

    #[test]
    fn book_spread_renders_frame_fishtails_and_banxin() {
        use guji_engine::{BanxinSpec, BookSpec};
        let book = BookSpec::new(PageSpec::new(3, 12, 10.0).with_column_pitch_em(1.2))
            .spread(BanxinSpec::new(16.0, "心經"));
        let src: String = "天".repeat(80);
        let pages = book.layout(&src, PunctMode::None);
        assert_eq!(pages.len(), 2);
        let svgs = render_pages(&pages, &SvgOptions::new(0.0, 0.0));
        for (i, svg) in svgs.iter().enumerate() {
            assert_eq!(svg.matches("<polygon").count(), 2, "双鱼尾");
            // 外框 4 + 内框 4 + 界行 2×2 + 版心边线 2
            assert_eq!(svg.matches("<line").count(), 14);
            let leaf = ["一", "二"][i];
            assert!(svg.contains(&format!(">{leaf}</text>")), "叶码 {leaf}");
        }
        assert_eq!(svgs[0].matches(">天</text>").count(), 72);
        assert_eq!(svgs[1].matches(">天</text>").count(), 8);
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

    #[test]
    fn ring_mark_uses_the_engine_stroke_width_and_new_colors_map() {
        let o = opts(20.0, 20.0);
        let svg = render(
            &list(vec![
                Item::Mark(Mark::ring(Point { x: 2.0, y: 2.0 }, 1.2, 0.22)),
                Item::Stroke(Stroke {
                    color: Color::Crimson,
                    ..Stroke::new(Point { x: 0.0, y: 0.0 }, Point { x: 0.0, y: 9.0 }, 2.4)
                }),
                Item::Stroke(Stroke {
                    color: Color::Hairline,
                    ..Stroke::new(Point { x: 4.0, y: 0.0 }, Point { x: 4.0, y: 9.0 }, 0.36)
                }),
            ]),
            &o,
        );
        assert!(
            svg.contains(r##"r="1.2" fill="none" stroke="#c0392b" stroke-width="0.22""##),
            "{svg}"
        );
        assert!(
            svg.contains(r##"stroke="#8f252c" stroke-width="2.4""##),
            "{svg}"
        );
        assert!(
            svg.contains(r##"stroke="#cdc6bc" stroke-width="0.36""##),
            "{svg}"
        );
    }

    #[test]
    fn kaishu_xuan_preset_is_pale_xuan_paper_with_the_same_kai_font_chain() {
        let o = SvgOptions::kaishu_xuan(10.0, 10.0);
        assert_eq!(o.paper.as_deref(), Some("#faf6ee"));
        assert_eq!(
            o.font_family,
            SvgOptions::kaishu_white(10.0, 10.0).font_family
        );
        assert_eq!(o.vermilion, "#b3261e");
        let svg = render(&list(vec![]), &o);
        assert!(svg.contains(r##"fill="#faf6ee""##));
    }

    #[test]
    fn kaishu_white_preset_is_white_paper_with_a_kai_font_chain() {
        let o = SvgOptions::kaishu_white(10.0, 10.0);
        assert_eq!(o.paper.as_deref(), Some("#ffffff"));
        assert!(o.font_family.starts_with("Kaiti TC"));
        assert!(o.font_family.contains("AR PL UKai") && o.font_family.ends_with("serif"));
        let svg = render(&list(vec![]), &o);
        assert!(svg.contains(r##"fill="#ffffff""##));
        assert_eq!(o.clone().with_paper(None).paper, None);
        assert_eq!(o.with_font_family("serif").font_family, "serif");
    }
}
