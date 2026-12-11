//! 《心经》样例端到端：源文本 → 引擎 → SVG，三种标点模式都要排得下、画得出。

use guji_engine::{PageSpec, PunctMode, RevisionView, VerticalGrid, parse};
use guji_svg::{Margins, SvgOptions, render};

const SAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples/xinjing.txt");

fn body() -> String {
    let source = std::fs::read_to_string(SAMPLE).unwrap();
    parse(&source).unwrap().body_text(RevisionView::Revised)
}

fn is_punct(ch: char) -> bool {
    guji_engine::punct::classify(ch) != guji_engine::Class::Text
}

fn grid() -> VerticalGrid {
    VerticalGrid::new(PageSpec::new(18, 20, 30.0))
}

fn svg(mode: PunctMode) -> String {
    let grid = grid();
    let (w, h) = grid.spec().block_size();
    let options = SvgOptions::new(w, h).with_margins(Margins::uniform(30.0));
    render(&grid.layout_punct(&body(), mode), &options)
}

#[test]
fn all_three_modes_fit_on_one_page_without_dropping_text() {
    let body = body();
    let text_chars = body.chars().filter(|c| !is_punct(*c)).count();
    let all_chars = body.chars().count();

    for (mode, expected) in [
        (PunctMode::Normal, all_chars),
        (PunctMode::Judou, text_chars),
        (PunctMode::None, text_chars),
    ] {
        let page = grid().layout_punct(&body, mode);
        assert_eq!(
            page.glyphs().count(),
            expected,
            "{mode:?} 有字被丢弃（页放不下？）"
        );
        assert_eq!(svg(mode).matches("<text ").count(), expected, "{mode:?}");
    }
}

#[test]
fn judou_svg_has_vermilion_marks_and_baiwen_has_none() {
    assert!(svg(PunctMode::Judou).matches("<circle").count() > 50);
    assert_eq!(svg(PunctMode::None).matches("<circle").count(), 0);
    assert_eq!(svg(PunctMode::Normal).matches("<circle").count(), 0);
}

#[test]
fn first_character_sits_in_the_top_right_corner() {
    let svg = svg(PunctMode::None);
    // 纸宽 18*30+60=600；版心右缘 570；首字格中心 570-15=555，基线 30+0.88*30=56.4
    assert!(
        svg.contains(r#"<text x="555" y="56.4" font-size="30">觀</text>"#),
        "{}",
        &svg[..400.min(svg.len())]
    );
}

// —— 阶段 1：整叶分页 ——

use guji_engine::{BanxinSpec, BookSpec};
use guji_svg::render_pages;

/// 与 `examples/xinjing_svg.rs` 同一套行款：每半叶 8 列 × 16 字、列距 1.35em、版心 1.6em。
fn book() -> BookSpec {
    BookSpec::new(PageSpec::new(8, 16, 30.0).with_column_pitch_em(1.35))
        .spread(BanxinSpec::new(48.0, "心經"))
}

fn body_glyphs(page: &guji_engine::DisplayList) -> String {
    page.glyphs()
        .filter(|g| g.size == 30.0)
        .map(|g| g.ch)
        .collect()
}

#[test]
fn xinjing_judou_spills_onto_a_second_leaf_without_losing_text() {
    let body = body();
    let pages = book().layout(&body, PunctMode::Judou);
    // 一叶 2×8×16 = 256 格，正文 260 字：第二叶 4 字
    assert_eq!(pages.len(), 2);
    let text: String = pages.iter().map(body_glyphs).collect();
    let expected: String = body.chars().filter(|c| !is_punct(*c)).collect();
    assert_eq!(text, expected);
    assert_eq!(body_glyphs(&pages[1]).chars().count(), 4);
    // 每个句读都在，且各页标记数之和与单网格一致
    let marks: usize = pages.iter().map(|p| p.marks().count()).sum();
    assert_eq!(
        marks,
        grid().layout_punct(&body, PunctMode::Judou).marks().count()
    );
}

#[test]
fn every_leaf_svg_has_frame_fishtails_title_and_its_leaf_number() {
    let pages = book().layout(&body(), PunctMode::Judou);
    let svgs = render_pages(
        &pages,
        &SvgOptions::new(0.0, 0.0).with_margins(Margins::uniform(30.0)),
    );
    for (svg, leaf) in svgs.iter().zip(["一", "二"]) {
        assert_eq!(svg.matches("<polygon").count(), 2, "双黑鱼尾");
        // 外框 4 + 内框 4 + 界行 7×2 + 版心边线 2
        assert_eq!(svg.matches("<line").count(), 24);
        assert!(svg.contains(">心</text>") && svg.contains(">經</text>"));
        assert!(svg.contains(&format!(">{leaf}</text>")), "缺叶码 {leaf}");
        assert_eq!(
            svg.matches("<text ").count(),
            svg.matches("</text>").count()
        );
    }
}

// —— 阶段 2：直接排 Document ——

use guji_engine::{LayoutOptions, RevisionMode};

fn doc() -> guji_engine::Document {
    parse(&std::fs::read_to_string(SAMPLE).unwrap()).unwrap()
}

#[test]
fn annotated_document_svg_has_small_jiazhu_and_vermilion_corrections() {
    let options = LayoutOptions::new(PunctMode::Judou)
        .with_revision(RevisionMode::Annotated)
        .run_on();
    let pages = book().layout_document(&doc(), &options);
    let svgs = render_pages(
        &pages,
        &SvgOptions::new(0.0, 0.0).with_margins(Margins::uniform(30.0)),
    );
    let all = svgs.concat();
    // 夹注小字 0.46em = 13.8，校改旁注 0.45em = 13.5（朱色）
    assert!(all.contains(r#"font-size="13.8">即</text>"#), "缺夹注小字");
    assert!(all.contains(r##"font-size="13.5" fill="#c0392b">諦</text>"##));
    assert!(all.contains(r##"font-size="13.5" fill="#c0392b">度</text>"##));
    // 增补的补字三角是朱色多边形
    assert!(all.contains(r##"<polygon"##) && all.matches("#c0392b").count() > 60);
    for svg in &svgs {
        assert_eq!(
            svg.matches("<text ").count(),
            svg.matches("</text>").count()
        );
    }
}

#[test]
fn modern_document_never_starts_a_column_with_closing_punctuation() {
    let options = LayoutOptions::new(PunctMode::Normal).run_on();
    let pages = book().layout_document(&doc(), &options);
    let closing = "︒︐︑︓︔︕︖﹂﹄︾︶";
    let opening = "﹁﹃︽︵";
    for page in &pages {
        let mut columns: std::collections::BTreeMap<i64, Vec<&guji_engine::Glyph>> =
            Default::default();
        for g in page.glyphs().filter(|g| g.size == 30.0) {
            columns
                .entry((g.origin.x * 10.0).round() as i64)
                .or_default()
                .push(g);
        }
        for col in columns.values_mut() {
            col.sort_by(|a, b| a.origin.y.total_cmp(&b.origin.y));
            assert!(!closing.contains(col[0].ch), "列首是 {}", col[0].ch);
            assert!(!opening.contains(col.last().unwrap().ch), "列尾是开引号");
        }
    }
    // 不丢字：所有正文字（含标点）都在
    let n: usize = pages
        .iter()
        .map(|p| p.glyphs().filter(|g| g.size == 30.0).count())
        .sum();
    assert!(n > 300, "{n}");
}
