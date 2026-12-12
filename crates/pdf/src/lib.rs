//! `DisplayList` → PDF 写出器（零 Rust 依赖）。
//!
//! 把显示列表编成场景 JSON，交给本机 Swift/CoreGraphics 助手画出矢量 PDF：
//! 中文用系统楷体 / 宋体，Core Text 自动子集嵌入；版框、界行、鱼尾、句读、印章
//! 都以路径 / 文字绘制，不再整页栅格。
//!
//! 需要 macOS 与 `/usr/bin/swiftc`（首次会把 `tools/render_pdf.swift` 编到缓存）。
//! 测试请设 `TENGLU_EXPORT_DIR`。

use guji_engine::{Color, DisplayList, Glyph, Item, Mark, Polygon, Stamp, StampBlend, Stroke};
use guji_svg::{BASELINE_RATIO, SvgOptions};
use std::fmt::Write;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

/// 多页 PDF：每页一叶，视觉对齐 SVG。
pub fn render_pages(pages: &[DisplayList], options: &SvgOptions) -> io::Result<Vec<u8>> {
    if pages.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "没有可导出的页",
        ));
    }
    let scene = build_scene(pages, options);
    render_scene_json(&scene)
}

/// 旧栅格入口已移除；请改用 [`render_pages`]。
pub fn render_from_svgs(_svgs: &[String]) -> io::Result<Vec<u8>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "矢量 PDF 请用 render_pages(DisplayList)，不再从 SVG 栅格",
    ))
}

fn build_scene(pages: &[DisplayList], options: &SvgOptions) -> String {
    let fonts = font_list(&options.font_family);
    let mut out = String::from("{\"pages\":[");
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let mut opts = options.clone();
        if let Some((w, h)) = page.size {
            opts.block_width = w;
            opts.block_height = h;
        }
        append_page(&mut out, page, &opts, &fonts);
    }
    out.push_str("]}");
    out
}

fn font_list(family: &str) -> Vec<String> {
    family
        .split(',')
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && s != "serif" && s != "sans-serif")
        .collect()
}

fn append_page(out: &mut String, page: &DisplayList, options: &SvgOptions, fonts: &[String]) {
    let (pw, ph) = options.paper_size();
    out.push('{');
    push_kv_num(out, "w", pw);
    out.push(',');
    push_kv_num(out, "h", ph);
    if let Some(paper) = &options.paper {
        out.push(',');
        push_kv_str(out, "paper", paper);
    }
    out.push(',');
    out.push_str("\"fonts\":");
    push_str_array(out, fonts);
    out.push(',');
    out.push_str("\"items\":[");
    let frame = Frame { options };
    let mut first = true;
    for item in &page.items {
        let mut buf = String::new();
        match item {
            Item::Glyph(g) => frame.glyph(&mut buf, g),
            Item::Stroke(s) => frame.stroke(&mut buf, s),
            Item::Mark(m) => frame.mark(&mut buf, m),
            Item::Polygon(p) => frame.polygon(&mut buf, p),
            Item::Stamp(s) => frame.stamp(&mut buf, s),
        }
        if buf.is_empty() {
            continue;
        }
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str(&buf);
    }
    out.push_str("]}");
}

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
    fn color(&self, c: Color) -> &str {
        self.options.color(c)
    }

    fn glyph(&self, out: &mut String, glyph: &Glyph) {
        if glyph.ch.is_control() {
            return;
        }
        let cx = self.x(glyph.origin.x) - glyph.size / 2.0;
        let baseline = self.y(glyph.origin.y) + BASELINE_RATIO * glyph.size;
        out.push('{');
        push_kv_str(out, "t", "g");
        out.push(',');
        push_kv_str(out, "c", &glyph.ch.to_string());
        out.push(',');
        push_kv_num(out, "x", cx);
        out.push(',');
        push_kv_num(out, "y", baseline);
        out.push(',');
        push_kv_num(out, "s", glyph.size);
        out.push(',');
        push_kv_str(out, "col", self.color(glyph.color));
        out.push('}');
    }

    fn stroke(&self, out: &mut String, stroke: &Stroke) {
        out.push('{');
        push_kv_str(out, "t", "l");
        out.push(',');
        push_kv_num(out, "x1", self.x(stroke.from.x));
        out.push(',');
        push_kv_num(out, "y1", self.y(stroke.from.y));
        out.push(',');
        push_kv_num(out, "x2", self.x(stroke.to.x));
        out.push(',');
        push_kv_num(out, "y2", self.y(stroke.to.y));
        out.push(',');
        push_kv_num(out, "w", stroke.width);
        out.push(',');
        push_kv_str(out, "col", self.color(stroke.color));
        out.push('}');
    }

    fn mark(&self, out: &mut String, mark: &Mark) {
        let sw = mark.stroke_width.unwrap_or(mark.radius * 0.35);
        out.push('{');
        push_kv_str(out, "t", "c");
        out.push(',');
        push_kv_num(out, "x", self.x(mark.center.x));
        out.push(',');
        push_kv_num(out, "y", self.y(mark.center.y));
        out.push(',');
        push_kv_num(out, "r", mark.radius);
        out.push(',');
        out.push_str("\"fill\":");
        out.push_str(if mark.filled { "true" } else { "false" });
        out.push(',');
        push_kv_str(out, "col", self.color(mark.color));
        out.push(',');
        push_kv_num(out, "sw", sw);
        out.push('}');
    }

    fn polygon(&self, out: &mut String, polygon: &Polygon) {
        if polygon.points.len() < 3 {
            return;
        }
        out.push('{');
        push_kv_str(out, "t", "p");
        out.push(',');
        out.push_str("\"pts\":[");
        for (i, p) in polygon.points.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('[');
            push_num(out, self.x(p.x));
            out.push(',');
            push_num(out, self.y(p.y));
            out.push(']');
        }
        out.push(']');
        if let Some(fill) = polygon.fill {
            out.push(',');
            push_kv_str(out, "fill", self.color(fill));
        }
        if let Some((c, w)) = polygon.stroke {
            out.push(',');
            push_kv_str(out, "stroke", self.color(c));
            out.push(',');
            push_kv_num(out, "sw", w);
        }
        out.push('}');
    }

    fn stamp(&self, out: &mut String, stamp: &Stamp) {
        let Some(asset) = self.options.stamp_assets.get(&stamp.asset) else {
            return;
        };
        let cmds = parse_stamp_svg(asset);
        if cmds.is_empty() {
            return;
        }
        let fonts = stamp_fonts(asset);
        out.push('{');
        push_kv_str(out, "t", "stamp");
        out.push(',');
        push_kv_num(out, "x", self.x(stamp.center.x));
        out.push(',');
        push_kv_num(out, "y", self.y(stamp.center.y));
        out.push(',');
        push_kv_num(out, "w", stamp.width);
        out.push(',');
        push_kv_num(out, "h", stamp.height);
        out.push(',');
        push_kv_num(out, "rot", stamp.rotation_deg);
        out.push(',');
        push_kv_num(out, "op", stamp.opacity);
        out.push(',');
        push_kv_str(
            out,
            "blend",
            match stamp.blend {
                StampBlend::Multiply => "multiply",
                StampBlend::Normal => "normal",
            },
        );
        out.push(',');
        out.push_str("\"fonts\":");
        push_str_array(out, &fonts);
        out.push(',');
        out.push_str("\"cmds\":[");
        for (i, c) in cmds.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(c);
        }
        out.push_str("]}");
    }
}

fn stamp_fonts(svg: &str) -> Vec<String> {
    let key = "font-family=\"";
    if let Some(i) = svg.find(key) {
        let rest = &svg[i + key.len()..];
        if let Some(j) = rest.find("\"") {
            return font_list(&rest[..j]);
        }
    }
    font_list("Songti SC, STSong, serif")
}

fn parse_stamp_svg(svg: &str) -> Vec<String> {
    let mut cmds = Vec::new();
    let default_fill = attr_in_tag(svg, "svg", "fill").unwrap_or_else(|| "#c0392b".into());
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        if rest.starts_with("</") {
            rest = &rest[1..];
            continue;
        }
        let Some(end) = rest.find('>') else {
            break;
        };
        let tag = &rest[1..end];
        let name = tag.split_whitespace().next().unwrap_or("");
        let self_close = tag.ends_with('/');
        let after = &rest[end + 1..];
        match name {
            "rect" => {
                let mut c = String::from("{\"t\":\"rect\"");
                c.push(',');
                push_kv_num(&mut c, "x", attr_f(tag, "x").unwrap_or(0.0));
                c.push(',');
                push_kv_num(&mut c, "y", attr_f(tag, "y").unwrap_or(0.0));
                c.push(',');
                push_kv_num(&mut c, "w", attr_f(tag, "width").unwrap_or(0.0));
                c.push(',');
                push_kv_num(&mut c, "h", attr_f(tag, "height").unwrap_or(0.0));
                if let Some(rx) = attr_f(tag, "rx") {
                    c.push(',');
                    push_kv_num(&mut c, "rx", rx);
                }
                let fill = attr(tag, "fill").unwrap_or_else(|| "none".into());
                let stroke = attr(tag, "stroke").unwrap_or_else(|| "none".into());
                c.push(',');
                push_kv_str(&mut c, "fill", &fill);
                c.push(',');
                push_kv_str(&mut c, "stroke", &stroke);
                c.push(',');
                push_kv_num(&mut c, "sw", attr_f(tag, "stroke-width").unwrap_or(0.0));
                c.push('}');
                cmds.push(c);
                rest = after;
            }
            "ellipse" => {
                let mut c = String::from("{\"t\":\"ellipse\"");
                c.push(',');
                push_kv_num(&mut c, "x", attr_f(tag, "cx").unwrap_or(0.0));
                c.push(',');
                push_kv_num(&mut c, "y", attr_f(tag, "cy").unwrap_or(0.0));
                c.push(',');
                push_kv_num(&mut c, "rx", attr_f(tag, "rx").unwrap_or(0.0));
                c.push(',');
                push_kv_num(&mut c, "ry", attr_f(tag, "ry").unwrap_or(0.0));
                let fill = attr(tag, "fill").unwrap_or_else(|| "none".into());
                let stroke = attr(tag, "stroke").unwrap_or_else(|| "none".into());
                c.push(',');
                push_kv_str(&mut c, "fill", &fill);
                c.push(',');
                push_kv_str(&mut c, "stroke", &stroke);
                c.push(',');
                push_kv_num(&mut c, "sw", attr_f(tag, "stroke-width").unwrap_or(0.0));
                c.push('}');
                cmds.push(c);
                rest = after;
            }
            "text" => {
                let (content, next) = if self_close {
                    (String::new(), after)
                } else if let Some(i) = after.find("</text>") {
                    (after[..i].to_owned(), &after[i + 7..])
                } else {
                    (String::new(), after)
                };
                let ch = content.trim();
                if !ch.is_empty() {
                    let fill = attr(tag, "fill").unwrap_or_else(|| default_fill.clone());
                    let mut c = String::from("{\"t\":\"g\"");
                    c.push(',');
                    push_kv_str(&mut c, "c", ch);
                    c.push(',');
                    push_kv_num(&mut c, "x", attr_f(tag, "x").unwrap_or(0.0));
                    c.push(',');
                    push_kv_num(&mut c, "y", attr_f(tag, "y").unwrap_or(0.0));
                    c.push(',');
                    push_kv_num(&mut c, "s", attr_f(tag, "font-size").unwrap_or(24.0));
                    c.push(',');
                    push_kv_str(&mut c, "col", &fill);
                    c.push('}');
                    cmds.push(c);
                }
                rest = next;
            }
            _ => {
                rest = after;
            }
        }
    }
    cmds
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!("{}=\"", name);
    let i = tag.find(&key)?;
    let rest = &tag[i + key.len()..];
    let j = rest.find("\"")?;
    Some(rest[..j].to_owned())
}

fn attr_in_tag(svg: &str, tag_name: &str, name: &str) -> Option<String> {
    let start = svg.find(&format!("<{}", tag_name))?;
    let end = svg[start..].find('>')? + start;
    attr(&svg[start..end], name)
}

fn attr_f(tag: &str, name: &str) -> Option<f32> {
    attr(tag, name)?.parse().ok()
}

fn push_kv_str(out: &mut String, k: &str, v: &str) {
    out.push('"');
    out.push_str(k);
    out.push_str("\":");
    push_str(out, v);
}

fn push_kv_num(out: &mut String, k: &str, v: f32) {
    out.push('"');
    out.push_str(k);
    out.push_str("\":");
    push_num(out, v);
}

fn push_str(out: &mut String, v: &str) {
    out.push('"');
    for ch in v.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn push_num(out: &mut String, v: f32) {
    if !v.is_finite() {
        out.push('0');
        return;
    }
    let mut s = format!("{v:.4}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s == "-0" {
        out.push('0');
    } else {
        out.push_str(&s);
    }
}

fn push_str_array(out: &mut String, items: &[String]) {
    out.push('[');
    for (i, s) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        push_str(out, s);
    }
    out.push(']');
}

fn render_scene_json(scene: &str) -> io::Result<Vec<u8>> {
    let tmp = tempfile_dir()?;
    let json_path = tmp.join("scene.json");
    let pdf_path = tmp.join("out.pdf");
    fs::write(&json_path, scene)?;
    let bin = renderer_bin()?;
    let output = Command::new(&bin).arg(&json_path).arg(&pdf_path).output()?;
    if !output.status.success() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(io::Error::other(format!(
            "tenglu-render-pdf 失败：{}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let bytes = fs::read(&pdf_path)?;
    let _ = fs::remove_dir_all(&tmp);
    if !bytes.starts_with(b"%PDF") {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "未写出 PDF"));
    }
    Ok(bytes)
}

fn tempfile_dir() -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "tenglu-pdf-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn renderer_bin() -> io::Result<PathBuf> {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    if let Some(p) = BIN.get() {
        return Ok(p.clone());
    }
    let src = swift_source_path()?;
    let cache = std::env::temp_dir().join("tenglu-render-pdf-bin");
    let src_meta = fs::metadata(&src)?;
    let need = match fs::metadata(&cache) {
        Ok(m) => m.modified().ok() < src_meta.modified().ok(),
        Err(_) => true,
    };
    if need {
        let output = Command::new("/usr/bin/swiftc")
            .args(["-O", "-o"])
            .arg(&cache)
            .arg(&src)
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "swiftc 编译失败：{}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
    }
    let _ = BIN.set(cache.clone());
    Ok(cache)
}

fn swift_source_path() -> io::Result<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let p = manifest_dir.join("tools/render_pdf.swift");
    if p.is_file() {
        return Ok(p);
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("找不到 {}", p.display()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use guji_engine::Point;
    use guji_svg::Margins;

    fn sample_list() -> (DisplayList, SvgOptions) {
        let list = DisplayList {
            size: Some((120.0, 160.0)),
            items: vec![
                Item::Stroke(Stroke::new(
                    Point { x: 0.0, y: 0.0 },
                    Point { x: 120.0, y: 0.0 },
                    1.0,
                )),
                Item::Glyph(Glyph::new('甲', Point { x: 40.0, y: 40.0 }, 28.0)),
                Item::Mark(Mark::ring(Point { x: 20.0, y: 80.0 }, 3.0, 0.6)),
                Item::Polygon(Polygon {
                    points: vec![
                        Point { x: 10.0, y: 100.0 },
                        Point { x: 30.0, y: 100.0 },
                        Point { x: 20.0, y: 120.0 },
                    ],
                    fill: Some(Color::Ink),
                    stroke: None,
                }),
            ],
        };
        let opts = SvgOptions::kaishu_xuan(120.0, 160.0).with_margins(Margins::uniform(12.0));
        (list, opts)
    }

    #[test]
    fn vector_pdf_has_font_subset_and_no_jpeg() {
        let (list, opts) = sample_list();
        let pdf = render_pages(&[list], &opts).expect("swift render");
        assert!(pdf.starts_with(b"%PDF"));
        assert!(pdf.windows(5).any(|w| w == b"%%EOF"));
        assert!(!pdf.windows(9).any(|w| w == b"DCTDecode"), "不得整页 JPEG");
        assert!(!pdf.windows(4).any(|w| w == b"JFIF"), "不得 JPEG");
        assert!(pdf.windows(8).any(|w| w == b"FontFile"), "应嵌入子集字体");
        assert!(pdf.windows(8).any(|w| w == b"BaseFont"), "应有 BaseFont");
        assert!(pdf.len() > 500, "太小: {}", pdf.len());
        assert!(pdf.len() < 200_000, "疑似未子集或塞了整库: {}", pdf.len());
    }

    #[test]
    fn stamp_svg_parses_rect_ellipse_text() {
        let yinshou = concat!(
            "<svg font-family=\"Songti SC\" fill=\"#c0392b\">",
            "<rect x=\"3\" y=\"3\" width=\"94\" height=\"94\" fill=\"none\" stroke=\"#c0392b\" stroke-width=\"6\"/>",
            "<text x=\"72\" y=\"44\" font-size=\"38\">般</text></svg>"
        );
        let cmds = parse_stamp_svg(yinshou);
        assert!(cmds.iter().any(|c| c.contains("\"t\":\"rect\"")));
        assert!(cmds.iter().any(|c| c.contains("\"c\":\"般\"")));
        let yajiao = concat!(
            "<svg fill=\"#c0392b\">",
            "<ellipse cx=\"50\" cy=\"50\" rx=\"45\" ry=\"46\" fill=\"none\" stroke=\"#c0392b\" stroke-width=\"6\"/>",
            "<text x=\"50\" y=\"47\" font-size=\"36\">謄</text></svg>"
        );
        let cmds2 = parse_stamp_svg(yajiao);
        assert!(cmds2.iter().any(|c| c.contains("ellipse")));
        assert!(cmds2.iter().any(|c| c.contains("謄")));
    }
}
