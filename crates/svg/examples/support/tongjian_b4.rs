//! 阶段 B4 新基准的四叶参数：示例 `tongjian_b4_svg` 与测试 `tests/tongjian_b4.rs` 共用，
//! 保证 `samples/preview/tongjian-{xu,juan1}-b4-leaf*.svg` 就是测试里排出来的那四份。
//!
//! 刻本体例 = B1 视觉层级（9 列 × 21 字、列距 1.55em、行距 1.10em、深绛单框 + 发丝界行、细朱圈、白纸楷体）
//! + B2 古籍体例（扁平墨黑鱼尾的三段式版心、卷首题低两格、二级篇题朱色 `◎`、左末列卷尾题）
//! + B3 书名线 / 专名线与列格对齐印章。
//!
//! 桌面端「刻本」预设（`app/src/model.rs`）用的是同一组参数，由 app 的单元测试逐字节对照这四份 SVG。

#![allow(dead_code)]

use guji_engine::{
    BanxinSpec, BookSpec, Color, DocumentLayout, JudouStyle, LayoutOptions, PageSpec, PunctMode,
    RulingSpec, StampSpec, parse_with_spans,
};
use guji_svg::{Margins, SvgOptions, parse_overlays};
use std::collections::BTreeMap;

/// 字号（引擎单位），1mm = 4 单位。
pub const FONT: f32 = 30.0;
pub const MM: f32 = FONT / 7.5;
pub const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples");

/// 一份基准样例：源文本、侧车与版心篇名。
#[derive(Debug, Clone, Copy)]
pub struct Bench {
    pub key: &'static str,
    pub source: &'static str,
    pub sidecar: &'static str,
    pub title: &'static str,
}

/// 《通鑑紀事本末・敘》（宋 楊萬里）。
pub const XU: Bench = Bench {
    key: "tongjian-xu",
    source: "tongjian-xu.txt",
    sidecar: "tongjian-xu.tenglu.json",
    title: "通鑑紀事本末敘",
};

/// 《通鑑紀事本末》卷一《三家分晉》開篇。
pub const JUAN1: Bench = Bench {
    key: "tongjian-juan1",
    source: "tongjian-juan1.txt",
    sidecar: "tongjian-juan1.tenglu.json",
    title: "通鑑紀事本末卷一",
};

pub const ALL: [Bench; 2] = [XU, JUAN1];

pub fn book(bench: Bench) -> BookSpec {
    let grid = PageSpec::new(9, 21, FONT)
        .with_column_pitch_em(1.55)
        .with_row_pitch_em(1.10);
    BookSpec::new(grid)
        .with_ruling(RulingSpec::zhusi_fine(FONT))
        .with_padding(0.3 * FONT)
        .spread(BanxinSpec::three_section(1.4 * FONT, bench.title))
}

pub fn options() -> LayoutOptions {
    LayoutOptions::new(PunctMode::Judou)
        .with_judou(JudouStyle::HollowRing)
        .with_heading_indent(2)
        .with_subheading(1, Some(Color::Vermilion))
        .with_colophon_indent(5)
        .with_colophon_left_end()
        .with_title_lines(Color::Vermilion)
}

fn read(name: &str) -> String {
    let path = format!("{SAMPLES}/{name}");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("读不到 {path}：{e}"))
}

pub fn source(bench: Bench) -> String {
    read(bench.source)
}

pub fn stamps(bench: Bench) -> Vec<StampSpec> {
    parse_overlays(&read(bench.sidecar))
        .unwrap_or_else(|e| panic!("{} 解析失败：{e:?}", bench.sidecar))
}

/// 排版 + 落印（刻本预设 `keben`）：带 `source_map`。
pub fn layout(bench: Bench) -> DocumentLayout {
    let source = source(bench);
    let (doc, spans) =
        parse_with_spans(&source).unwrap_or_else(|e| panic!("{} 解析失败：{e:?}", bench.source));
    let book = book(bench);
    let mut layout = book.place_spanned(&doc, Some(&spans), &options());
    book.place_overlays(&mut layout, &stamps(bench), Some("keben"))
        .expect("印章落位失败");
    layout
}

pub fn paper(bench: Bench) -> SvgOptions {
    let mut assets = BTreeMap::new();
    for stamp in stamps(bench) {
        let svg = read(&stamp.asset);
        assets.insert(stamp.asset, svg);
    }
    SvgOptions::kaishu_white(0.0, 0.0)
        .with_margins(Margins {
            top: 24.0 * MM,
            bottom: 18.0 * MM,
            left: 12.0 * MM,
            right: 12.0 * MM,
        })
        .with_stamp_assets(assets)
}

/// 预览文件名：`tongjian-xu-b4-leaf1.svg` ……
pub fn file_name(bench: Bench, leaf: usize) -> String {
    format!("{}-b4-leaf{}.svg", bench.key, leaf + 1)
}
