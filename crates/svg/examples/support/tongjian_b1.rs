//! 阶段 B1 的《通鑑紀事本末・敘》基准参数：示例 `tongjian_b1_svg` 与测试 `tests/tongjian_b1.rs` 共用，
//! 保证 `samples/preview/tongjian-xu-b1.svg` 就是测试里排出来的那一份。
//!
//! 只调视觉层级：每半叶 9 列 × 21 字、列距 1.55em、行距 1.10em、深绛单框 + 发丝淡灰界行、
//! 刻本细朱圈句读、白纸楷体。版心仍是阶段 1 的简式（书名 + 叶码），三段版心、书名线、印章留给 B2 / B3。

use guji_engine::{
    BanxinSpec, BookSpec, DisplayList, JudouStyle, LayoutOptions, PageSpec, PunctMode, RulingSpec,
    parse,
};
use guji_svg::{Margins, SvgOptions};

/// 字号（引擎单位），1mm = 4 单位（与《心经》样例同尺度）。
pub const FONT: f32 = 30.0;
pub const MM: f32 = FONT / 7.5;
pub const SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples/tongjian-xu.txt");

pub fn book() -> BookSpec {
    let grid = PageSpec::new(9, 21, FONT)
        .with_column_pitch_em(1.55)
        .with_row_pitch_em(1.10);
    BookSpec::new(grid)
        .with_ruling(RulingSpec::zhusi_fine(FONT))
        .with_padding(0.3 * FONT)
        .spread(BanxinSpec::new(1.4 * FONT, "通鑑紀事本末敘"))
}

pub fn options() -> LayoutOptions {
    LayoutOptions::new(PunctMode::Judou).with_judou(JudouStyle::HollowRing)
}

pub fn paper() -> SvgOptions {
    SvgOptions::kaishu_white(0.0, 0.0).with_margins(Margins {
        top: 24.0 * MM,
        bottom: 18.0 * MM,
        left: 12.0 * MM,
        right: 12.0 * MM,
    })
}

pub fn pages() -> Vec<DisplayList> {
    let source = std::fs::read_to_string(SOURCE).expect("读不到 samples/tongjian-xu.txt");
    let doc = parse(&source).expect("tongjian-xu.txt 解析失败");
    book().layout_document(&doc, &options())
}
