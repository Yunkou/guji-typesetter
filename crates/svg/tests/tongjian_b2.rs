//! 阶段 B2：《通鑑紀事本末・敘》两叶与体例小样例——与 `samples/preview/tongjian-*-b2*.svg` 逐字一致，
//! 并钉住三段式版心、扁平鱼尾、低格卷首题、朱色 `◎` 二级篇题、左末列卷尾题与分段换列。

#[path = "../examples/support/tongjian_b2.rs"]
mod b2;

use guji_engine::{Color, DisplayList, Glyph};
use guji_svg::render_pages;

const PREVIEW_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples/preview");

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-2
}

fn body(page: &DisplayList) -> Vec<&Glyph> {
    page.glyphs().filter(|g| close(g.size, b2::FONT)).collect()
}

fn banxin(page: &DisplayList) -> Vec<&Glyph> {
    page.glyphs().filter(|g| g.size < b2::FONT - 1.0).collect()
}

fn first(page: &DisplayList, ch: char) -> &Glyph {
    body(page).into_iter().find(|g| g.ch == ch).unwrap()
}

/// 本叶最左一列的 x（引擎坐标 x 向左增长，所以是最大值）。
fn leftmost(page: &DisplayList) -> f32 {
    body(page)
        .iter()
        .map(|g| g.origin.x)
        .fold(f32::MIN, f32::max)
}

/// 第 `row` 格相对首行的下移量（行距 1.10em）。
fn rows(n: f32) -> f32 {
    n * 1.10 * b2::FONT
}

#[test]
fn preview_files_are_up_to_date() {
    let xu = render_pages(&b2::xu_pages(), &b2::paper());
    let conventions = render_pages(&b2::conventions_pages(), &b2::paper());
    for (name, want) in [
        ("tongjian-xu-b2-leaf1.svg", &xu[0]),
        ("tongjian-xu-b2-leaf2.svg", &xu[1]),
        ("tongjian-conventions-b2.svg", &conventions[0]),
    ] {
        let file = std::fs::read_to_string(format!("{PREVIEW_DIR}/{name}")).unwrap_or_else(|_| {
            panic!("先跑 cargo run -p guji-svg --example tongjian_b2_svg：{name}")
        });
        assert!(&file == want, "{name} 过期了：重跑示例生成");
    }
}

#[test]
fn xu_is_two_leaves_and_nothing_is_dropped() {
    let pages = b2::xu_pages();
    assert_eq!(pages.len(), 2);
    let text: String = pages.iter().flat_map(|p| body(p)).map(|g| g.ch).collect();
    let source = std::fs::read_to_string(b2::XU_SOURCE).unwrap();
    // 题 + 正文 + 落款：去掉全部标点与标记行后逐字相同
    let want: String = source
        .lines()
        .filter(|l| !l.starts_with('%') && !l.is_empty())
        .map(|l| l.trim_start_matches(['#', '>', ' ']))
        .collect::<String>()
        .chars()
        .filter(|c| !"，。、！？；：《》「」『』（）_".contains(*c))
        .collect();
    assert_eq!(text, want);
}

#[test]
fn heading_starts_two_cells_low_and_paragraphs_start_new_columns_at_the_top() {
    let pages = b2::xu_pages();
    let leaf = &pages[0];
    let top = first(leaf, '初').origin.y;
    // 卷首题低两格，独占首列（最右列）
    let title = first(leaf, '通');
    assert!(close(title.origin.y - top, rows(2.0)), "{title:?}");
    let right_edge = body(leaf)
        .iter()
        .map(|g| g.origin.x)
        .fold(f32::MAX, f32::min);
    assert!(close(title.origin.x, right_edge));
    assert!(first(leaf, '初').origin.x > title.origin.x, "正文另起一列");
    // 第二段「嗟乎」另起一列、顶格；上一段末字「也」所在列留着空
    let (para2, prev) = (first(leaf, '嗟'), first(leaf, '泣'));
    assert!(close(para2.origin.y, top));
    assert!(para2.origin.x > prev.origin.x + 1.0, "分段换列");
    let same_column_after_prev = body(leaf)
        .into_iter()
        .filter(|g| close(g.origin.x, prev.origin.x) && g.origin.y > prev.origin.y + 1.0)
        .count();
    assert_eq!(
        same_column_after_prev, 1,
        "「泣」之后本列只剩「也」，不接下一段"
    );
}

#[test]
fn colophon_is_low_in_the_leftmost_column_of_the_last_leaf() {
    let pages = b2::xu_pages();
    let leaf = &pages[1];
    let top = body(leaf)
        .iter()
        .map(|g| g.origin.y)
        .fold(f32::MAX, f32::min);
    let sign = first(leaf, '淳');
    assert!(close(sign.origin.x, leftmost(leaf)), "最左列");
    assert!(close(sign.origin.y - top, rows(5.0)), "低五格");
    // 落款列之外，这一叶其余的字都在右半叶，中间隔着整个左半叶的空列
    let others = body(leaf)
        .into_iter()
        .filter(|g| !close(g.origin.x, sign.origin.x));
    let gap = others.map(|g| g.origin.x).fold(f32::MIN, f32::max);
    assert!(sign.origin.x - gap > 5.0 * 1.55 * b2::FONT, "{gap}");
    // 落款文字完整
    let column: String = body(leaf)
        .into_iter()
        .filter(|g| close(g.origin.x, sign.origin.x))
        .map(|g| g.ch)
        .collect();
    assert_eq!(column, "淳熙元年三月戊子廬陵楊萬里敘");
}

#[test]
fn three_section_banxin_has_flat_ink_fishtails_and_a_small_leaf_number() {
    for (index, leaf) in b2::xu_pages().iter().enumerate() {
        let tails: Vec<_> = leaf.polygons().collect();
        assert_eq!(tails.len(), 2, "双鱼尾");
        let banxin_w = 1.4 * b2::FONT;
        for t in &tails {
            assert_eq!(t.fill, Some(Color::Ink), "墨黑，不用深绛");
            let ys: Vec<f32> = t.points.iter().map(|p| p.y).collect();
            let height = ys.iter().cloned().fold(f32::MIN, f32::max)
                - ys.iter().cloned().fold(f32::MAX, f32::min);
            assert!(height < 0.35 * banxin_w, "扁平：{height}");
        }
        let small = banxin(leaf);
        assert_eq!(small.iter().map(|g| g.ch).collect::<String>(), {
            let leaf_no = if index == 0 { "一" } else { "二" };
            format!("通鑑紀事本末敘{leaf_no}")
        });
        let title_size = small[0].size;
        let number = small.last().unwrap();
        assert!(number.size < title_size, "叶码比篇名小");
        // 篇名在两鱼尾之间，叶码在下鱼尾之下
        let (upper, lower) = (tails[0], tails[1]);
        let upper_bottom = upper.points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let lower_top = lower.points.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let lower_bottom = lower.points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!(small[0].origin.y > upper_bottom);
        assert!(small[6].origin.y + small[6].size < lower_top);
        assert!(number.origin.y > lower_bottom);
    }
}

#[test]
fn conventions_sample_has_vermilion_double_circles_label_book_title_and_tail_title() {
    let pages = b2::conventions_pages();
    assert_eq!(pages.len(), 1);
    let leaf = &pages[0];

    // 两个二级篇题 → 两个朱色 ◎（外圈 + 内点）；句读圈仍是更小的细朱圈
    let big_rings: Vec<_> = leaf
        .marks()
        .filter(|m| !m.filled && m.radius > 0.25 * b2::FONT)
        .collect();
    let dots: Vec<_> = leaf.marks().filter(|m| m.filled).collect();
    assert_eq!(big_rings.len(), 2);
    assert_eq!(dots.len(), 2);
    assert!(
        big_rings
            .iter()
            .chain(&dots)
            .all(|m| m.color == Color::Vermilion)
    );
    for (ring, dot) in big_rings.iter().zip(&dots) {
        assert_eq!(ring.center, dot.center, "同心");
    }
    // ◎ 紧贴篇题首字、在其正上方一格
    let title = first(leaf, '三');
    let ring = big_rings[0];
    assert!(close(ring.center.x, title.origin.x + b2::FONT / 2.0));
    // 圈心在篇题首字上一格的正中：与首字字心相隔一个行距
    assert!(
        close(
            title.origin.y + 0.5 * b2::FONT - ring.center.y,
            1.10 * b2::FONT
        ),
        "{ring:?} {title:?}"
    );

    // 版心：上段短栏题、中段卷名、下段总书名 + 小号叶码
    let small = banxin(leaf);
    assert_eq!(
        small.iter().map(|g| g.ch).collect::<String>(),
        "通鑑紀事卷第一本末一"
    );
    assert!(small[0].size < small[4].size, "短栏题比卷名小");
    assert!(small[9].size < small[4].size, "叶码比卷名小");
    let tails: Vec<_> = leaf.polygons().collect();
    assert!(
        small[3].origin.y + small[3].size < tails[0].points[0].y,
        "短栏题在上鱼尾之上"
    );
    assert!(
        small[7].origin.y > tails[1].points[0].y,
        "总书名在下鱼尾之下"
    );

    // 卷尾题在最左列
    let end = first(leaf, '終');
    assert!(close(end.origin.x, leftmost(leaf)));
}

#[test]
fn every_glyph_and_mark_stays_inside_the_frame() {
    for leaf in b2::xu_pages().iter().chain(&b2::conventions_pages()) {
        let (w, h) = leaf.size.unwrap();
        for g in leaf.glyphs() {
            assert!(g.origin.x >= 0.0 && g.origin.x + g.size <= w, "{g:?}");
            assert!(g.origin.y >= 0.0 && g.origin.y + g.size <= h, "{g:?}");
        }
        for m in leaf.marks() {
            assert!(m.center.x - m.radius >= 0.0 && m.center.x + m.radius <= w);
            assert!(m.center.y - m.radius >= 0.0 && m.center.y + m.radius <= h);
        }
    }
}

#[test]
fn modern_options_keep_headings_plain() {
    // 默认选项 = 现代本：没有 ◎、没有低格、卷尾题不挪位
    use guji_engine::{LayoutOptions, PunctMode, parse};
    let doc = parse(&std::fs::read_to_string(b2::CONVENTIONS_SOURCE).unwrap()).unwrap();
    let pages = b2::conventions_book().layout_document(&doc, &LayoutOptions::new(PunctMode::Judou));
    let leaf = &pages[0];
    assert_eq!(
        leaf.marks().filter(|m| m.radius > 0.25 * b2::FONT).count(),
        0
    );
    let top = first(leaf, '初').origin.y;
    assert!(close(first(leaf, '通').origin.y, top), "卷首题顶格");
    assert!(close(first(leaf, '三').origin.y, top), "篇题顶格");
}
