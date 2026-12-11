//! 誊录（Tenglu）· 应用外壳。
//!
//! 这一层只做三件事：把源文本交给引擎，把引擎的显示列表画到 NSH Canvas，
//! 把点击与输入转成源文本的改动。排版规则全在 `guji-engine` 里。

use std::rc::Rc;

use guji_engine::{Color, DisplayList, Item, PageSpec, PunctMode, VerticalGrid};
use nsh_base::{input, theme};
use nsh_core::canvas::CanvasTextBaseline;
use nsh_core::element::FontAsset;
use nsh_core::prelude::*;

/// 内置字体：思源宋体 SC（SIL OFL 1.1）。古籍刻本用宋（明）体，
/// luatex-cn 的字体探测也把它排在 serif 首位。
const SERIF: FontAsset = asset!("fonts/SourceHanSerifSC-Regular.woff2");

const SOURCE: &str = "天地玄黄，宇宙洪荒。日月盈昃，辰宿列张。寒来暑往，秋收冬藏。";
const COLUMNS: u32 = 6;
const CHARS_PER_COLUMN: u32 = 10;
const FONT_SIZE: f32 = 30.0;
/// 句读圈点与光标的朱色。不占字格，所以固定色不随主题走。
const VERMILION: u32 = 0xc0392b;
/// 淡墨。
const MUTED: u32 = 0x8a8178;

const MODES: [(PunctMode, &str); 3] = [
    (PunctMode::Normal, "现代标点"),
    (PunctMode::Judou, "句读"),
    (PunctMode::None, "白文"),
];

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import from
/// `app/native` (`README.md`, "Adding a TSX entry").
#[native_module("app/native")]
fn native(registry: &mut Registry) {
    registry.assets(assets!());
    registry.register::<App>();
}

/// The application's root component.
#[component]
pub fn App() -> impl IntoElement {
    let source = signal(SOURCE.to_string());
    let mode = signal(PunctMode::Normal);
    // 光标所在的格。点格子之前先停在第一格。
    let cursor = signal(0usize);
    // 输入法正在组的字母（拼音），只用来在光标格里预览，不落进正文。
    let composing = signal(String::new());
    let field = element_ref();

    let spec = PageSpec::new(COLUMNS, CHARS_PER_COLUMN, FONT_SIZE);
    let grid = VerticalGrid::new(spec);
    let block = spec.block_size();

    // 已提交到源文本的字数。输入框只追加，onChange 给出的是全文，
    // 差出来的这一段才是新敲的字。
    let committed = signal(0usize);

    // 把输入框里新出现的文本写进光标格。
    let commit = Rc::new(move |written: &str| {
        let seen = committed.get_untracked();
        let total = written.chars().count();
        if total <= seen {
            return;
        }
        let fresh: String = written.chars().skip(seen).collect();
        committed.set(total);
        let at = cursor.get_untracked();
        let mode_now = mode.get_untracked();
        source.update(|source| {
            let byte = grid.source_index(source, at, mode_now);
            source.insert_str(byte, &fresh);
        });
        cursor.set(at + fresh.chars().count());
    });

    view()
        .flex_1()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .items_center()
        .justify_center()
        .p_safe_area()
        .gap_5()
        .child(
            text("誊录 · Tenglu")
                .font_family(SERIF.family)
                .text_size(px(20.0)),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .children(MODES.map(move |(value, label)| {
                    let on = mode.get() == value;
                    view()
                        .px_3()
                        .py_1()
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(if on {
                            AdaptiveColor::from(Hsla::from(rgb(VERMILION)))
                        } else {
                            theme().border
                        })
                        .on_press(move || mode.set(value))
                        .child(text(label).text_size(px(12.0)).font_family(SERIF.family))
                })),
        )
        .child(
            view()
                .child(
                    canvas(move || {
                        let page = grid.layout_punct(&source.get(), mode.get());
                        paint(&page, &grid, cursor.get(), &composing.get())
                    })
                    .w(px(block.0))
                    .h(px(block.1))
                    // Canvas 不会告诉你点在第几格，自己按坐标算。
                    // 用 on_press 而不是 responder：鼠标点击就是一次 press，
                    // 而且 PressEvent 直接给出视图内坐标。
                    .on_press(move |e: &PressEvent| {
                        let at = guji_engine::Point {
                            x: block.0 - e.position.x.0,
                            y: e.position.y.0,
                        };
                        if let Some(cell) = grid.cell_at(at) {
                            cursor.set(cell);
                        }
                        field.focus();
                    }),
                )
                // 真正的输入在这里：看不见，但看得见它写出的字。
                .child(
                    input()
                        .element_ref(&field)
                        .auto_focus(true)
                        .auto_correct(false)
                        .caret(false)
                        .w(px(1.0))
                        .h(px(1.0))
                        .opacity(0.0)
                        // 不绑 value：输入框自己攒字，成一次报一次，源文本才是唯一真源。
                        .on_change({
                            let commit = commit.clone();
                            move |written: &str| commit(written)
                        })
                        .on_composition_change(move |c: &Composition| {
                            composing.set(if c.composing {
                                c.text.clone()
                            } else {
                                String::new()
                            })
                        }),
                ),
        )
        .child({
            let cells = spec.cells();
            text(move || format!("{cells} 格 · 第 {} 格", cursor.get() + 1))
                .text_size(px(11.0))
                .text_color(move || theme().muted_foreground)
        })
}

/// 引擎原点在版心右上角、x 向左增长；Canvas 原点在左上角、x 向右增长。
fn flip(x: f32, block_width: f32) -> f32 {
    block_width - x
}

/// 语义色 → 填充色。墨随主题前景走；朱与淡墨是固定色。
fn fill_with(painter: Painter, ink: Color) -> Painter {
    match ink {
        Color::Ink => painter.fill_color(color(theme().foreground)),
        Color::Vermilion => painter.fill_color(rgb(VERMILION)),
        Color::Muted => painter.fill_color(rgb(MUTED)),
    }
}

/// 语义色 → 描边色。
fn stroke_with(painter: Painter, ink: Color) -> Painter {
    match ink {
        Color::Ink => painter.stroke_color(color(theme().foreground)),
        Color::Vermilion => painter.stroke_color(rgb(VERMILION)),
        Color::Muted => painter.stroke_color(rgb(MUTED)),
    }
}

/// `fill_text` 的 y 是基线，不是字格顶边。用 Middle 基线比字格中心，字才落在格子里。
fn paint(page: &DisplayList, grid: &VerticalGrid, cursor: usize, pending: &str) -> Painter {
    let spec = grid.spec();
    let size = spec.font_size;
    let block_width = spec.block_size().0;
    let flip_x = |x: f32| flip(x, block_width);

    let mut painter = Painter::new()
        .font(&format!("{size}px '{}'", SERIF.family))
        .text_baseline(CanvasTextBaseline::Middle);

    let mut current = size;
    for item in &page.items {
        painter = match item {
            Item::Glyph(glyph) => {
                // 夹注、校改旁注是小字：字号随字形走
                if glyph.size != current {
                    current = glyph.size;
                    painter = painter.font(&format!("{current}px '{}'", SERIF.family));
                }
                fill_with(painter, glyph.color).fill_text(
                    &glyph.ch.to_string(),
                    flip_x(glyph.origin.x + glyph.size),
                    glyph.origin.y + glyph.size / 2.0,
                )
            }
            Item::Stroke(stroke) => {
                let path = painter
                    .begin_path()
                    .move_to(flip_x(stroke.from.x), stroke.from.y)
                    .line_to(flip_x(stroke.to.x), stroke.to.y)
                    .line_width(stroke.width);
                stroke_with(path, stroke.color).stroke()
            }
            // 句读：圆点不占格，挂在锚字右下角。
            Item::Mark(mark) => {
                let ring = painter.begin_path().arc(
                    flip_x(mark.center.x),
                    mark.center.y,
                    mark.radius,
                    0.0,
                    std::f32::consts::TAU,
                );
                if mark.filled {
                    fill_with(ring, mark.color).fill()
                } else {
                    stroke_with(ring.line_width(mark.radius * 0.5), mark.color).stroke()
                }
            }
            // 鱼尾等多边形：引擎给好顶点，这里只连线、填色、描边。
            Item::Polygon(polygon) => {
                let mut points = polygon.points.iter();
                let Some(first) = points.next() else {
                    continue;
                };
                let mut path = painter.begin_path().move_to(flip_x(first.x), first.y);
                for point in points {
                    path = path.line_to(flip_x(point.x), point.y);
                }
                path = path.close_path();
                if let Some(fill) = polygon.fill {
                    path = fill_with(path, fill).fill();
                }
                if let Some((stroke, width)) = polygon.stroke {
                    path = stroke_with(path.line_width(width), stroke).stroke();
                }
                path
            }
            // 印章：阶段 4 由 SVG 写出器嵌入素材；桌面端暂不绘制。
            Item::Stamp(_) => painter,
        };
    }

    // 光标：光标格画成一个细框，输入法正在组的字画在格里。
    if let Some(origin) = grid.cell_origin(cursor) {
        let inset = size * 0.04;
        painter = painter
            .begin_path()
            .move_to(flip_x(origin.x + inset), origin.y + inset)
            .line_to(flip_x(origin.x + size - inset), origin.y + inset)
            .line_to(flip_x(origin.x + size - inset), origin.y + size - inset)
            .line_to(flip_x(origin.x + inset), origin.y + size - inset)
            .close_path()
            .line_width(size * 0.035)
            .stroke_color(rgb(VERMILION))
            .stroke();
        if !pending.is_empty() {
            painter = painter.fill_color(rgb(VERMILION)).fill_text(
                pending,
                flip_x(origin.x + size),
                origin.y + size / 2.0,
            );
        }
    }

    painter
}
