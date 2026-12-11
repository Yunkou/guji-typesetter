//! 三态标点的端到端断言（原先 dump.rs 只打印、不断言）。

use guji_engine::{Item, PageSpec, PunctMode, VerticalGrid};

const SRC: &str = "永天地玄黄，宇宙洪荒。日月盈昃，辰宿列张。寒来暑往，秋收冬藏。";

fn grid() -> VerticalGrid {
    VerticalGrid::new(PageSpec::new(6, 10, 30.0))
}

#[test]
fn normal_gives_every_character_a_cell_and_no_marks() {
    let page = grid().layout_punct(SRC, PunctMode::Normal);
    assert_eq!(page.glyphs().count(), SRC.chars().count());
    assert_eq!(page.marks().count(), 0);
    // 竖排标点用竖排替代形
    assert!(page.text().contains('︐') && page.text().contains('︒'));
}

#[test]
fn judou_hangs_marks_on_the_previous_character() {
    let page = grid().layout_punct(SRC, PunctMode::Judou);
    assert_eq!(
        page.text(),
        "永天地玄黄宇宙洪荒日月盈昃辰宿列张寒来暑往秋收冬藏"
    );
    let marks: Vec<_> = page.marks().collect();
    assert_eq!(marks.len(), 6);
    // 逗号三个是实心点，句号三个是空心圈
    assert_eq!(marks.iter().filter(|m| m.filled).count(), 3);
    // 第一个标记挂在第 5 个字「黄」上：在它的字格内，且偏右下
    let anchor = page.glyphs().nth(4).unwrap();
    let m = marks[0];
    assert!(m.center.x > anchor.origin.x && m.center.x < anchor.origin.x + anchor.size / 2.0);
    assert!(m.center.y > anchor.origin.y + anchor.size / 2.0);
    assert!(page.items.iter().all(|i| !matches!(i, Item::Stroke(_))));
}

#[test]
fn baiwen_drops_all_punctuation_silently() {
    let page = grid().layout_punct(SRC, PunctMode::None);
    assert_eq!(page.glyphs().count(), 25);
    assert_eq!(page.marks().count(), 0);
}
