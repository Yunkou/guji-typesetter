//! 阶段 B2 的《通鑑紀事本末》基准参数：示例 `tongjian_b2_svg` 与测试 `tests/tongjian_b2.rs` 共用，
//! 保证 `samples/preview/tongjian-*-b2*.svg` 就是测试里排出来的那几份。
//!
//! 在 B1（深绛单框 + 发丝界行 + 细朱圈 + 白纸楷体）之上加古籍体例：
//! 扁平墨黑鱼尾的三段式版心、卷首题低格、二级篇题朱色 `◎`、卷尾题 / 落款排在末叶最左列。

use guji_engine::{
    BanxinSpec, BookSpec, Color, DisplayList, JudouStyle, LayoutOptions, PageSpec, PunctMode,
    RulingSpec, parse,
};
use guji_svg::{Margins, SvgOptions};

/// 字号（引擎单位），1mm = 4 单位（与《心經》样例同尺度）。
pub const FONT: f32 = 30.0;
pub const MM: f32 = FONT / 7.5;
pub const XU_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples/tongjian-xu.txt");
pub const CONVENTIONS_SOURCE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../samples/tongjian-conventions.txt"
);

fn grid() -> PageSpec {
    PageSpec::new(9, 21, FONT)
        .with_column_pitch_em(1.55)
        .with_row_pitch_em(1.10)
}

fn base(banxin: BanxinSpec) -> BookSpec {
    BookSpec::new(grid())
        .with_ruling(RulingSpec::zhusi_fine(FONT))
        .with_padding(0.3 * FONT)
        .spread(banxin)
}

/// 《敘》：版心中段印篇名，下段只有小号叶码。
pub fn xu_book() -> BookSpec {
    base(BanxinSpec::three_section(1.4 * FONT, "通鑑紀事本末敘"))
}

/// 体例样例：版心上段短栏题、中段卷名、下段总书名 + 小号叶码。
pub fn conventions_book() -> BookSpec {
    base(
        BanxinSpec::three_section(1.4 * FONT, "卷第一")
            .with_top_label("通鑑紀事")
            .with_book_title("本末"),
    )
}

pub fn options() -> LayoutOptions {
    LayoutOptions::new(PunctMode::Judou)
        .with_judou(JudouStyle::HollowRing)
        .with_heading_indent(2)
        .with_subheading(1, Some(Color::Vermilion))
        .with_colophon_indent(5)
        .with_colophon_left_end()
}

pub fn paper() -> SvgOptions {
    SvgOptions::kaishu_white(0.0, 0.0).with_margins(Margins {
        top: 24.0 * MM,
        bottom: 18.0 * MM,
        left: 12.0 * MM,
        right: 12.0 * MM,
    })
}

fn layout(book: &BookSpec, path: &str) -> Vec<DisplayList> {
    let source = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("读不到 {path}：{e}"));
    let doc = parse(&source).unwrap_or_else(|e| panic!("{path} 解析失败：{e:?}"));
    book.layout_document(&doc, &options())
}

/// 《敘》全文：两叶（第二叶最左列是落款）。
pub fn xu_pages() -> Vec<DisplayList> {
    layout(&xu_book(), XU_SOURCE)
}

/// 体例样例：一叶。
pub fn conventions_pages() -> Vec<DisplayList> {
    layout(&conventions_book(), CONVENTIONS_SOURCE)
}
