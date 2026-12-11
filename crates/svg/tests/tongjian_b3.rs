//! 阶段 B3：《通鑑紀事本末・敘》书名线 / 专名线与列格对齐印章——与 `samples/preview/tongjian-xu-b3-leaf*.svg`
//! 逐字一致，并钉住：书名号不占格、线在字左侧且不压左界行、`source_map` 指回原字、3 枚印在列宽内不压正文。

#[path = "../examples/support/tongjian_b3.rs"]
mod b3;

use guji_engine::{Color, DisplayList, Glyph, Rect, Stamp, Stroke};
use guji_svg::render_pages;

const PREVIEW_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples/preview");
/// 列距 1.55em：字格左缘到左界行中线 0.275em
const INSET: f32 = 0.275 * b3::FONT;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-2
}

fn body(page: &DisplayList) -> Vec<&Glyph> {
    page.glyphs().filter(|g| close(g.size, b3::FONT)).collect()
}

fn lines(page: &DisplayList) -> Vec<&Stroke> {
    page.strokes()
        .filter(|s| s.color == Color::Vermilion)
        .collect()
}

/// 线段所在字格（线在字格左缘外、左界行内）。
fn owner<'a>(page: &'a DisplayList, s: &Stroke) -> Option<&'a Glyph> {
    body(page).into_iter().find(|g| {
        let left = g.origin.x + b3::FONT;
        let y = s.from.y.min(s.to.y) + 0.01;
        s.from.x > left
            && s.from.x < left + INSET
            && y >= g.origin.y
            && y < g.origin.y + 1.10 * b3::FONT
    })
}

#[test]
fn preview_files_are_up_to_date() {
    let xu = render_pages(&b3::layout().pages, &b3::paper());
    for (name, want) in [
        ("tongjian-xu-b3-leaf1.svg", &xu[0]),
        ("tongjian-xu-b3-leaf2.svg", &xu[1]),
    ] {
        let file = std::fs::read_to_string(format!("{PREVIEW_DIR}/{name}")).unwrap_or_else(|_| {
            panic!("先跑 cargo run -p guji-svg --example tongjian_b3_svg：{name}")
        });
        assert!(&file == want, "{name} 过期了：重跑示例生成");
    }
}

#[test]
fn every_title_and_name_line_hugs_its_glyphs_inside_the_left_ruling() {
    let layout = b3::layout();
    let mut lined = String::new();
    for page in &layout.pages {
        let strokes = lines(page);
        assert!(!strokes.is_empty());
        for s in strokes {
            let g = owner(page, s).unwrap_or_else(|| panic!("线段 {s:?} 没有贴着任何字"));
            let left = g.origin.x + b3::FONT;
            for q in [s.from, s.to] {
                assert!(q.x - left > 0.05 * b3::FONT, "不压字");
                assert!(left + INSET - q.x > 0.1 * b3::FONT, "不压左界行");
            }
            for c in body(page) {
                let left_c = c.origin.x + b3::FONT;
                let (y0, y1) = (s.from.y.min(s.to.y), s.from.y.max(s.to.y));
                if close(left_c, left) && y0 < c.origin.y + c.size && y1 > c.origin.y {
                    lined.push(c.ch);
                }
            }
        }
    }
    for name in [
        "通鑑",
        "子袁子",
        "嚴陵",
        "臨漳",
        "周秦",
        "安史",
        "林甫",
        "令孜",
        "廬陵楊萬里",
    ] {
        assert!(
            name.chars().all(|c| lined.contains(c)),
            "{name} 应画线：{lined}"
        );
    }
    for unmarked in ['初', '予', '書', '之', '敘'] {
        assert!(!lined.contains(unmarked), "「{unmarked}」不该有线");
    }
    let text: String = layout
        .pages
        .iter()
        .flat_map(|p| body(p))
        .map(|g| g.ch)
        .collect();
    assert!(
        !text.contains(['《', '》', '︽', '︾', '_']),
        "书名号 / 专名号不占格"
    );
}

#[test]
fn book_titles_are_wavy_and_proper_names_are_straight() {
    let page = &b3::layout().pages[0];
    let (mut wavy, mut straight) = (0, 0);
    for s in lines(page) {
        match owner(page, s).map(|g| g.ch) {
            Some('通' | '鑑') => {
                wavy += 1;
                assert!((s.to.y - s.from.y) < 0.1 * b3::FONT, "波浪线由短段组成");
            }
            Some(_) => {
                straight += 1;
                assert!(close(s.from.x, s.to.x), "专名线是直线");
            }
            None => unreachable!(),
        }
    }
    assert!(
        wavy > 20 && straight >= 6,
        "wavy {wavy}, straight {straight}"
    );
}

#[test]
fn source_map_points_back_to_the_exact_source_characters() {
    let layout = b3::layout();
    let source = b3::source();
    assert_eq!(
        layout.source_map.len(),
        body(&layout.pages[0]).len() + body(&layout.pages[1]).len()
    );
    for (i, page) in layout.pages.iter().enumerate() {
        for g in body(page) {
            let spot = layout
                .source_map
                .iter()
                .find(|s| {
                    s.page == i && close(s.bounds.x, g.origin.x) && close(s.bounds.y, g.origin.y)
                })
                .unwrap_or_else(|| panic!("{} 没有映射", g.ch));
            assert_eq!(&source[spot.span.start..spot.span.end], g.ch.to_string());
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

#[test]
fn three_seals_sit_in_empty_cells_within_one_column() {
    let layout = b3::layout();
    let stamps: Vec<(usize, &Stamp)> = layout
        .pages
        .iter()
        .enumerate()
        .flat_map(|(i, p)| p.stamps().map(move |s| (i, s)))
        .collect();
    let ids: Vec<(usize, &str)> = stamps.iter().map(|(i, s)| (*i, s.id.as_str())).collect();
    assert_eq!(
        ids,
        [(0, "luling"), (0, "chengzhai"), (1, "yang-wanli-yin")]
    );
    let book = b3::book();
    for (page, s) in stamps {
        let r = stamp_rect(s);
        assert!(s.width <= 0.92 * b3::FONT && s.height <= 0.92 * b3::FONT);
        // 落在某个字格中心，四周离左右界行都有净空
        let cell = (1..=18)
            .flat_map(|c| (1..=21).map(move |r| (c, r)))
            .find(|&(c, r)| {
                let p = book.cell_center(c, r).unwrap();
                close(p.x, s.center.x) && close(p.y, s.center.y)
            })
            .unwrap_or_else(|| panic!("{} 没对齐字格", s.id));
        assert!(
            (s.width / 2.0) + INSET * 0.5 < (b3::FONT / 2.0) + INSET,
            "{cell:?}"
        );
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
            assert!(!overlaps(r, mr), "{} 压到了句读圈", s.id);
        }
    }
}
