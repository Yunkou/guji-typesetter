//! 阶段 C1：《心經》雅墨刻本与精修批校本 / 白文本，与 `samples/preview/xinjing-{keben,,baiwen}-leaf-1.svg`
//! 逐字一致，并钉住版面体例：极浅米宣纸楷体、清瘦墨框 + 发丝界行、三段式版心与扁平墨黑鱼尾、
//! 空心细朱圈、卷首题低两格、末列落款、列宽内小印不压字不压圈不压界行，以及批校本一项批注都不少。

#[path = "../examples/support/xinjing_c1.rs"]
mod c1;

use c1::{FONT, Preset};
use guji_engine::{Class, Color, DisplayList, Glyph, Rect, RevisionView, Stamp, parse, punct};
use guji_svg::render_pages;

const PREVIEW_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples/preview");
const ROW: f32 = 1.10 * FONT;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-2
}

fn body(page: &DisplayList) -> Vec<&Glyph> {
    page.glyphs().filter(|g| close(g.size, FONT)).collect()
}

fn column(page: &DisplayList, x: f32) -> String {
    body(page)
        .into_iter()
        .filter(|g| close(g.origin.x, x))
        .map(|g| g.ch)
        .collect()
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

fn page_text(preset: Preset) -> String {
    c1::layout(preset).pages.iter().map(|p| p.text()).collect()
}

#[test]
fn preview_files_are_up_to_date() {
    for preset in Preset::ALL {
        let layout = c1::layout(preset);
        let leaves = render_pages(&layout.pages, &c1::paper(preset));
        assert_eq!(leaves.len(), 1, "{preset:?} 一叶收全经");
        for (i, want) in leaves.iter().enumerate() {
            let name = c1::file_name(preset, i);
            let file =
                std::fs::read_to_string(format!("{PREVIEW_DIR}/{name}")).unwrap_or_else(|_| {
                    panic!("先跑 cargo run -p guji-svg --example xinjing_svg：{name}")
                });
            assert!(&file == want, "{name} 过期了：重跑示例生成");
        }
    }
}

#[test]
fn every_character_is_set_on_a_single_leaf_with_no_tail_of_one_or_two_characters() {
    let doc = parse(&c1::source()).unwrap();
    let canon: String = doc
        .body_text(RevisionView::Revised)
        .chars()
        .filter(|c| punct::classify(*c) == Class::Text)
        .collect();
    for preset in [Preset::Keben, Preset::Baiwen] {
        let layout = c1::layout(preset);
        assert_eq!(layout.pages.len(), 1);
        let text: String = body(&layout.pages[0]).iter().map(|g| g.ch).collect();
        assert!(text.starts_with("般若波羅蜜多心經觀自在菩薩"), "{preset:?}");
        assert!(text.contains(&canon), "{preset:?} 正文缺字");
        assert!(text.ends_with("歲在丙午冬月謄錄樣本敬書"), "{preset:?}");
    }
    // 最后一列（落款）与尾列之前的各列都是整列的字，没有孤零零的一两字
    let layout = c1::layout(Preset::Keben);
    let page = &layout.pages[0];
    let last_body = column(page, leftmost(page));
    assert_eq!(last_body, "歲在丙午冬月謄錄樣本敬書");
}

#[test]
fn ruling_is_a_slim_ink_frame_over_hairline_columns_on_xuan_paper() {
    for preset in Preset::ALL {
        let layout = c1::layout(preset);
        let page = &layout.pages[0];
        // 外框、版心边线与鱼尾都是墨色实体；界行发丝淡灰；没有深绛、没有朱丝栏
        assert!(
            page.polygons()
                .filter(|p| p.fill != Some(Color::Vermilion)) // 批校本的朱色校改标记
                .all(|p| p.fill == Some(Color::Ink))
        );
        assert!(page.strokes().any(|s| s.color == Color::Hairline));
        assert!(page.strokes().all(|s| s.color != Color::Crimson));
        let svg = &render_pages(&layout.pages, &c1::paper(preset))[0];
        assert!(svg.contains(r##"fill="#faf6ee""##), "{preset:?} 极浅米宣纸");
        assert!(svg.contains("Kaiti TC"), "{preset:?} 楷体链");
        assert!(!svg.contains("#8f252c"), "{preset:?} 没有深绛框");
    }
}

#[test]
fn banxin_is_three_section_with_flat_ink_fishtails_title_and_leaf_number() {
    let layout = c1::layout(Preset::Keben);
    let page = &layout.pages[0];
    assert_eq!(page.polygons().count(), 2, "上下各一只扁平鱼尾");
    let sized = |size: f32| -> String {
        page.glyphs()
            .filter(|g| close(g.size, size))
            .map(|g| g.ch)
            .collect()
    };
    assert_eq!(sized(0.6 * 1.4 * FONT), "心經", "中段题「心經」");
    assert_eq!(sized(0.5 * 1.4 * FONT), "一", "下段小号叶码「一」");
}

#[test]
fn judou_are_thin_hollow_vermilion_rings_and_baiwen_has_none() {
    let layout = c1::layout(Preset::Keben);
    let marks: Vec<_> = layout.pages[0].marks().collect();
    assert!(marks.len() > 40);
    assert!(
        marks
            .iter()
            .all(|m| !m.filled && m.color == Color::Vermilion)
    );
    assert!(marks.iter().all(|m| m.stroke_width.is_some()));
    assert_eq!(c1::layout(Preset::Baiwen).pages[0].marks().count(), 0);
}

#[test]
fn heading_is_two_cells_low_and_colophon_fills_the_leftmost_column() {
    let layout = c1::layout(Preset::Keben);
    let page = &layout.pages[0];
    let title = body(page).into_iter().find(|g| g.ch == '般').unwrap();
    assert!(close(title.origin.x, rightmost(page)), "卷首题在首列");
    assert!(close(title.origin.y - top(page), 2.0 * ROW), "低两格");
    assert_eq!(column(page, title.origin.x), "般若波羅蜜多心經");
    let colophon = body(page)
        .into_iter()
        .find(|g| close(g.origin.x, leftmost(page)))
        .unwrap();
    assert!(
        close(colophon.origin.y - top(page), 5.0 * ROW),
        "落款低五格"
    );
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

fn check_seals(preset: Preset, want: &[&str]) {
    let layout = c1::layout(preset);
    let book = c1::book();
    let page = &layout.pages[0];
    let ids: Vec<&str> = page.stamps().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, want, "{preset:?}");
    for s in page.stamps() {
        assert!(s.width <= 0.92 * FONT && s.height <= 0.92 * FONT, "列宽内");
        let on_cell = (1..=18).any(|c| {
            (1..=20).any(|r| {
                let p = book.cell_center(c, r).unwrap();
                close(p.x, s.center.x) && close(p.y, s.center.y)
            })
        });
        assert!(on_cell, "{} 对齐字格", s.id);
        let r = stamp_rect(s);
        for g in page.glyphs() {
            let gr = Rect {
                x: g.origin.x,
                y: g.origin.y,
                width: g.size,
                height: g.size,
            };
            assert!(!overlaps(r, gr), "{preset:?} {} 压到了「{}」", s.id, g.ch);
        }
        for m in page.marks() {
            let mr = Rect {
                x: m.center.x - m.radius,
                y: m.center.y - m.radius,
                width: 2.0 * m.radius,
                height: 2.0 * m.radius,
            };
            assert!(!overlaps(r, mr), "{preset:?} {} 压到了圈", s.id);
        }
        for l in page.strokes() {
            if close(l.from.x, l.to.x) && l.color == Color::Hairline {
                assert!(
                    (l.from.x - s.center.x).abs() > s.width / 2.0,
                    "{preset:?} {} 压到了界行",
                    s.id
                );
            }
        }
    }
}

#[test]
fn seals_sit_in_empty_cells_within_one_column() {
    check_seals(Preset::Keben, &["yinshou", "yajiao", "luokuan"]);
    check_seals(Preset::Annotated, &["yinshou", "yajiao", "luokuan"]);
    check_seals(Preset::Baiwen, &["yajiao"]);
}

#[test]
fn keben_and_baiwen_draw_no_notes_but_annotated_keeps_every_one() {
    let keben = page_text(Preset::Keben);
    let baiwen = page_text(Preset::Baiwen);
    let annotated = page_text(Preset::Annotated);
    for note in ["此四句為全經總綱", "空有不二", "皆無自性之相"] {
        assert!(!keben.contains(note), "刻本不画批注：{note}");
        assert!(!baiwen.contains(note), "白文本不画批注：{note}");
        assert!(annotated.contains(note), "批校本保留批注：{note}");
    }
    // 夹注三条在刻本里仍是小字；批校本另显校改原字与改字
    assert!(keben.contains("即觀世音菩薩") && keben.contains("唐三藏法師玄奘譯"));
    assert!(
        annotated.contains('挂') && annotated.contains('罣'),
        "改字显痕"
    );
    assert!(
        annotated.contains('帝') && annotated.contains('諦'),
        "改字显痕"
    );
    // 批校本的批注字数：眉 8 + 侧 9 + 脚 11，加上两处改字的原字旁注
    let count = |p: Preset| -> usize { c1::layout(p).pages[0].glyphs().count() };
    assert!(count(Preset::Annotated) > count(Preset::Keben) + 28 - 1);
}
