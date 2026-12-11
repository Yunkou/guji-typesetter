//! 阶段 C1《心經》雅墨刻本的参数：示例 `xinjing_svg` 与测试 `tests/xinjing_c1.rs` 共用，
//! 保证 `samples/preview/xinjing-{keben,leaf,baiwen-leaf}-*.svg` 就是测试里排出来的那几份。
//!
//! 雅墨刻本 = B1–B4 的刻本美学换一副笔墨：9 列 × 20 字一叶收全经、列距 1.55em、行距 1.10em，
//! **清瘦雅墨单框 + 发丝淡灰界行**（[`RulingSpec::wusi_fine`]）、极浅米宣纸（`#faf6ee`）楷体、
//! 三段式版心 + 扁平墨黑鱼尾、空心细朱圈、卷首题低两格、卷尾落款在最左列、列宽内小印。
//! 批校本、影刻白文本沿用同一行款与版式，只多出侧批 / 眉批 / 脚注（批校本）或去掉句读（白文本）。
//!
//! 桌面端（`app/src/model.rs`）用的是同一组参数，由 app 的单元测试逐字节对照这些 SVG。

#![allow(dead_code)]

use guji_engine::{
    BanxinSpec, BookSpec, Color, DocumentLayout, JudouStyle, LayoutOptions, NoteOptions, PageSpec,
    PunctMode, RevisionMode, RulingSpec, StampSpec, parse_with_spans,
};
use guji_svg::{Margins, SvgOptions, parse_overlays};
use std::collections::BTreeMap;

/// 字号（引擎单位），1mm = 4 单位。
pub const FONT: f32 = 30.0;
pub const MM: f32 = FONT / 7.5;
pub const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples");
pub const TITLE: &str = "心經";

/// 三个版式预设（现代整理本无框无版心，不在此列）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// 雅墨刻本：句读细朱圈、净本（取改后读法）、只留夹注，无批注。
    Keben,
    /// 古籍批校本：同一版式，另有校改显痕、朱色侧批 / 眉批与墨色脚注。
    Annotated,
    /// 影刻白文本：无标点、净本、不画批注。
    Baiwen,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Keben, Preset::Annotated, Preset::Baiwen];

    /// 侧车 `presets` 的键，也是印章 `visible_in` 的名字。
    pub fn key(self) -> &'static str {
        match self {
            Preset::Keben => "keben",
            Preset::Annotated => "annotated",
            Preset::Baiwen => "baiwen",
        }
    }

    /// 预览文件名前缀（`xinjing-keben-leaf-1.svg` / `xinjing-leaf-1.svg` / `xinjing-baiwen-leaf-1.svg`）。
    pub fn file_prefix(self) -> &'static str {
        match self {
            Preset::Keben => "xinjing-keben-leaf",
            Preset::Annotated => "xinjing-leaf",
            Preset::Baiwen => "xinjing-baiwen-leaf",
        }
    }
}

/// 三个预设共用的版式：每半叶 9 列 × 20 字，一叶（两个半叶）收下整部经文。
pub fn book() -> BookSpec {
    let grid = PageSpec::new(9, 20, FONT)
        .with_column_pitch_em(1.55)
        .with_row_pitch_em(1.10);
    BookSpec::new(grid)
        .with_ruling(RulingSpec::wusi_fine(FONT))
        .with_padding(0.3 * FONT)
        .spread(BanxinSpec::three_section(1.4 * FONT, TITLE))
}

/// 天头、地脚（毫米）：批校本要给眉批、脚注留地方，刻本与白文本收得更紧。
pub fn margins_mm(preset: Preset) -> (f32, f32, f32) {
    match preset {
        Preset::Annotated => (32.0, 24.0, 14.0),
        _ => (24.0, 18.0, 12.0),
    }
}

pub fn margins(preset: Preset) -> Margins {
    let (top, bottom, side) = margins_mm(preset);
    Margins {
        top: top * MM,
        bottom: bottom * MM,
        left: side * MM,
        right: side * MM,
    }
}

pub fn options(preset: Preset) -> LayoutOptions {
    let base = |punct: PunctMode| {
        LayoutOptions::new(punct)
            .with_judou(JudouStyle::HollowRing)
            .with_heading_indent(2)
            .with_subheading(1, Some(Color::Vermilion))
            .with_colophon_indent(5)
            .with_colophon_left_end()
            .with_title_lines(Color::Vermilion)
    };
    match preset {
        Preset::Keben => base(PunctMode::Judou),
        Preset::Annotated => {
            let (top, bottom, _) = margins_mm(preset);
            base(PunctMode::Judou)
                .with_revision(RevisionMode::Annotated)
                .with_notes(NoteOptions::all().with_rooms(top / 7.5, bottom / 7.5))
        }
        Preset::Baiwen => base(PunctMode::None),
    }
}

fn read(name: &str) -> String {
    let path = format!("{SAMPLES}/{name}");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("读不到 {path}：{e}"))
}

pub fn source() -> String {
    read("xinjing.txt")
}

pub fn stamps() -> Vec<StampSpec> {
    parse_overlays(&read("xinjing.tenglu.json")).expect("xinjing.tenglu.json 解析失败")
}

/// 排版 + 落印（按预设过滤 `visible_in`）：带 `source_map`。
pub fn layout(preset: Preset) -> DocumentLayout {
    let source = source();
    let (doc, spans) = parse_with_spans(&source).expect("xinjing.txt 解析失败");
    let book = book();
    let mut layout = book.place_spanned(&doc, Some(&spans), &options(preset));
    book.place_overlays(&mut layout, &stamps(), Some(preset.key()))
        .expect("印章落位失败");
    layout
}

pub fn paper(preset: Preset) -> SvgOptions {
    let mut assets = BTreeMap::new();
    for stamp in stamps() {
        let svg = read(&stamp.asset);
        assets.insert(stamp.asset, svg);
    }
    SvgOptions::kaishu_xuan(0.0, 0.0)
        .with_margins(margins(preset))
        .with_stamp_assets(assets)
}

/// 预览文件名：`xinjing-keben-leaf-1.svg` ……
pub fn file_name(preset: Preset, leaf: usize) -> String {
    format!("{}-{}.svg", preset.file_prefix(), leaf + 1)
}
