//! `samples/xinjing.txt` 是源文本契约的黄金样例：解析必须成功，
//! 正文必须是完整的玄奘译《心经》，且五类标记都要出现。

use guji_engine::{Block, Class, Inline, NoteKind, RevisionView, parse, punct::classify};

const SAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples/xinjing.txt");

const CANON: &str = "觀自在菩薩，行深般若波羅蜜多時，照見五蘊皆空，度一切苦厄。\
舍利子，色不異空，空不異色；色即是空，空即是色。受想行識，亦復如是。\
舍利子，是諸法空相，不生不滅，不垢不淨，不增不減。\
是故空中無色，無受想行識；無眼耳鼻舌身意，無色聲香味觸法；無眼界，乃至無意識界；無無明，亦無無明盡，乃至無老死，亦無老死盡；無苦集滅道；無智亦無得。\
以無所得故，菩提薩埵，依般若波羅蜜多故，心無罣礙；無罣礙故，無有恐怖，遠離顛倒夢想，究竟涅槃。\
三世諸佛，依般若波羅蜜多故，得阿耨多羅三藐三菩提。故知般若波羅蜜多，是大神咒，是大明咒，是無上咒，是無等等咒，能除一切苦，真實不虛。\
故說般若波羅蜜多咒，即說咒曰：「揭諦揭諦，波羅揭諦，波羅僧揭諦，菩提薩婆訶。」";

fn doc() -> guji_engine::Document {
    parse(&std::fs::read_to_string(SAMPLE).unwrap()).unwrap()
}

#[test]
fn revised_body_is_the_complete_heart_sutra() {
    assert_eq!(doc().body_text(RevisionView::Revised), CANON);
}

#[test]
fn the_sutra_has_the_expected_number_of_characters() {
    let n = CANON
        .chars()
        .filter(|c| classify(*c) == Class::Text)
        .count();
    // 《心经》正文（不计标点）260 字，这里钉死，样例被误改会立刻失败
    assert_eq!(n, 260, "正文字数变了：{n}");
}

#[test]
fn original_view_keeps_the_base_text_readings() {
    let original = doc().body_text(RevisionView::Original);
    assert!(
        original.contains("照見五蘊皆空，一切苦厄"),
        "增补的「度」在底本里不存在"
    );
    assert!(original.contains("心無挂礙"));
    assert!(original.contains("「揭帝揭帝，"));
    assert_ne!(original, CANON);
}

#[test]
fn every_marker_kind_is_demonstrated() {
    let doc = doc();
    assert_eq!(doc.blocks[0], Block::Heading("般若波羅蜜多心經".to_owned()));
    assert!(matches!(doc.blocks.last(), Some(Block::Colophon(_))));

    let inlines: Vec<_> = doc.inlines().collect();
    let has = |f: &dyn Fn(&Inline) -> bool| inlines.iter().any(|i| f(i));
    assert!(has(&|i| matches!(i, Inline::Jiazhu(_))));
    assert!(has(&|i| matches!(i, Inline::Revision { .. })));
    assert!(has(&|i| matches!(
        i,
        Inline::Note {
            kind: NoteKind::Side,
            ..
        }
    )));
    assert!(has(&|i| matches!(
        i,
        Inline::Note {
            kind: NoteKind::Head,
            ..
        }
    )));
    assert!(has(&|i| matches!(
        i,
        Inline::Note {
            kind: NoteKind::Foot,
            ..
        }
    )));
    assert!(has(
        &|i| matches!(i, Inline::Anchor(name) if name == "落款")
    ));
    // 增补型校改
    assert!(has(
        &|i| matches!(i, Inline::Revision { original, .. } if original.is_empty())
    ));
}

#[test]
fn sidecar_references_the_anchor_the_source_defines() {
    let sidecar =
        std::fs::read_to_string(SAMPLE.replace("xinjing.txt", "xinjing.tenglu.json")).unwrap();
    // C1 起样例章都是列格对齐小印；落款锚点留给语义锚点章与批注定位，源文本仍要定义它
    assert!(
        std::fs::read_to_string(SAMPLE)
            .unwrap()
            .contains("{锚:落款}")
    );
    assert_eq!(sidecar.matches(r#""type": "cell""#).count(), 3);
    assert!(sidecar.contains(r#""source": "xinjing.txt""#));
}

// —— 阶段 2：整书排版 ——

use guji_engine::{BanxinSpec, BookSpec, LayoutOptions, PageSpec, PunctMode, RevisionMode};

fn book() -> BookSpec {
    BookSpec::new(PageSpec::new(8, 16, 30.0).with_column_pitch_em(1.35))
        .spread(BanxinSpec::new(48.0, "心經"))
}

fn body_chars(pages: &[guji_engine::DisplayList]) -> String {
    pages
        .iter()
        .flat_map(|p| p.glyphs().filter(|g| g.size == 30.0).map(|g| g.ch))
        .collect()
}

#[test]
fn clean_judou_document_keeps_every_body_character() {
    let opts = LayoutOptions::new(PunctMode::Judou).run_on();
    let pages = book().layout_document(&doc(), &opts);
    let text = body_chars(&pages);
    let body: String = CANON
        .chars()
        .filter(|c| classify(*c) == Class::Text)
        .collect();
    // 卷首题 + 正文 + 落款
    assert!(text.starts_with("般若波羅蜜多心經觀自在菩薩"));
    assert!(text.contains(&body), "正文缺字");
    assert!(text.ends_with("歲在丙午冬月謄錄樣本敬書"));
}

#[test]
fn annotated_document_shows_base_readings_and_no_overlapping_marks() {
    let opts = LayoutOptions::new(PunctMode::Judou)
        .with_revision(RevisionMode::Annotated)
        .run_on();
    let pages = book().layout_document(&doc(), &opts);
    let text = body_chars(&pages);
    assert!(text.contains("心無挂礙") && text.contains("揭帝揭帝"));
    assert!(text.contains("皆空一切苦厄"), "增补字不占正文格");
    for page in &pages {
        let marks: Vec<_> = page.marks().collect();
        for (i, a) in marks.iter().enumerate() {
            for b in &marks[i + 1..] {
                assert!(a.center != b.center, "两个标记重叠于 {:?}", a.center);
            }
        }
    }
}

// —— 阶段 3：侧批、眉批、脚注 ——

use guji_engine::{Color, NoteOptions};

/// 侧车 margins_mm 天头 32、地脚 24，字号 7.5mm。
fn annotated_with_notes() -> LayoutOptions {
    LayoutOptions::new(PunctMode::Judou)
        .with_revision(RevisionMode::Annotated)
        .with_notes(NoteOptions::all().with_rooms(32.0 / 7.5, 24.0 / 7.5))
        .run_on()
}

#[test]
fn every_note_in_the_sample_is_drawn_in_its_own_area() {
    let book = book();
    let (_, page_h) = book.page_size();
    let pages = book.layout_document(&doc(), &annotated_with_notes());
    let (head_room, foot_room) = (32.0 * 4.0, 24.0 * 4.0);
    let mut head = String::new();
    let mut foot = String::new();
    let mut side = String::new();
    for page in &pages {
        for g in page.glyphs() {
            if g.origin.y < 0.0 {
                assert_eq!(g.color, Color::Vermilion);
                assert!(
                    g.origin.y >= -head_room && g.origin.y + g.size <= 0.0,
                    "眉批越界"
                );
                head.push(g.ch);
            } else if g.origin.y > page_h {
                assert_eq!(g.color, Color::Ink);
                assert!(g.origin.y + g.size <= page_h + foot_room, "脚注出纸");
                foot.push(g.ch);
            } else if g.color == Color::Vermilion && (g.size - 13.5).abs() < 1e-3 {
                side.push(g.ch);
            }
        }
    }
    assert_eq!(head, "此四句為全經總綱");
    assert_eq!(foot, "空相謂諸法皆無自性之相");
    assert!(side.contains("空有不二即此句之意"), "侧批：{side}");
}

#[test]
fn notes_switch_off_cleanly() {
    let opts = LayoutOptions::new(PunctMode::Judou)
        .with_revision(RevisionMode::Annotated)
        .run_on();
    let plain = book().layout_document(&doc(), &opts);
    let (_, page_h) = book().page_size();
    for page in &plain {
        assert!(
            page.glyphs()
                .all(|g| g.origin.y >= 0.0 && g.origin.y <= page_h)
        );
    }
    let with = book().layout_document(&doc(), &annotated_with_notes());
    let count = |pages: &[guji_engine::DisplayList]| -> usize {
        pages.iter().map(|p| p.glyphs().count()).sum()
    };
    // 批注字数：眉 8 + 侧 9 + 脚 11
    assert_eq!(count(&with) - count(&plain), 28);
}

// —— 阶段 4：印章 ——

use guji_engine::{StampAnchor, StampBlend, StampSpec};

fn sample_stamps() -> Vec<StampSpec> {
    vec![
        StampSpec {
            id: "yinshou".into(),
            asset: "stamps/yinshou.svg".into(),
            width_em: 2.2,
            height_em: 2.2,
            rotation_deg: -2.0,
            opacity: 0.9,
            color: Color::Vermilion,
            blend: StampBlend::Multiply,
            z: 10,
            anchor: StampAnchor::Page {
                page: 1,
                x: 0.06,
                y: 0.04,
            },
            visible_in: vec!["annotated".into()],
        },
        StampSpec {
            id: "yajiao".into(),
            asset: "stamps/yajiao.svg".into(),
            width_em: 1.8,
            height_em: 1.8,
            rotation_deg: 3.0,
            opacity: 0.85,
            color: Color::Vermilion,
            blend: StampBlend::Multiply,
            z: 10,
            anchor: StampAnchor::Page {
                page: 1,
                x: 0.94,
                y: 0.96,
            },
            visible_in: vec!["annotated".into(), "baiwen".into()],
        },
        StampSpec {
            id: "luokuan".into(),
            asset: "stamps/luokuan.svg".into(),
            width_em: 1.6,
            height_em: 1.6,
            rotation_deg: -1.5,
            opacity: 0.9,
            color: Color::Vermilion,
            blend: StampBlend::Multiply,
            z: 11,
            anchor: StampAnchor::Semantic {
                name: "落款".into(),
                dx_em: -1.0,
                dy_em: 1.5,
            },
            visible_in: vec!["annotated".into()],
        },
    ]
}

#[test]
fn annotated_preset_gets_three_stamps_on_the_right_leaves() {
    let book = book();
    let mut layout = book.place_document(
        &doc(),
        &LayoutOptions::new(PunctMode::Judou)
            .with_revision(RevisionMode::Annotated)
            .run_on(),
    );
    book.place_overlays(&mut layout, &sample_stamps(), Some("annotated"))
        .unwrap();
    let (w, h) = book.page_size();
    let leaf1: Vec<_> = layout.pages[0].stamps().map(|s| s.id.as_str()).collect();
    assert_eq!(leaf1, vec!["yinshou", "yajiao"]);
    let yin = layout.pages[0]
        .stamps()
        .find(|s| s.id == "yinshou")
        .unwrap();
    assert!((yin.center.x - 0.06 * w).abs() < 1e-3);
    assert!((yin.center.y - 0.04 * h).abs() < 1e-3);
    let spot = layout.anchors.iter().find(|a| a.name == "落款").unwrap();
    let luo = layout.pages[spot.page]
        .stamps()
        .find(|s| s.id == "luokuan")
        .expect("落款章应落在锚点所在叶");
    assert!((luo.center.x - (spot.at.x - 30.0)).abs() < 1e-3);
    assert!((luo.center.y - (spot.at.y + 45.0)).abs() < 1e-3);
    // 全书三枚，一枚不少
    let total: usize = layout.pages.iter().map(|p| p.stamps().count()).sum();
    assert_eq!(total, 3);
}

#[test]
fn modern_preset_gets_no_stamps() {
    let book = book();
    let mut layout = book.place_document(
        &doc(),
        &LayoutOptions::new(PunctMode::Normal)
            .with_revision(RevisionMode::Clean)
            .run_on(),
    );
    // 与侧车 presets.modern.show.overlays = false 一致：调用方不 place；
    // 即便误传 stamps，用 modern 过滤也只剩 visible_in 含 modern 的（样例里没有）
    book.place_overlays(&mut layout, &sample_stamps(), Some("modern"))
        .unwrap();
    assert_eq!(
        layout
            .pages
            .iter()
            .map(|p| p.stamps().count())
            .sum::<usize>(),
        0
    );
}
