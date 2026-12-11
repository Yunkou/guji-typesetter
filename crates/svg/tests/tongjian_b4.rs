//! 阶段 B4：新基准四叶——《通鑑紀事本末・敘》两叶 +《卷一・三家分晉》两叶，与
//! `samples/preview/tongjian-{xu,juan1}-b4-leaf*.svg` 逐字一致，并钉住刻本体例全量：
//! 三段式版心与扁平墨黑鱼尾、卷首题低两格、朱色 `◎` 二级篇题、末叶最左列卷尾题、
//! 书名线 / 专名线贴字不压界行、列宽内印章不压字不压圈、`source_map` 指回原字、正文一字不丢。

#[path = "../examples/support/tongjian_b4.rs"]
mod b4;

use b4::{Bench, FONT, JUAN1, XU};
use guji_engine::{Color, DisplayList, Glyph, Rect, Stamp};
use guji_svg::render_pages;

const PREVIEW_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples/preview");
/// 列距 1.55em：字格左缘到左界行中线 0.275em
const INSET: f32 = 0.275 * FONT;
const ROW: f32 = 1.10 * FONT;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-2
}

fn body(page: &DisplayList) -> Vec<&Glyph> {
    page.glyphs().filter(|g| close(g.size, FONT)).collect()
}

fn first(page: &DisplayList, ch: char) -> &Glyph {
    body(page).into_iter().find(|g| g.ch == ch).unwrap()
}

fn top(page: &DisplayList) -> f32 {
    body(page)
        .iter()
        .map(|g| g.origin.y)
        .fold(f32::MAX, f32::min)
}

fn rightmost(page: &DisplayList) -> f32 {
    body(page)
        .iter()
        .map(|g| g.origin.x)
        .fold(f32::MAX, f32::min)
}

fn leftmost(page: &DisplayList) -> f32 {
    body(page)
        .iter()
        .map(|g| g.origin.x)
        .fold(f32::MIN, f32::max)
}

fn column(page: &DisplayList, x: f32) -> String {
    body(page)
        .into_iter()
        .filter(|g| close(g.origin.x, x))
        .map(|g| g.ch)
        .collect()
}

#[test]
fn preview_files_are_up_to_date() {
    for bench in b4::ALL {
        let leaves = render_pages(&b4::layout(bench).pages, &b4::paper(bench));
        assert_eq!(leaves.len(), 2, "{} 恰好两叶", bench.key);
        for (i, want) in leaves.iter().enumerate() {
            let name = b4::file_name(bench, i);
            let file =
                std::fs::read_to_string(format!("{PREVIEW_DIR}/{name}")).unwrap_or_else(|_| {
                    panic!("先跑 cargo run -p guji-svg --example tongjian_b4_svg：{name}")
                });
            assert!(&file == want, "{name} 过期了：重跑示例生成");
        }
    }
}

#[test]
fn every_source_character_is_set_and_nothing_is_dropped() {
    for bench in b4::ALL {
        let layout = b4::layout(bench);
        let text: String = layout
            .pages
            .iter()
            .flat_map(|p| body(p))
            .map(|g| g.ch)
            .collect();
        let want: String = b4::source(bench)
            .lines()
            .filter(|l| !l.starts_with('%') && !l.is_empty())
            .map(|l| l.trim_start_matches(['#', '>', ' ']))
            .collect::<String>()
            .chars()
            .filter(|c| !"，。、！？；：《》「」『』（）_".contains(*c))
            .collect();
        assert_eq!(text, want, "{}", bench.key);
    }
}

#[test]
fn heading_is_two_cells_low_and_juan1_subheading_carries_a_vermilion_ring() {
    for bench in b4::ALL {
        let layout = b4::layout(bench);
        let leaf = &layout.pages[0];
        let title = first(leaf, '通');
        assert!(close(title.origin.x, rightmost(leaf)), "卷首题在首列");
        assert!(close(title.origin.y - top(leaf), 2.0 * ROW), "低两格");
        assert_eq!(column(leaf, title.origin.x), bench.title);
    }
    let layout = b4::layout(JUAN1);
    let leaf = &layout.pages[0];
    let sub = first(leaf, '三');
    assert_eq!(column(leaf, sub.origin.x), "三家分晉");
    assert!(sub.origin.x > rightmost(leaf) + 1.0, "篇题另起一列");
    assert!(
        close(sub.origin.y - top(leaf), 2.0 * ROW),
        "◎ 低一格，题自第三格起"
    );
    let ring: Vec<_> = leaf
        .marks()
        .filter(|m| m.color == Color::Vermilion && m.center.y < sub.origin.y)
        .filter(|m| m.center.x > sub.origin.x && m.center.x < sub.origin.x + FONT)
        .collect();
    assert!(
        ring.iter().any(|m| m.filled) && ring.iter().any(|m| !m.filled),
        "◎ = 外圈 + 实心内点：{ring:?}"
    );
    // 首段「初」顶格另起一列；「趙簡子」另起一段，上一段末字「氏」所在列不接排
    let chu = first(leaf, '初');
    assert!(close(chu.origin.y, top(leaf)) && chu.origin.x > sub.origin.x + 1.0);
    let (para, prev) = (first(leaf, '趙'), first(leaf, '輔'));
    assert!(
        close(para.origin.y, top(leaf)) && para.origin.x > prev.origin.x + 1.0,
        "分段换列"
    );
}

#[test]
fn closing_title_sits_low_in_the_leftmost_column_of_the_last_leaf() {
    for (bench, want) in [
        (XU, "淳熙元年三月戊子廬陵楊萬里敘"),
        (JUAN1, "通鑑紀事本末卷一"),
    ] {
        let layout = b4::layout(bench);
        let leaf = &layout.pages[1];
        let x = leftmost(leaf);
        assert_eq!(column(leaf, x), want, "{}", bench.key);
        let head = body(leaf)
            .into_iter()
            .find(|g| close(g.origin.x, x))
            .unwrap();
        assert!(close(head.origin.y - top(leaf), 5.0 * ROW), "低五格");
    }
    // 《卷一》第二叶排得满：左半叶直到落款前一列都有字
    let layout = b4::layout(JUAN1);
    let leaf = &layout.pages[1];
    let mut columns: Vec<i64> = body(leaf)
        .iter()
        .map(|g| (g.origin.x * 10.0).round() as i64)
        .collect();
    columns.sort();
    columns.dedup();
    assert_eq!(columns.len(), 18, "正文 17 列 + 卷尾题 1 列");
}

#[test]
fn banxin_is_three_section_with_flat_ink_fishtails_and_leaf_numbers() {
    for bench in b4::ALL {
        for (i, leaf) in b4::layout(bench).pages.iter().enumerate() {
            let tails: Vec<_> = leaf.polygons().collect();
            assert_eq!(tails.len(), 2, "双鱼尾");
            for t in tails {
                assert_eq!(t.fill, Some(Color::Ink));
                let ys: Vec<f32> = t.points.iter().map(|p| p.y).collect();
                let h = ys.iter().cloned().fold(f32::MIN, f32::max)
                    - ys.iter().cloned().fold(f32::MAX, f32::min);
                assert!(h < 0.35 * 1.4 * FONT, "扁平：{h}");
            }
            let small: String = leaf
                .glyphs()
                .filter(|g| g.size < FONT - 1.0)
                .map(|g| g.ch)
                .collect();
            let number = ["一", "二"][i];
            assert!(
                small.starts_with(bench.title) && small.ends_with(number),
                "{}：版心「{small}」",
                bench.key
            );
        }
    }
}

#[test]
fn title_and_name_lines_hug_their_glyphs_inside_the_left_ruling() {
    let layout = b4::layout(JUAN1);
    let mut lined = String::new();
    for page in &layout.pages {
        for s in page.strokes().filter(|s| s.color == Color::Vermilion) {
            let y = s.from.y.min(s.to.y) + 0.01;
            let g = body(page)
                .into_iter()
                .find(|g| {
                    let left = g.origin.x + FONT;
                    s.from.x > left
                        && s.from.x < left + INSET
                        && y >= g.origin.y
                        && y < g.origin.y + ROW
                })
                .unwrap_or_else(|| panic!("线段 {s:?} 没有贴着任何字"));
            let left = g.origin.x + FONT;
            for q in [s.from, s.to] {
                assert!(q.x - left > 0.05 * FONT, "不压字");
                assert!(left + INSET - q.x > 0.1 * FONT, "不压左界行");
            }
            let (y0, y1) = (s.from.y.min(s.to.y), s.from.y.max(s.to.y));
            for c in body(page) {
                if close(c.origin.x, g.origin.x) && y0 < c.origin.y + c.size && y1 > c.origin.y {
                    lined.push(c.ch);
                }
            }
        }
    }
    for name in [
        "智伯",
        "智宣子",
        "趙襄子",
        "韓康子",
        "魏桓子",
        "晉陽",
        "夏書",
        "周書",
        "段規",
        "任章",
    ] {
        assert!(name.chars().all(|c| lined.contains(c)), "{name}：{lined}");
    }
    for unmarked in ['初', '曰', '善', '矣'] {
        assert!(!lined.contains(unmarked), "「{unmarked}」不该有线");
    }
}

#[test]
fn source_map_points_back_to_the_exact_source_characters() {
    for bench in b4::ALL {
        let layout = b4::layout(bench);
        let source = b4::source(bench);
        let total: usize = layout.pages.iter().map(|p| body(p).len()).sum();
        assert_eq!(layout.source_map.len(), total);
        for (i, page) in layout.pages.iter().enumerate() {
            for g in body(page) {
                let spot = layout
                    .source_map
                    .iter()
                    .find(|s| {
                        s.page == i
                            && close(s.bounds.x, g.origin.x)
                            && close(s.bounds.y, g.origin.y)
                    })
                    .unwrap_or_else(|| panic!("{} 没有映射", g.ch));
                assert_eq!(&source[spot.span.start..spot.span.end], g.ch.to_string());
            }
        }
    }
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

fn stamp_rect(s: &Stamp) -> Rect {
    Rect {
        x: s.center.x - s.width / 2.0,
        y: s.center.y - s.height / 2.0,
        width: s.width,
        height: s.height,
    }
}

fn check_seals(bench: Bench, want: &[(usize, &str)]) {
    let layout = b4::layout(bench);
    let book = b4::book(bench);
    let stamps: Vec<(usize, &Stamp)> = layout
        .pages
        .iter()
        .enumerate()
        .flat_map(|(i, p)| p.stamps().map(move |s| (i, s)))
        .collect();
    let ids: Vec<(usize, &str)> = stamps.iter().map(|(i, s)| (*i, s.id.as_str())).collect();
    assert_eq!(ids, want);
    for (page, s) in stamps {
        assert!(s.width <= 0.92 * FONT && s.height <= 0.92 * FONT, "列宽内");
        let on_cell = (1..=18).any(|c| {
            (1..=21).any(|r| {
                let p = book.cell_center(c, r).unwrap();
                close(p.x, s.center.x) && close(p.y, s.center.y)
            })
        });
        assert!(on_cell, "{} 对齐字格", s.id);
        let r = stamp_rect(s);
        for g in body(&layout.pages[page]) {
            let gr = Rect {
                x: g.origin.x,
                y: g.origin.y,
                width: g.size,
                height: g.size,
            };
            assert!(!overlaps(r, gr), "{} 压到了「{}」", s.id, g.ch);
        }
        for m in layout.pages[page].marks() {
            let mr = Rect {
                x: m.center.x - m.radius,
                y: m.center.y - m.radius,
                width: 2.0 * m.radius,
                height: 2.0 * m.radius,
            };
            assert!(!overlaps(r, mr), "{} 压到了圈", s.id);
        }
        for l in layout.pages[page].strokes() {
            let vertical = close(l.from.x, l.to.x);
            if vertical && l.color == Color::Hairline {
                assert!(
                    (l.from.x - s.center.x).abs() > s.width / 2.0,
                    "{} 压到了界行",
                    s.id
                );
            }
        }
    }
}

#[test]
fn seals_sit_in_empty_cells_within_one_column() {
    check_seals(
        XU,
        &[(0, "luling"), (0, "chengzhai"), (1, "yang-wanli-yin")],
    );
    check_seals(
        JUAN1,
        &[(0, "jianan"), (0, "jizhong"), (1, "yuan-shu-zhi-yin")],
    );
}
