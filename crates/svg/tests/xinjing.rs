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
