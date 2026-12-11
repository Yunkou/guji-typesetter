//! 誊录（Tenglu）· 应用外壳：左文右纸。
//!
//! - **左侧**：源文本编辑器（NSH `Editor`：现代文本 + 轻量标记），每次改动立即交给引擎重排。
//! - **双向定位**：点纸面上的字，编辑器光标跳到它在源文本里的位置并滚到那一行；
//!   编辑器光标一动，纸面翻到对应的叶、用淡琥珀底框标出那个字（规则在 [`model::Workspace::click`] /
//!   [`model::Workspace::set_caret`]）。
//! - **右侧**：整叶古籍预览（乌丝栏、版心、句读、夹注、改字、侧批 / 眉批 / 脚注、印章），
//!   文字流只读；印章这类空间元素直接在纸面上点选、落印、拖拽、缩放、调倾角。
//! - **工具栏**：样例一键切换（《心經》/《通鑑・敘》/《通鑑・卷一》）、
//!   预设一键切换（刻本 / 古籍批校本 / 现代整理本 / 影刻白文本）、翻叶、导出。
//!   切到《通鑑》自动进刻本（朱丝栏白纸楷体、三段式版心、扁平黑鱼尾、空心朱圈、书名 / 专名线），
//!   仍可切到其余三种预设对照同一文本。
//!
//! 交互规则都在 [`model::Workspace`]（`cargo test` 钉住），这里只负责把它画到 NSH Canvas、
//! 把事件翻译成它的方法。排版规则全在 `guji-engine` 里。

pub mod model;

use std::collections::BTreeMap;
use std::rc::Rc;

use guji_engine::{Color, DisplayList, Item, StampBlend};
use model::{Preset, ROTATE_STEP_DEG, SAMPLE_SOURCE, SCALE_STEP, STAMP_BOX, Sample, Workspace};
use nsh_base::{Editor, EditorApi, EditorPosition, EditorSelection, editor, theme};
use nsh_core::canvas::{CanvasTextBaseline, Composite};
use nsh_core::element::FontAsset;
use nsh_core::geometry::{bounds, point, size};
use nsh_core::prelude::*;

/// 内置字体：思源宋体 SC（SIL OFL 1.1）。
const SERIF: FontAsset = asset!("fonts/SourceHanSerifSC-Regular.woff2");

/// 纸面（引擎单位）→ 屏幕点的缩放上限。
const SCALE: f32 = 0.75;
/// 纸面在屏幕上的宽度上限（点）：与只有《心经》时的画布一样宽，左文右纸并排放得下。
const PAPER_MAX_PX: f32 = 585.0;

/// 屏幕缩放：纸面取全部样例里最大的一张（《通鑑》刻本更宽），整体等比缩到 [`PAPER_MAX_PX`] 以内。
pub fn display_scale(paper_w: f32) -> f32 {
    SCALE.min(PAPER_MAX_PX / paper_w)
}
/// 朱、淡墨、纸色。朱与淡墨不占字格，固定色不随主题走；纸色取侧车 `page.paper.color`。
const VERMILION: u32 = 0xc0392b;
const MUTED: u32 = 0x8a8178;
const CRIMSON: u32 = 0x8f252c;
const HAIRLINE: u32 = 0xcdc6bc;
const INK: u32 = 0x1b1612;
const PAPER: u32 = 0xf3e9d2;
/// 刻本：白纸、系统楷体（macOS 自带「楷體-繁」）。
const WHITE: u32 = 0xffffff;
const KAISHU: &str = "Kaiti TC";
/// 双向定位的高亮底框：淡琥珀，半透明，压在字下面。
const AMBER: u32 = 0xf0b429;
const HIGHLIGHT_ALPHA: f32 = 0.35;

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import from
/// `app/native` (`README.md`, "Adding a TSX entry").
#[native_module("app/native")]
fn native(registry: &mut Registry) {
    registry.assets(assets!());
    registry.register::<App>();
}

/// 一个带边框的小按钮；`on` 时朱色描边。
fn chip(label: String, on: bool) -> View {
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
        .child(text(label).text_size(px(12.0)).font_family(SERIF.family))
}

/// The application's root component.
#[component]
pub fn App() -> impl IntoElement {
    let ws = signal(Workspace::sample());
    // 拖拽中的上一点（纸面坐标）；None = 没在拖
    let drag = signal(None::<(f32, f32)>);
    let status = signal(String::new());
    let uris: Rc<BTreeMap<String, String>> = Rc::new(ws.with_untracked(|w| {
        w.assets()
            .iter()
            .map(|(k, v)| (k.clone(), model::svg_data_uri(v)))
            .collect()
    }));
    let (paper_w, paper_h) = ws.with_untracked(|w| w.paper_size());
    let scale = display_scale(paper_w);
    // 左侧源文本编辑器的 API：切样例时换文本，右 → 左时挪光标、滚动、聚焦
    let ed = component_ref::<Editor>();

    let samples = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(text("样例").text_size(px(12.0)).font_family(SERIF.family))
        .children(Sample::ALL.map(move |sample| {
            let on = ws.with(|w| w.current_sample() == sample);
            chip(sample.label().to_owned(), on).on_press(move || {
                if ws.with_untracked(|w| w.current_sample() == sample) {
                    return;
                }
                ws.update(|w| w.open_sample(sample));
                status.set(String::new());
                // 编辑器换成新样例的源文本（与工作区一致，on_change 回来是空操作），光标放回文首
                if let Some(api) = ed.api::<EditorApi>() {
                    api.set_value(sample.source().to_owned());
                    api.set_selections(vec![EditorSelection::caret(EditorPosition::new(0, 0))]);
                    api.scroll_to_line(0);
                }
            })
        }));

    let toolbar = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            text("誊录 · Tenglu")
                .font_family(SERIF.family)
                .text_size(px(18.0)),
        )
        .child(view().w(px(12.0)))
        .children(Preset::ALL.map(move |preset| {
            let on = ws.with(|w| w.preset() == preset);
            chip(preset.label().to_owned(), on).on_press(move || {
                ws.update(|w| w.set_preset(preset));
                status.set(String::new());
            })
        }))
        .child(view().w(px(12.0)))
        .child(chip("上一叶".into(), false).on_press(move || ws.update(|w| w.prev_leaf())))
        .child(
            text(move || ws.with(|w| format!("第 {} / {} 叶", w.leaf() + 1, w.leaves())))
                .text_size(px(12.0)),
        )
        .child(chip("下一叶".into(), false).on_press(move || ws.update(|w| w.next_leaf())))
        .child(view().w(px(12.0)))
        .child(chip("导出 SVG".into(), false).on_press(move || {
            let dir = export_dir();
            let result = ws.with_untracked(|w| w.export_all(&dir));
            status.set(match result {
                Ok(files) => format!("已导出 {} 个文件到 {}", files.len(), dir.display()),
                Err(e) => format!("导出失败：{e}"),
            });
        }));

    // 印匣与选中印章的微调
    let seal_bar = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(text("印匣").text_size(px(12.0)).font_family(SERIF.family))
        .children(STAMP_BOX.each_ref().map(move |t| {
            let index = STAMP_BOX.iter().position(|x| x.key == t.key).unwrap_or(0);
            let on = ws.with(|w| w.armed().is_some_and(|a| a.key == t.key));
            chip(t.label.to_owned(), on).on_press(move || ws.update(|w| w.arm(index)))
        }))
        .child(view().w(px(12.0)))
        .child(
            chip("放大".into(), false)
                .on_press(move || ws.update(|w| w.scale_selected(SCALE_STEP))),
        )
        .child(
            chip("缩小".into(), false)
                .on_press(move || ws.update(|w| w.scale_selected(1.0 / SCALE_STEP))),
        )
        .child(
            chip("左倾".into(), false)
                .on_press(move || ws.update(|w| w.rotate_selected(-ROTATE_STEP_DEG))),
        )
        .child(
            chip("右倾".into(), false)
                .on_press(move || ws.update(|w| w.rotate_selected(ROTATE_STEP_DEG))),
        )
        .child(chip("撤印".into(), false).on_press(move || ws.update(|w| w.remove_selected())));

    // 左侧源文本：NSH Editor
    let editor_el = editor()
        .component_ref(&ed)
        .default_value(SAMPLE_SOURCE)
        .font_family(SERIF.family)
        .font_size(Points(14.0))
        .line_height(Points(22.0))
        .soft_wrap(true)
        .folding(false)
        .auto_close(false)
        .auto_indent(false)
        .indent_guides(false)
        .accessibility_label("源文本")
        .on_change(move |written: &SharedString| ws.update(|w| w.set_source(written)))
        // 左 → 右：主光标（最后一个选区的 head）一动就定位
        .on_selection_change(move |selections: &Vec<EditorSelection>| {
            if let Some(sel) = selections.last() {
                ws.update(|w| w.set_caret(sel.head.line, sel.head.column));
            }
        })
        .size_full();
    let editor_box = view()
        .test_id("source")
        .w(px(380.0))
        .h(px(paper_h * scale))
        .border_1()
        .border_color(move || theme().border)
        .rounded(px(4.0))
        .overflow_hidden()
        .child(editor_el);

    let paper = {
        let uris = uris.clone();
        canvas(move || ws.with(|w| paint(w, &uris, scale)))
            .w(px(paper_w * scale))
            .h(px(paper_h * scale))
            .test_id("paper")
            .on_press(move |e: &PressEvent| {
                let (x, y) = (e.position.x.0 / scale, e.position.y.0 / scale);
                let mut jump = None;
                ws.update(|w| {
                    let at = w.to_page(x, y);
                    jump = w.click(at);
                });
                // 右 → 左：点中字就把编辑器光标挪到它的起点、滚到那一行并聚焦
                if let Some((line, column, _)) = jump
                    && let Some(api) = ed.api::<EditorApi>()
                {
                    let at = EditorPosition::new(line, column);
                    api.set_selections(vec![EditorSelection::caret(at)]);
                    api.scroll_to_line(line);
                    api.focus();
                }
            })
            // 鼠标按住移动 = 拖章：第一下命中印章才算开始
            .on_mouse_move(move |e: &MouseEvent| {
                let (x, y) = (e.position.x.0 / scale, e.position.y.0 / scale);
                if e.pressed_button.is_none() {
                    drag.set(None);
                    return;
                }
                match drag.get_untracked() {
                    None => {
                        let hit = ws.with_untracked(|w| w.stamp_at(w.to_page(x, y)).is_some());
                        if hit {
                            ws.update(|w| {
                                let at = w.to_page(x, y);
                                w.press(at);
                            });
                            drag.set(Some((x, y)));
                        }
                    }
                    Some((ox, oy)) => {
                        // 纸面 x 向右，版框 x 向左
                        ws.update(|w| w.drag_selected(ox - x, y - oy));
                        drag.set(Some((x, y)));
                    }
                }
            })
            .on_mouse_up(move |_: &MouseEvent| drag.set(None))
    };

    view()
        .flex_1()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .p_safe_area()
        .p_4()
        .gap_3()
        .child(samples)
        .child(toolbar)
        .child(seal_bar)
        .child(
            text(move || {
                let line = ws.with(status_line);
                let note = status.get();
                if note.is_empty() {
                    line
                } else {
                    format!("{line} · {note}")
                }
            })
            .text_size(px(11.0))
            .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || ws.with(locate_line))
                .text_size(px(11.0))
                .text_color(move || theme().muted_foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_4()
                .items_start()
                .child(editor_box)
                .child(paper),
        )
}

/// 定位栏：光标对应的字在第几叶、源文本第几行；没有光标时给出提示。
pub fn locate_line(w: &Workspace) -> String {
    let (Some(spot), Some(cursor)) = (w.caret_spot(), w.cursor()) else {
        return "定位：点纸面上的字，或在左侧移动光标".to_owned();
    };
    // 源文本写坏时版面是上一版，区间可能对不上当前文本：取不到就不报字
    let Some(ch) = w.source().get(spot.span.start..spot.span.end) else {
        return "定位：源文本有误，暂停定位".to_owned();
    };
    let ch = ch.chars().last().unwrap_or(' ');
    let line = model::offset_to_position(w.source(), cursor).0 + 1;
    format!(
        "定位：第 {} 叶 · 「{ch}」 · 源文本第 {line} 行",
        spot.page + 1
    )
}

/// 状态栏：错误优先；否则叶数、印章数与当前操作提示。
pub fn status_line(w: &Workspace) -> String {
    if let Some(error) = w.error() {
        return format!("源文本有误（右侧保留上一版）：{error}");
    }
    let stamps: usize = w.layout().pages.iter().map(|p| p.stamps().count()).sum();
    let mut line = format!(
        "{} · 共 {} 叶 · 印 {} 方",
        w.preset().label(),
        w.leaves(),
        stamps
    );
    if let Some(t) = w.armed() {
        line.push_str(&format!(" · 点纸面盖「{}」", t.label));
    } else if let Some(s) = w.selected() {
        line.push_str(&format!(
            " · 选中 {}（{:.1} em，{:+.1}°）",
            s.id, s.width_em, s.rotation_deg
        ));
    }
    line
}

fn export_dir() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Documents")
        .join("Tenglu")
}

fn fill_with(painter: Painter, ink: Color) -> Painter {
    painter.fill_color(rgb(match ink {
        Color::Ink => INK,
        Color::Vermilion => VERMILION,
        Color::Muted => MUTED,
        Color::Crimson => CRIMSON,
        Color::Hairline => HAIRLINE,
    }))
}

fn stroke_with(painter: Painter, ink: Color) -> Painter {
    painter.stroke_color(rgb(match ink {
        Color::Ink => INK,
        Color::Vermilion => VERMILION,
        Color::Muted => MUTED,
        Color::Crimson => CRIMSON,
        Color::Hairline => HAIRLINE,
    }))
}

/// 把当前叶画到纸面。`fill_text` 的 y 是基线，用 Middle 基线对字格中心。
fn paint(w: &Workspace, uris: &BTreeMap<String, String>, scale: f32) -> Painter {
    let (paper_w, paper_h) = w.paper_size();
    let mut painter = Painter::new()
        .scale(scale, scale)
        .fill_color(rgb(if w.is_keben() { WHITE } else { PAPER }))
        .fill_rect(0.0, 0.0, paper_w, paper_h)
        .text_baseline(CanvasTextBaseline::Middle);
    let Some(page) = w.layout().pages.get(w.leaf()) else {
        return painter;
    };
    // 双向定位的高亮底框画在字下面
    if let Some(spot) = w.highlight() {
        let r = spot.bounds;
        // 字格右上角在版框坐标里是 (x, y)、向左延伸；纸面上取左上角
        let (x, y) = w.to_paper(guji_engine::Point {
            x: r.x + r.width,
            y: r.y,
        });
        let pad = 1.5;
        painter = painter
            .save()
            .global_alpha(HIGHLIGHT_ALPHA)
            .fill_color(rgb(AMBER))
            .fill_rect(x - pad, y - pad, r.width + 2.0 * pad, r.height + 2.0 * pad)
            .restore();
    }
    painter = paint_page(painter, w, page, uris);

    // 选中的印章：朱色虚线框
    if let Some(sel) = w.selected()
        && let Some(stamp) = page.stamps().find(|s| s.id == sel.id)
    {
        let (cx, cy) = w.to_paper(stamp.center);
        let half = stamp.width.max(stamp.height) / 2.0 + 3.0;
        painter = painter
            .begin_path()
            .move_to(cx - half, cy - half)
            .line_to(cx + half, cy - half)
            .line_to(cx + half, cy + half)
            .line_to(cx - half, cy + half)
            .close_path()
            .line_width(1.5)
            .line_dash(&[px(4.0), px(3.0)])
            .stroke_color(rgb(VERMILION))
            .stroke()
            .line_dash(&[]);
    }
    painter
}

fn paint_page(
    mut painter: Painter,
    w: &Workspace,
    page: &DisplayList,
    uris: &BTreeMap<String, String>,
) -> Painter {
    let at = |p: guji_engine::Point| w.to_paper(p);
    let family = if w.is_keben() { KAISHU } else { SERIF.family };
    let mut current = 0.0;
    for item in &page.items {
        painter = match item {
            Item::Glyph(glyph) => {
                if glyph.size != current {
                    current = glyph.size;
                    painter = painter.font(&format!("{current}px '{family}'"));
                }
                // 字格右上角 → 纸面左上角：取字格左缘
                let (x, y) = at(guji_engine::Point {
                    x: glyph.origin.x + glyph.size,
                    y: glyph.origin.y + glyph.size / 2.0,
                });
                fill_with(painter, glyph.color).fill_text(&glyph.ch.to_string(), x, y)
            }
            Item::Stroke(stroke) => {
                let (fx, fy) = at(stroke.from);
                let (tx, ty) = at(stroke.to);
                let path = painter
                    .begin_path()
                    .move_to(fx, fy)
                    .line_to(tx, ty)
                    .line_width(stroke.width);
                stroke_with(path, stroke.color).stroke()
            }
            Item::Mark(mark) => {
                let (cx, cy) = at(mark.center);
                let ring =
                    painter
                        .begin_path()
                        .arc(cx, cy, mark.radius, 0.0, std::f32::consts::TAU);
                if mark.filled {
                    fill_with(ring, mark.color).fill()
                } else {
                    stroke_with(
                        ring.line_width(mark.stroke_width.unwrap_or(mark.radius * 0.5)),
                        mark.color,
                    )
                    .stroke()
                }
            }
            Item::Polygon(polygon) => {
                let mut points = polygon.points.iter();
                let Some(first) = points.next() else {
                    continue;
                };
                let (x0, y0) = at(*first);
                let mut path = painter.begin_path().move_to(x0, y0);
                for p in points {
                    let (x, y) = at(*p);
                    path = path.line_to(x, y);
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
            // 印章：素材 SVG 以 data: URI 交给 Canvas，按中心平移、旋转、透明度、正片叠底
            Item::Stamp(stamp) => {
                let Some(uri) = uris.get(&stamp.asset) else {
                    continue;
                };
                let (cx, cy) = at(stamp.center);
                painter
                    .save()
                    .translate(cx, cy)
                    .rotate(stamp.rotation_deg.to_radians())
                    .global_alpha(stamp.opacity)
                    .composite(match stamp.blend {
                        StampBlend::Multiply => Composite::Multiply,
                        StampBlend::Normal => Composite::SourceOver,
                    })
                    .draw_image(
                        uri,
                        bounds(
                            point(px(-stamp.width / 2.0), px(-stamp.height / 2.0)),
                            size(px(stamp.width), px(stamp.height)),
                        ),
                    )
                    .restore()
            }
        };
    }
    painter
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_line_reports_errors_selection_and_stamp_box() {
        let mut w = Workspace::sample();
        assert_eq!(status_line(&w), "古籍批校本 · 共 2 叶 · 印 3 方");
        w.arm(0);
        assert!(status_line(&w).ends_with("点纸面盖「引首章」"));
        w.set_source("{{");
        assert!(status_line(&w).starts_with("源文本有误"));
    }

    #[test]
    fn the_paper_fits_beside_the_editor_for_every_sample() {
        let (paper_w, paper_h) = Workspace::sample().paper_size();
        let scale = display_scale(paper_w);
        assert!(scale <= SCALE && paper_w * scale <= PAPER_MAX_PX + 1e-3);
        assert!(paper_h * scale < 760.0, "{paper_h}");
    }

    #[test]
    fn status_line_follows_sample_switching_and_the_keben_preset() {
        let mut w = Workspace::open(Sample::TongjianXu);
        assert_eq!(status_line(&w), "刻本 · 共 2 叶 · 印 3 方");
        w.set_preset(Preset::Baiwen);
        assert_eq!(status_line(&w), "影刻白文本 · 共 2 叶 · 印 0 方");
        w.open_sample(Sample::TongjianJuan1);
        assert_eq!(status_line(&w), "刻本 · 共 2 叶 · 印 3 方");
        w.set_caret(10, 0);
        assert!(
            locate_line(&w).starts_with("定位：第 1 叶 · "),
            "{}",
            locate_line(&w)
        );
        w.open_sample(Sample::Xinjing);
        assert_eq!(status_line(&w), "古籍批校本 · 共 2 叶 · 印 3 方");
        assert_eq!(locate_line(&w), "定位：点纸面上的字，或在左侧移动光标");
    }

    #[test]
    fn locate_line_names_the_leaf_char_and_source_line() {
        let mut w = Workspace::sample();
        assert_eq!(locate_line(&w), "定位：点纸面上的字，或在左侧移动光标");
        // 第 9 行（从 0 起第 8 行）开头是「觀」
        w.set_caret(8, 0);
        assert_eq!(locate_line(&w), "定位：第 1 叶 · 「觀」 · 源文本第 9 行");
    }
}
