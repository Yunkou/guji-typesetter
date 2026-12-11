//! 阶段 B3 的《通鑑紀事本末・敘》参数：示例 `tongjian_b3_svg` 与测试 `tests/tongjian_b3.rs` 共用，
//! 保证 `samples/preview/tongjian-xu-b3-leaf*.svg` 就是测试里排出来的那两份。
//!
//! 在 B2（三段式版心、扁平鱼尾、低格卷首题、左末列落款）之上加：
//! 书名号 `《…》` 去字改画左侧朱色波浪书名线、`_专名_` 画左侧朱色直线，
//! 以及侧车 `samples/tongjian-xu.tenglu.json` 里 3 枚列格对齐的列宽内小印。

#![allow(dead_code)]

#[path = "tongjian_b2.rs"]
mod b2;

use guji_engine::{BookSpec, Color, DocumentLayout, LayoutOptions, StampSpec, parse_with_spans};
use guji_svg::{SvgOptions, parse_overlays};
use std::collections::BTreeMap;

#[allow(unused_imports)]
pub use b2::{FONT, XU_SOURCE};

pub const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples");
pub const SIDECAR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../samples/tongjian-xu.tenglu.json"
);

pub fn book() -> BookSpec {
    b2::xu_book()
}

pub fn options() -> LayoutOptions {
    b2::options().with_title_lines(Color::Vermilion)
}

pub fn source() -> String {
    std::fs::read_to_string(XU_SOURCE).expect("读不到 samples/tongjian-xu.txt")
}

pub fn stamps() -> Vec<StampSpec> {
    let json = std::fs::read_to_string(SIDECAR).expect("读不到 samples/tongjian-xu.tenglu.json");
    parse_overlays(&json).expect("tongjian-xu.tenglu.json 解析失败")
}

/// 排版 + 落印（批校本预设）：带 `source_map`。
pub fn layout() -> DocumentLayout {
    let source = source();
    let (doc, spans) = parse_with_spans(&source).expect("tongjian-xu.txt 解析失败");
    let book = book();
    let mut layout = book.place_spanned(&doc, Some(&spans), &options());
    book.place_overlays(&mut layout, &stamps(), Some("annotated"))
        .expect("印章落位失败");
    layout
}

pub fn paper() -> SvgOptions {
    let mut assets = BTreeMap::new();
    for stamp in stamps() {
        let path = format!("{SAMPLES}/{}", stamp.asset);
        let svg = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("读不到 {path}：{e}"));
        assets.insert(stamp.asset, svg);
    }
    b2::paper().with_stamp_assets(assets)
}
