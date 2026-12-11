//! 阶段 B1：《通鑑紀事本末・敘》第一叶的视觉层级——与预览 `samples/preview/tongjian-xu-b1.svg` 逐字一致，
//! 并钉住框 / 界行 / 细朱圈 / 行列距 / 白纸楷体这几项结构。

#[path = "../examples/support/tongjian_b1.rs"]
mod b1;

use guji_engine::Color;
use guji_svg::render_pages;

const PREVIEW: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../samples/preview/tongjian-xu-b1.svg"
);

fn leaf_one() -> String {
    render_pages(&b1::pages(), &b1::paper()).remove(0)
}

fn attr(tag: &str, name: &str) -> f32 {
    let key = format!(r#" {name}=""#);
    let start = tag.find(&key).unwrap() + key.len();
    let end = start + tag[start..].find('"').unwrap();
    tag[start..end].parse().unwrap()
}

#[test]
fn preview_file_is_up_to_date() {
    let file = std::fs::read_to_string(PREVIEW)
        .expect("先跑 cargo run -p guji-svg --example tongjian_b1_svg");
    assert!(
        file == leaf_one(),
        "tongjian-xu-b1.svg 过期了：重跑示例生成"
    );
}

#[test]
fn leaf_one_is_a_full_nine_by_twenty_one_spread() {
    let pages = b1::pages();
    assert!(pages.len() >= 2, "全文不止一叶");
    let leaf = &pages[0];
    let body: Vec<_> = leaf.glyphs().filter(|g| g.size == b1::FONT).collect();
    // 卷首题独占首列；正文每段另起一列，两半叶共 18 列、每列至多 21 字
    let mut columns: std::collections::BTreeMap<i64, usize> = Default::default();
    for g in &body {
        *columns
            .entry((g.origin.x * 100.0).round() as i64)
            .or_default() += 1;
    }
    assert_eq!(columns.len(), 18);
    assert_eq!(columns.values().max(), Some(&21));
    assert_eq!(columns.values().next(), Some(&7), "首列是卷首题");
    // 列距 1.55em、行距 1.10em
    let (a, b) = (body[7], body[8]);
    assert!((b.origin.y - a.origin.y - 1.10 * b1::FONT).abs() < 1e-3);
    let next_col = body[7 + 21];
    assert!((next_col.origin.x - a.origin.x - 1.55 * b1::FONT).abs() < 1e-3);
}

#[test]
fn frame_is_heavy_crimson_and_column_lines_are_hairlines() {
    let leaf = &b1::pages()[0];
    let frame: Vec<_> = leaf
        .strokes()
        .filter(|s| s.color == Color::Crimson)
        .collect();
    let lines: Vec<_> = leaf
        .strokes()
        .filter(|s| s.color == Color::Hairline)
        .collect();
    assert_eq!(lines.len(), 2 * 8, "两半叶各 8 条界行");
    assert!(frame.len() >= 4);
    let heavy = frame.iter().map(|s| s.width).fold(0.0, f32::max);
    assert!(lines.iter().all(|s| s.width * 5.0 < heavy));
    assert!(
        leaf.strokes().all(|s| s.color != Color::Ink),
        "B1 不再有墨色网格"
    );

    let svg = leaf_one();
    assert!(svg.contains(r##"<rect width="100%" height="100%" fill="#ffffff"/>"##));
    assert!(svg.contains(r#"font-family="Kaiti TC, STKaiti, BiauKai"#));
    assert_eq!(svg.matches(r##"stroke="#cdc6bc""##).count(), 16);
}

#[test]
fn every_judou_is_a_thin_hollow_ring() {
    let svg = leaf_one();
    let circles: Vec<&str> = svg.lines().filter(|l| l.contains("<circle")).collect();
    assert!(circles.len() > 60, "{}", circles.len());
    for c in &circles {
        assert!(c.contains(r#"fill="none""#), "{c}");
        assert!(c.contains(r##"stroke="#b3261e""##), "{c}");
        let r = attr(c, "r");
        assert!(
            r > 0.11 * b1::FONT - 1e-3 && r < 0.13 * b1::FONT + 1e-3,
            "{c}"
        );
        assert!(attr(c, "stroke-width") < 0.25 * r, "{c}");
    }
}
