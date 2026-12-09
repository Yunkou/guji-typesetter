//! 古籍排版 · 应用外壳。
//!
//! 这一层只做两件事：把源文本交给引擎，把引擎的显示列表画到 NSH Canvas。
//! 排版规则全在 `guji-engine` 里，这里一条都没有。

use guji_engine::{DisplayList, Item, PageSpec, VerticalGrid};
use nsh_base::theme;
use nsh_core::prelude::*;

const SOURCE: &str = "天地玄黄宇宙洪荒日月盈昃辰宿列张";
const COLUMNS: u32 = 5;
const CHARS_PER_COLUMN: u32 = 8;
const FONT_SIZE: f32 = 34.0;
/// 句读圈的朱色。不占字格，所以固定色不随主题走。
const JUDOU_RED: u32 = 0xc0392b;

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import from
/// `app/native` (`README.md`, "Adding a TSX entry").
#[native_module("app/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The application's root component.
#[component]
pub fn App() -> impl IntoElement {
    let page = VerticalGrid::new(PageSpec::new(COLUMNS, CHARS_PER_COLUMN, FONT_SIZE)).layout(SOURCE);
    let ink = move || color(theme().foreground);

    view()
        .flex_1()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .items_center()
        .justify_center()
        .p_safe_area()
        .gap_6()
        .child(text("古籍排版").text_size(px(20.0)))
        .child(
            canvas(move || paint(&page, ink()))
                .size(px(COLUMNS as f32 * FONT_SIZE))
                .h(px(CHARS_PER_COLUMN as f32 * FONT_SIZE)),
        )
}

/// 引擎原点在版心右上角、x 向左增长；Canvas 原点在左上角、x 向右增长。
fn paint(page: &DisplayList, ink: Hsla) -> Painter {
    let block_width = COLUMNS as f32 * FONT_SIZE;
    let flip = |x: f32| block_width - x;

    page.items
        .iter()
        .fold(Painter::new().font(&format!("{FONT_SIZE}px serif")), |painter, item| {
            match item {
                Item::Glyph(glyph) => painter.fill_color(ink).fill_text(
                    &glyph.ch.to_string(),
                    flip(glyph.origin.x + glyph.size),
                    glyph.origin.y,
                ),
                Item::Stroke(stroke) => painter
                    .begin_path()
                    .move_to(flip(stroke.from.x), stroke.from.y)
                    .line_to(flip(stroke.to.x), stroke.to.y)
                    .line_width(stroke.width)
                    .stroke_color(rgb(JUDOU_RED))
                    .stroke(),
            }
        })
}
