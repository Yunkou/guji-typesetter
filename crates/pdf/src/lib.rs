//! `DisplayList` → PDF 写出器（零 Rust 依赖）。
//!
//! 为与 [`guji_svg`] 视觉对齐（本机 CJK 字体、印章），流程是：`guji_svg` 出每叶 SVG →
//! 把非正方形的 SVG 补成正方形画布（viewBox 外扩、纸色铺满）→ 本机 `qlmanage -t`
//! 栅格成正方形 PNG → `sips` 裁掉补上的边 → `sips` 转 JPEG → 嵌进多页 PDF（`/DCTDecode`）。
//!
//! `qlmanage -t` 只出正方形缩略图，直接栅格横版页面会把右边裁掉，所以先补方再裁回，
//! 让每页的宽高比与 SVG 一致、整叶完整可见。
//! 纯矢量 + Identity-H 无内嵌字库时中文不显示；内嵌完整 TTC 过大，故采用本机栅格。
//!
//! 需要 macOS 的 `qlmanage` 与 `sips`。测试请设 `TENGLU_EXPORT_DIR`。

use guji_engine::DisplayList;
use guji_svg::SvgOptions;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

/// 多页 PDF：每页一叶，视觉对齐 SVG。
pub fn render_pages(pages: &[DisplayList], options: &SvgOptions) -> io::Result<Vec<u8>> {
    let svgs = guji_svg::render_pages(pages, options);
    render_from_svgs(&svgs)
}

/// 由已生成的 SVG 页面组装 PDF。
pub fn render_from_svgs(svgs: &[String]) -> io::Result<Vec<u8>> {
    if svgs.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "没有可导出的页",
        ));
    }
    let tmp = tempfile_dir()?;
    let mut pages: Vec<(u32, u32, Vec<u8>)> = Vec::with_capacity(svgs.len());
    for (i, svg) in svgs.iter().enumerate() {
        let svg_path = tmp.join(format!("page-{i}.svg"));
        let padded = pad_to_square(svg);
        fs::write(&svg_path, &padded.svg)?;
        let square_png = rasterize_svg(&svg_path, &tmp)?;
        let png_path = if padded.is_padded() {
            let cropped = tmp.join(format!("page-{i}-crop.png"));
            crop_padding(&square_png, &cropped, &padded)?;
            cropped
        } else {
            square_png
        };
        let jpg_path = tmp.join(format!("page-{i}.jpg"));
        png_to_jpeg(&png_path, &jpg_path)?;
        let jpeg = fs::read(&jpg_path)?;
        let (w, h) = jpeg_size(&jpeg)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "JPEG 尺寸无法读取"))?;
        pages.push((w, h, jpeg));
    }
    let _ = fs::remove_dir_all(&tmp);
    Ok(build_pdf_from_jpegs(&pages))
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

/// 补成正方形后的 SVG 与几何信息（单位：SVG 用户单位）。
struct PaddedSvg {
    svg: String,
    width: f32,
    height: f32,
    side: f32,
    /// 左侧补白
    pad_left: f32,
    /// 上侧补白
    pad_top: f32,
}

impl PaddedSvg {
    fn is_padded(&self) -> bool {
        self.pad_left > 0.01 || self.pad_top > 0.01
    }
}

/// 非正方形的 SVG：外层 `<svg>` 改成正方形，viewBox 向短边两侧外扩，内容居中；
/// 纸底 `<rect width="100%" height="100%">` 改为覆盖整个正方形，补白与纸色一致。
fn pad_to_square(svg: &str) -> PaddedSvg {
    let plain = |svg: &str| PaddedSvg {
        svg: svg.to_owned(),
        width: 0.0,
        height: 0.0,
        side: 0.0,
        pad_left: 0.0,
        pad_top: 0.0,
    };
    let Some(start) = svg.find("<svg") else {
        return plain(svg);
    };
    let Some(rel_end) = svg[start..].find('>') else {
        return plain(svg);
    };
    let end = start + rel_end + 1;
    let tag = &svg[start..end];
    let (Some(w), Some(h)) = (attr_number(tag, "width"), attr_number(tag, "height")) else {
        return plain(svg);
    };
    if w <= 0.0 || h <= 0.0 || (w - h).abs() < 0.01 {
        return plain(svg);
    }
    let side = w.max(h);
    let pad_left = (side - w) / 2.0;
    let pad_top = (side - h) / 2.0;
    let mut new_tag = set_attr(tag, "width", &fmt_num(side));
    new_tag = set_attr(&new_tag, "height", &fmt_num(side));
    let view_box = format!(
        "{} {} {} {}",
        fmt_num(-pad_left),
        fmt_num(-pad_top),
        fmt_num(side),
        fmt_num(side)
    );
    new_tag = set_attr(&new_tag, "viewBox", &view_box);
    let mut out = String::with_capacity(svg.len() + 64);
    out.push_str(&svg[..start]);
    out.push_str(&new_tag);
    out.push_str(&svg[end..]);
    // 纸底铺满正方形（只改第一处整页底色矩形）
    if let Some(r) = out.find("<rect width=\"100%\" height=\"100%\"") {
        let replacement = format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
            fmt_num(-pad_left),
            fmt_num(-pad_top),
            fmt_num(side),
            fmt_num(side)
        );
        out.replace_range(
            r..r + "<rect width=\"100%\" height=\"100%\"".len(),
            &replacement,
        );
    }
    PaddedSvg {
        svg: out,
        width: w,
        height: h,
        side,
        pad_left,
        pad_top,
    }
}

fn fmt_num(v: f32) -> String {
    let mut s = format!("{v:.3}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s == "-0" { "0".to_owned() } else { s }
}

/// 读外层标签上的数值属性（可带 px 等单位后缀则失败，SVG 写出器不带单位）。
fn attr_number(tag: &str, name: &str) -> Option<f32> {
    attr_value(tag, name)?.parse().ok()
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let i = tag.find(&key)?;
    let rest = &tag[i + key.len()..];
    let j = rest.find('"')?;
    Some(rest[..j].to_owned())
}

fn set_attr(tag: &str, name: &str, value: &str) -> String {
    let key = format!(" {name}=\"");
    if let Some(i) = tag.find(&key) {
        let rest = &tag[i + key.len()..];
        if let Some(j) = rest.find('"') {
            return format!("{}{}{}", &tag[..i + key.len()], value, &rest[j..]);
        }
    }
    // 没有该属性：插在结尾 `>` 前
    let close = tag.rfind('>').unwrap_or(tag.len());
    format!("{} {name}=\"{value}\"{}", &tag[..close], &tag[close..])
}

fn png_size(path: &Path) -> io::Result<(u32, u32)> {
    let bytes = fs::read(path)?;
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "不是 PNG"));
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    Ok((w, h))
}

/// 从正方形栅格图里裁出原页面区域。`sips --cropOffset` 的两个参数依次是纵向、横向偏移。
fn crop_padding(square: &Path, out: &Path, p: &PaddedSvg) -> io::Result<()> {
    let (pw, ph) = png_size(square)?;
    let side_px = pw.min(ph) as f32;
    let k = side_px / p.side;
    let crop_w = (p.width * k).round().max(1.0) as u32;
    let crop_h = (p.height * k).round().max(1.0) as u32;
    let off_x = (p.pad_left * k).round() as u32;
    let off_y = (p.pad_top * k).round() as u32;
    let output = Command::new("sips")
        .args(["-c", &crop_h.to_string(), &crop_w.to_string()])
        .args(["--cropOffset", &off_y.to_string(), &off_x.to_string()])
        .arg(square)
        .arg("--out")
        .arg(out)
        .output()?;
    if !output.status.success() || !out.is_file() {
        return Err(io::Error::other(format!(
            "sips 裁边失败：{}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(())
}

fn rasterize_svg(svg_path: &Path, out_dir: &Path) -> io::Result<PathBuf> {
    let output = Command::new("qlmanage")
        .args(["-t", "-s", "1600", "-o"])
        .arg(out_dir)
        .arg(svg_path)
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "qlmanage 栅格失败：{}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let name = svg_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("page.svg");
    let png = out_dir.join(format!("{name}.png"));
    if png.is_file() {
        return Ok(png);
    }
    let alt = out_dir.join(format!(
        "{}.png",
        svg_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("page")
    ));
    if alt.is_file() {
        return Ok(alt);
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("qlmanage 未写出 PNG（预期 {}）", png.display()),
    ))
}

fn png_to_jpeg(png: &Path, jpeg: &Path) -> io::Result<()> {
    let output = Command::new("sips")
        .args(["-s", "format", "jpeg", "-s", "formatOptions", "90"])
        .arg(png)
        .args(["--out"])
        .arg(jpeg)
        .output()?;
    if !output.status.success() || !jpeg.is_file() {
        return Err(io::Error::other(format!(
            "sips 转 JPEG 失败：{}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(())
}

fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    // 扫 SOF0/SOF2 标记
    let mut i = 2usize;
    while i + 9 < jpeg.len() {
        if jpeg[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = jpeg[i + 1];
        if marker == 0xD8 || marker == 0xD9 {
            i += 2;
            continue;
        }
        if i + 4 >= jpeg.len() {
            break;
        }
        let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
        if matches!(marker, 0xC0..=0xC2) {
            let h = u16::from_be_bytes([jpeg[i + 5], jpeg[i + 6]]) as u32;
            let w = u16::from_be_bytes([jpeg[i + 7], jpeg[i + 8]]) as u32;
            return Some((w, h));
        }
        i += 2 + len;
    }
    None
}

fn build_pdf_from_jpegs(pages: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(Vec::new()); // 1 catalog
    objects.push(Vec::new()); // 2 pages

    let mut page_ids = Vec::new();
    for (w, h, jpeg) in pages {
        let img_id = objects.len() + 1;
        objects.push(jpeg_xobject(*w, *h, jpeg));
        let content = format!("q {w} 0 0 {h} 0 0 cm /Im0 Do Q\n");
        let content_id = objects.len() + 1;
        objects.push(stream_obj(content.as_bytes()));
        let page_id = objects.len() + 1;
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents {content_id} 0 R /Resources << /XObject << /Im0 {img_id} 0 R >> >> >>"
            )
            .into_bytes(),
        );
        page_ids.push(page_id);
    }

    let kids = page_ids
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    objects[1] = format!(
        "<< /Type /Pages /Kids [{kids}] /Count {} >>",
        page_ids.len()
    )
    .into_bytes();
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R >>".to_vec();
    write_pdf(&objects, 1)
}

fn jpeg_xobject(w: u32, h: u32, jpeg: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} \
         /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
        jpeg.len()
    )
    .into_bytes();
    out.extend_from_slice(jpeg);
    out.extend_from_slice(b"\nendstream");
    out
}

fn stream_obj(data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    if !data.ends_with(b"\n") {
        out.push(b'\n');
    }
    out.extend_from_slice(b"endstream");
    out
}

fn write_pdf(objects: &[Vec<u8>], catalog_id: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    out.extend_from_slice(b"%\xE2\xE3\xCF\xD3\n");
    let mut offsets = Vec::with_capacity(objects.len() + 1);
    offsets.push(0);
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        let _ = writeln!(out, "{} 0 obj", i + 1);
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = out.len();
    let _ = write!(out, "xref\n0 {}\n", objects.len() + 1);
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        let _ = writeln!(out, "{off:010} 00000 n ");
    }
    let _ = write!(
        out,
        "trailer\n<< /Size {} /Root {} 0 R >>\nstartxref\n{}\n%%EOF\n",
        objects.len() + 1,
        catalog_id,
        xref_at
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_from_svg_has_header_and_jpeg() {
        let svg = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="120" height="90" viewBox="0 0 120 90">
  <rect width="100%" height="100%" fill="#faf6ee"/>
  <text x="60" y="50" font-size="28" text-anchor="middle" font-family="Songti SC, serif" fill="#1b1612">甲</text>
</svg>"##;
        let pdf = render_from_svgs(&[svg.to_owned()]).expect("qlmanage+sips");
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.windows(5).any(|w| w == b"%%EOF"));
        assert!(
            pdf.windows(10).any(|w| w == b"/DCTDecode"),
            "{:?}",
            &pdf[0..80.min(pdf.len())]
        );
        assert!(pdf.len() > 1000);
        // 页面宽高比与 SVG 一致（120×90 → 4:3），不再是 qlmanage 的正方形
        let text = String::from_utf8_lossy(&pdf);
        let i = text.find("/MediaBox [0 0 ").expect("MediaBox");
        let rest = &text[i + "/MediaBox [0 0 ".len()..];
        let nums: Vec<f32> = rest[..rest.find(']').unwrap()]
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        let ratio = nums[0] / nums[1];
        assert!((ratio - 120.0 / 90.0).abs() < 0.01, "MediaBox {nums:?}");
    }

    #[test]
    fn padding_squares_the_canvas_and_keeps_content_centered() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100">
  <rect width="100%" height="100%" fill="#faf6ee"/>
</svg>"##;
        let p = pad_to_square(svg);
        assert!(p.is_padded());
        assert!(p.svg.contains(r#"width="200" height="200""#), "{}", p.svg);
        assert!(p.svg.contains(r#"viewBox="0 -50 200 200""#), "{}", p.svg);
        assert!(
            p.svg
                .contains(r#"<rect x="0" y="-50" width="200" height="200""#),
            "{}",
            p.svg
        );
        let square = pad_to_square(r#"<svg width="50" height="50"></svg>"#);
        assert!(!square.is_padded());
    }
}
