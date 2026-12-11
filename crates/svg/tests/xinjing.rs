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

// —— 阶段 3：侧批、眉批、脚注 ——

use guji_engine::NoteOptions;

fn noted_svgs(options: LayoutOptions) -> Vec<String> {
    let notes = NoteOptions::all().with_rooms(32.0 / 7.5, 24.0 / 7.5);
    let pages = book().layout_document(&doc(), &options.with_notes(notes));
    render_pages(
        &pages,
        &SvgOptions::new(0.0, 0.0).with_margins(Margins {
            top: 32.0 * 4.0,
            bottom: 24.0 * 4.0,
            left: 56.0,
            right: 56.0,
        }),
    )
}

fn texts(svg: &str) -> Vec<(f32, f32, f32, char)> {
    svg.lines()
        .filter(|l| l.trim_start().starts_with("<text "))
        .map(|l| {
            let attr = |name: &str| -> f32 {
                let start = l.find(&format!(r#" {name}=""#)).unwrap() + name.len() + 3;
                l[start..].split('"').next().unwrap().parse().unwrap()
            };
            let ch = l.rsplit("</text>").nth(1).unwrap().chars().last().unwrap();
            (attr("x"), attr("y"), attr("font-size"), ch)
        })
        .collect()
}

#[test]
fn annotated_svg_draws_side_head_and_foot_notes_on_the_paper() {
    let options = LayoutOptions::new(PunctMode::Judou)
        .with_revision(RevisionMode::Annotated)
        .run_on();
    let svgs = noted_svgs(options);
    let all = svgs.concat();
    // 眉批 0.5em = 15 朱色，侧批 0.45em = 13.5 朱色，脚注 0.6em = 18 墨色
    for ch in "此四句為全經總綱".chars() {
        assert!(
            all.contains(&format!(r##"font-size="15" fill="#c0392b">{ch}</text>"##)),
            "眉批缺 {ch}"
        );
    }
    for ch in "空有不二即此句之意".chars() {
        assert!(
            all.contains(&format!(r##"font-size="13.5" fill="#c0392b">{ch}</text>"##)),
            "侧批缺 {ch}"
        );
    }
    for ch in "空相謂諸法皆無自性之相".chars() {
        assert!(
            all.contains(&format!(r#"font-size="18">{ch}</text>"#)),
            "脚注缺 {ch}"
        );
    }
    for svg in &svgs {
        let height: f32 = svg
            .split(r#"height=""#)
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap()
            .parse()
            .unwrap();
        for (_, y, size, ch) in texts(svg) {
            assert!(y - size >= 0.0 && y <= height, "{ch} 出了纸边：{y}");
        }
    }
}

#[test]
fn modern_svg_keeps_only_the_footnote() {
    let notes_off = NoteOptions::all()
        .with_rooms(32.0 / 7.5, 24.0 / 7.5)
        .show(false, false, true);
    let pages = book().layout_document(
        &doc(),
        &LayoutOptions::new(PunctMode::Normal)
            .with_notes(notes_off)
            .run_on(),
    );
    let all = render_pages(
        &pages,
        &SvgOptions::new(0.0, 0.0).with_margins(Margins::uniform(128.0)),
    )
    .concat();
    assert!(!all.contains(r#"font-size="15""#), "现代本不画眉批");
    assert!(!all.contains(">此</text>"));
    assert!(
        all.contains(r#"font-size="18">謂</text>"#),
        "现代本保留脚注"
    );
}

/// 现代整理本：无版框、无界行、无版心，单页连续 16 列 × 16 字。
fn modern_book() -> BookSpec {
    use guji_engine::{FrameStyle, RulingKind, RulingSpec};
    BookSpec::new(PageSpec::new(16, 16, 30.0).with_column_pitch_em(1.35)).with_ruling(
        RulingSpec::wusi(30.0)
            .with_kind(RulingKind::None)
            .with_frame(FrameStyle::None),
    )
}

#[test]
fn modern_leaf_svg_is_bare_but_keeps_body_jiazhu_and_footnote() {
    let notes = NoteOptions::all()
        .with_rooms(32.0 / 7.5, 24.0 / 7.5)
        .show(false, false, true);
    let pages = modern_book().layout_document(
        &doc(),
        &LayoutOptions::new(PunctMode::Normal)
            .with_notes(notes)
            .run_on(),
    );
    assert_eq!(pages.len(), 2, "与筒子页同容量：仍是两叶");
    let svgs = render_pages(
        &pages,
        &SvgOptions::new(0.0, 0.0).with_margins(Margins {
            top: 128.0,
            bottom: 96.0,
            left: 56.0,
            right: 56.0,
        }),
    );
    for svg in &svgs {
        assert!(!svg.contains("<line"), "无版框、无界行");
        assert!(!svg.contains("<polygon"), "无鱼尾");
        assert!(!svg.contains("data-stamp="));
    }
    let all = svgs.concat();
    assert!(all.contains(">觀</text>") && all.contains(">波</text>"));
    assert!(all.contains(r#"font-size="13.8">"#), "双行夹注 0.46em");
    assert!(all.contains(r#"font-size="18">謂</text>"#), "地脚脚注");
    // 正文一字不丢
    let body: usize = pages
        .iter()
        .map(|p| p.glyphs().filter(|g| g.size == 30.0).count())
        .sum();
    assert!(body >= 250, "{body}");
    // 页宽：16 列 × 1.35em，没有版框也没有版心
    assert_eq!(
        pages[0].size,
        Some((16.0 * 1.35 * 30.0, 16.0 * 30.0 + 2.0 * 7.5))
    );
    // 脚注留在地脚、字都在页宽之内
    for page in &pages {
        let (w, h) = page.size.unwrap();
        for g in page.glyphs() {
            assert!(
                g.origin.x >= -1e-3 && g.origin.x + g.size <= w + 1e-3,
                "{}",
                g.ch
            );
            assert!(g.origin.y + g.size <= h + 96.0 + 1e-3, "{}", g.ch);
        }
    }
}

// —— 阶段 4：印章 ——

use guji_svg::parse_overlays;
use std::collections::BTreeMap;

fn stamp_assets() -> BTreeMap<String, String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    [
        "stamps/yinshou.svg",
        "stamps/yajiao.svg",
        "stamps/luokuan.svg",
    ]
    .into_iter()
    .map(|p| (p.to_owned(), std::fs::read_to_string(root.join(p)).unwrap()))
    .collect()
}

fn paper_with_stamps() -> SvgOptions {
    SvgOptions::new(0.0, 0.0)
        .with_margins(Margins {
            top: 32.0 * 4.0,
            bottom: 24.0 * 4.0,
            left: 14.0 * 4.0,
            right: 14.0 * 4.0,
        })
        .with_stamp_assets(stamp_assets())
}

#[test]
fn sidecar_overlays_match_the_golden_sample() {
    let json = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/xinjing.tenglu.json"),
    )
    .unwrap();
    let stamps = parse_overlays(&json).unwrap();
    assert_eq!(
        stamps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec!["yinshou", "yajiao", "luokuan"]
    );
}

#[test]
fn annotated_svg_embeds_all_three_stamps() {
    let notes = NoteOptions::all().with_rooms(32.0 / 7.5, 24.0 / 7.5);
    let options = LayoutOptions::new(PunctMode::Judou)
        .with_revision(RevisionMode::Annotated)
        .with_notes(notes)
        .run_on();
    let json = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/xinjing.tenglu.json"),
    )
    .unwrap();
    let stamps = parse_overlays(&json).unwrap();
    let mut layout = book().place_document(&doc(), &options);
    book()
        .place_overlays(&mut layout, &stamps, Some("annotated"))
        .unwrap();
    let svgs = render_pages(&layout.pages, &paper_with_stamps());
    let all = svgs.concat();
    for id in ["yinshou", "yajiao", "luokuan"] {
        assert!(
            all.contains(&format!(r#"data-stamp="{id}""#)),
            "缺印章 {id}"
        );
    }
    // 素材正文嵌进去了
    assert!(all.contains(">般</text>") || all.contains("般</text>"));
    assert!(all.contains("mix-blend-mode:multiply"));
    // 落款章跟锚点走：应在锚点所在叶
    let spot = layout.anchors.iter().find(|a| a.name == "落款").unwrap();
    assert!(
        svgs[spot.page].contains(r#"data-stamp="luokuan""#),
        "落款章应在第 {} 叶",
        spot.page + 1
    );
}

#[test]
fn modern_svg_has_no_stamps() {
    let notes = NoteOptions::all()
        .with_rooms(32.0 / 7.5, 24.0 / 7.5)
        .show(false, false, true);
    let pages = book().layout_document(
        &doc(),
        &LayoutOptions::new(PunctMode::Normal)
            .with_notes(notes)
            .run_on(),
    );
    let all = render_pages(&pages, &paper_with_stamps()).concat();
    assert!(!all.contains("data-stamp="), "现代本不盖章");
}
