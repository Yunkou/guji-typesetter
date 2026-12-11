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
    assert!(sidecar.contains(r#""anchor": "落款""#));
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
