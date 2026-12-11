//! 誊录（Tenglu）· 应用外壳：左文右纸。
//!
//! - **左侧**：源文本编辑器（NSH `Editor`：现代文本 + 轻量标记），支持源码语法高亮与「富文本 / 源码」两种呈现，每次改动立即交给引擎重排；
//!   编辑工具栏可撤销 / 重做 / 查找，并把选区或当前行写成誊录标记（篇题、夹注、校改、批注等）。
//! - **双向定位**：点纸面上的字，编辑器光标跳到它在源文本里的位置并滚到那一行；
//!   编辑器光标一动，纸面翻到对应的叶、用淡琥珀底框标出那个字（规则在 [`model::Workspace::click`] /
//!   [`model::Workspace::set_caret`]）。
//! - **右侧**：整叶古籍预览（乌丝栏、版心、句读、夹注、改字、侧批 / 眉批 / 脚注、印章），
//!   文字流只读；印章这类空间元素直接在纸面上点选、落印、拖拽、缩放、调倾角。
//! - **顶栏（单行）**：左「誊录」+ 样例分段（《心經》/《通鑑・敘》/《通鑑・卷一》），
//!   中预设分段（刻本 / 批校 / 现代 / 白文），右「印匣」开关 + 唯一主按钮「导出 SVG」。
//!   切到《通鑑》自动进刻本（朱丝栏白纸楷体、三段式版心、扁平黑鱼尾、空心朱圈、书名 / 专名线），
//!   仍可切到其余三种预设对照同一文本。
//! - **案头双栏**：左栏源文本（篇名 · 字符数，可收起 / 展开），右栏微暖灰案头托出纸叶，
//!   翻叶条（‹ 第 n / m 叶 ›）就在纸叶正下方。
//! - **上下文控件，默认零噪音**：印匣面板只在点开「印匣」时出现（选印、落印提示、完成）；
//!   印章微调条（放大 / 缩小 / 左倾 / 右倾 / 撤印 / 取消选中）只在选中纸面印章时出现。
//! - **底栏（单行）**：左报错优先、否则双向定位（第 n 叶 · 「字」 · 第 k 行），
//!   右为版式 · 叶数 · 印数与导出反馈。
//!
//! - **自适应**：纸叶缩放完全由案头（`on_layout` 实测）可用宽高决定（[`fit_scale`]，上限 3 倍），
//!   放大窗口等比放大、缩小窗口等比缩小。点案头空白 = 放下手里的印、取消选中、编辑器失焦。
//! - **可拖分栏**：左栏（源文本）与案头之间有 7pt 的拖拽热区（[`clamp_source_width`]），
//!   拖动由整个窗口监听移动 / 抬起，甩出热区也不断拖；双击热区恢复默认宽度。
//! - **快捷键**（编辑器有焦点时让给编辑器）：`Esc` 一次剥一层（手里的印 → 印匣 → 选中的印 → 编辑器失焦）、
//!   `Delete` / `Backspace` 撤印、`←` `→` `[` `]` 翻叶、`Cmd/Ctrl+E` 导出 SVG。
//!
//! 交互规则都在 [`model::Workspace`]（`cargo test` 钉住），这里只负责把它画到 NSH Canvas、
//! 把事件翻译成它的方法。排版规则全在 `guji-engine` 里。

mod edit_marks;
mod icons;
pub mod model;
mod rich_view;
mod tenglu_syntax;

use std::collections::BTreeMap;
use std::rc::Rc;

use edit_marks::MarkOp;
use guji_engine::{Color, DisplayList, Item, StampBlend};
use model::{EscapeStep, Preset, ROTATE_STEP_DEG, SCALE_STEP, STAMP_BOX, Sample, Workspace};
use nsh_base::{
    Editor, EditorApi, EditorCommand, EditorDecoration, EditorPosition, EditorSearch,
    EditorSelection, editor, theme,
};
use nsh_core::canvas::{CanvasTextBaseline, Composite};
use nsh_core::element::FontAsset;
use nsh_core::geometry::{Bounds, bounds, point, size};
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use rich_view::RichView;

/// 内置字体：思源宋体 SC（SIL OFL 1.1）。
const SERIF: FontAsset = asset!("fonts/SourceHanSerifSC-Regular.woff2");

/// 纸面（引擎单位）→ 屏幕点的缩放上限。
const SCALE: f32 = 0.75;
/// 纸面在屏幕上的宽度上限（点）：左文右纸并排放得下。
const PAPER_MAX_PX: f32 = 585.0;
/// 纸面在屏幕上的高度上限（点）：默认窗口（1100×780）里，顶栏、底栏、纸下翻叶条、印匣面板与印章检视条同时出现时的余量。
const PAPER_MAX_H_PX: f32 = 490.0;
/// 源文本栏宽度：默认取主区宽的约三成四；用户拖过后以拖定的为准。
/// 下限 220pt；上限留给案头至少 360pt（但上限本身不低于 260pt，窗口极窄时两侧仍可用）。
const SOURCE_MIN_PX: f32 = 220.0;
const SOURCE_FLOOR_MAX_PX: f32 = 260.0;
const DESK_MIN_PX: f32 = 360.0;
const SOURCE_DEFAULT_RATIO: f32 = 0.34;
/// 主区还没量到宽（首帧）时的源文本栏宽度。
const SOURCE_FALLBACK_PX: f32 = 360.0;
/// 左右栏之间拖拽热区的宽度（点）；内里只画 1pt 细线。
const SPLIT_HANDLE_PX: f32 = 7.0;
/// 案头里纸叶按视口自适应：左右各留的边距（点），纸框左右边线另加 [`PAPER_FRAME_BORDER`]。
const DESK_PAD_X: f32 = 24.0;
/// 案头里纸叶（连同翻叶条）上下各留的边距（点）。
const DESK_PAD_Y: f32 = 24.0;
/// 纸框 1pt 边线，上下 / 左右各一条。
const PAPER_FRAME_BORDER: f32 = 2.0;
/// 纸叶与翻叶条之间的间距（点），即 `gap_3`。
const LEAF_GAP_Y: f32 = 12.0;
/// 翻叶条高度（点）：箭头 `py_1` 上下各 4pt + 16pt 字号的行高。
const PAGER_H: f32 = 32.0;
/// 自适应缩放的上限：只防极端大屏下把纸叶放成一面墙；日常由案头实际宽高决定，不会撞到它。
const FIT_MAX: f32 = 3.0;
/// 自适应缩放的下限：窗口再小也不小于它（案头自己滚动）。
const FIT_MIN: f32 = 0.4;

/// 屏幕缩放：纸面取全部样例里最大的一张（《通鑑》刻本更宽），整体等比缩到宽高上限以内。
pub fn display_scale(paper_w: f32, paper_h: f32) -> f32 {
    SCALE
        .min(PAPER_MAX_PX / paper_w)
        .min(PAPER_MAX_H_PX / paper_h)
}
/// 源文本栏宽度的合法区间 `(min, max)`：主区总宽 `main_w` 里，案头至少留 [`DESK_MIN_PX`]。
pub fn source_bounds(main_w: f32) -> (f32, f32) {
    let max = (main_w - DESK_MIN_PX - SPLIT_HANDLE_PX)
        .max(SOURCE_FLOOR_MAX_PX)
        .max(SOURCE_MIN_PX);
    (SOURCE_MIN_PX, max)
}

/// 把想要的源文本栏宽度夹进 [`source_bounds`]。
pub fn clamp_source_width(want: f32, main_w: f32) -> f32 {
    let (min, max) = source_bounds(main_w);
    want.clamp(min, max)
}

/// 源文本栏当前该有多宽：用户拖定的（随窗口夹紧）；没拖过就取主区的默认比例；
/// 主区还没量到宽（`main_w` 为 0，首帧）就取固定值。
pub fn source_width(chosen: Option<f32>, main_w: f32) -> f32 {
    if main_w <= 0.0 {
        return chosen.unwrap_or(SOURCE_FALLBACK_PX);
    }
    clamp_source_width(chosen.unwrap_or(main_w * SOURCE_DEFAULT_RATIO), main_w)
}

/// 视口自适应：案头（右栏）可用的宽高 → 纸面缩放。
/// 纸叶连同下方翻叶条一起算高度，四周只留 [`DESK_PAD_X`] / [`DESK_PAD_Y`] 的边距；
/// 印匣面板、印章检视条只在真的打开时才占高度（`panels_y`，含它们与相邻内容的间距），
/// 没打开时不再预留。专注预览的「展开源码」浮在左上角，不占高度。
/// 还没量到案头（`avail_*` 为 0，首帧）就回退到 [`display_scale`] 的默认窗口缩放。
pub fn fit_scale(avail_w: f32, avail_h: f32, paper_w: f32, paper_h: f32, panels_y: f32) -> f32 {
    if avail_w <= 0.0 || avail_h <= 0.0 {
        return display_scale(paper_w, paper_h);
    }
    let room_x = avail_w - 2.0 * DESK_PAD_X - PAPER_FRAME_BORDER;
    let room_y =
        avail_h - 2.0 * DESK_PAD_Y - PAPER_FRAME_BORDER - LEAF_GAP_Y - PAGER_H - panels_y.max(0.0);
    FIT_MAX
        .min(room_x / paper_w)
        .min(room_y / paper_h)
        .max(FIT_MIN)
}

/// 朱、淡墨、纸色。朱与淡墨不占字格，固定色不随主题走；纸色取侧车 `page.paper.color`。
const VERMILION: u32 = 0xc0392b;
const MUTED: u32 = 0x8a8178;
const CRIMSON: u32 = 0x8f252c;
const HAIRLINE: u32 = 0xcdc6bc;
const INK: u32 = 0x1b1612;
/// 刻本与《心經》各预设：系统楷体（macOS 自带「楷體-繁」）；纸色由 `Workspace::paper()` 定。
const KAISHU: &str = "Kaiti TC";
/// 双向定位的高亮底框：淡琥珀，半透明，压在字下面。
const AMBER: u32 = 0xf0b429;
const HIGHLIGHT_ALPHA: f32 = 0.35;
/// 界面底色：案头（微暖灰 / 深石色）、分段槽、选中格、纸叶外缘；主按钮朱色实心。
const DESK: AdaptiveColor = AdaptiveColor::rgb(0xe9e4d9, 0x1c1a17);
const TRACK: AdaptiveColor = AdaptiveColor::rgb(0xefebe3, 0x2a2723);
const PILL: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x45403a);
const PAPER_EDGE: AdaptiveColor = AdaptiveColor::rgb(0xd3ccbe, 0x3b3731);
const VERMILION_FILL: AdaptiveColor = AdaptiveColor::rgb(VERMILION, 0xd0493a);
/// 主按钮悬停 / 按下：朱色一层比一层沉。
const VERMILION_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xa93226, 0xe0594a);
const VERMILION_PRESS: AdaptiveColor = AdaptiveColor::rgb(0x922b21, 0xb53d2f);
/// 次级控件悬停 / 按下：比分段槽再深一点的暖灰。
const SOFT_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xe6e1d6, 0x35312c);
/// 圆角韵律：小件（芯片 / 翻叶箭头）4，分段格 5，面板 / 主按钮 6，分段槽 7。
const RADIUS_CHIP: f32 = 4.0;
const RADIUS_ITEM: f32 = 5.0;
const RADIUS_PANEL: f32 = 6.0;
const RADIUS_TRACK: f32 = 7.0;
/// 字号层级：品牌 18，翻叶箭头 16，界面 12，元信息 / 状态 11。
const TEXT_BRAND: f32 = 18.0;
const TEXT_UI: f32 = 12.0;
const TEXT_META: f32 = 11.0;

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import from
/// `app/native` (`README.md`, "Adding a TSX entry").
#[native_module("app/native")]
fn native(registry: &mut Registry) {
    registry.assets(assets!());
    registry.register::<App>();
}

/// 一个带细边的小按钮，只用在上下文条里（印匣选印、印章微调）；`on` 时朱色描边。
fn chip(label: String, on: bool) -> View {
    chip_icon(label, None, on)
}

fn chip_icon(label: String, icon: Option<(ImageAsset, AdaptiveColor)>, on: bool) -> View {
    let border = if on {
        AdaptiveColor::from(Hsla::from(rgb(VERMILION)))
    } else {
        theme().border
    };
    let mut row = view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_3()
        .py_1()
        .rounded(px(RADIUS_CHIP))
        .border_1()
        .cursor_pointer()
        .hover(|s| s.bg(TRACK))
        .active(|s| s.bg(SOFT_HOVER))
        .border_color(border);
    if let Some((asset, tint)) = icon {
        row = row.child(icons::ui_icon(asset, 12.0, tint));
    }
    row.child(text(label).text_size(px(TEXT_UI)).font_family(SERIF.family))
}

/// 无框的轻量按钮：悬在条上的次要操作（完成 / 取消选中 / 收起源码）。
#[allow(dead_code)]
fn ghost(label: &str) -> View {
    ghost_icon(label, None)
}

fn ghost_icon(label: &str, icon: Option<(ImageAsset, AdaptiveColor)>) -> View {
    let mut row = view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py_1()
        .rounded(px(RADIUS_CHIP))
        .cursor_pointer()
        .hover(|s| s.bg(TRACK))
        .active(|s| s.bg(SOFT_HOVER));
    if let Some((asset, tint)) = icon {
        row = row.child(icons::ui_icon(asset, 12.0, tint));
    }
    row.child(
        text(label.to_owned())
            .text_size(px(TEXT_UI))
            .font_family(SERIF.family)
            .text_color(move || theme().muted_foreground),
    )
}

/// 分段控件的一格：选中是柔和实心底 + 正色字，其余只是淡字。
#[allow(dead_code)]
fn segment_item(label: &str, on: impl Fn() -> bool + Copy + 'static) -> View {
    segment_item_icon(label, None, on)
}

fn segment_item_icon(
    label: &str,
    icon: Option<ImageAsset>,
    on: impl Fn() -> bool + Copy + 'static,
) -> View {
    let mut row = view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_3()
        .py_1()
        .rounded(px(RADIUS_ITEM))
        .cursor_pointer()
        .hover(|s| s.bg(SOFT_HOVER))
        .bg(move || {
            if on() {
                PILL
            } else {
                AdaptiveColor::TRANSPARENT
            }
        });
    if let Some(asset) = icon {
        row = row.child(icons::ui_icon(
            asset,
            12.0,
            AdaptiveColor::rgb(INK, 0xe8e2d8),
        ));
    }
    row.child(
        text(label.to_owned())
            .text_size(px(TEXT_UI))
            .font_family(SERIF.family)
            .text_color(move || {
                if on() {
                    theme().foreground
                } else {
                    theme().muted_foreground
                }
            }),
    )
}

/// 分段控件的底槽：一块微暖的圆角槽托住几格。
fn segment_track() -> View {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .p_1()
        .rounded(px(RADIUS_TRACK))
        .bg(TRACK)
}

/// 翻叶箭头：纸叶下方居中；到头了淡出（仍可按，什么也不发生）。
fn pager_arrow(name: &str, icon: ImageAsset, faded: impl Fn() -> bool + 'static) -> View {
    view()
        .px_2()
        .py_1()
        .rounded(px(RADIUS_CHIP))
        .cursor_pointer()
        .hover(|s| s.bg(TRACK))
        .active(|s| s.bg(SOFT_HOVER))
        .label(name.to_owned())
        .opacity(move || if faded() { 0.3_f32 } else { 1.0 })
        .child(icons::ui_icon(
            icon,
            14.0,
            AdaptiveColor::rgb(INK, 0xe8e2d8),
        ))
}

/// 工具栏上的一枚：图标 + 短中文，悬停有说明。
fn tool_btn(label: &str, tip: &str, icon: ImageAsset) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py_1()
        .rounded(px(RADIUS_CHIP))
        .cursor_pointer()
        .hover(|s| s.bg(TRACK))
        .active(|s| s.bg(SOFT_HOVER))
        .label(format!("{label}：{tip}"))
        .tooltip(
            text(format!("{label} · {tip}"))
                .text_size(px(TEXT_META))
                .font_family(SERIF.family),
        )
        .child(icons::ui_icon(
            icon,
            12.0,
            AdaptiveColor::rgb(INK, 0xe8e2d8),
        ))
        .child(
            text(label.to_owned())
                .text_size(px(TEXT_META))
                .font_family(SERIF.family)
                .text_color(move || theme().muted_foreground),
        )
}

fn tool_sep() -> View {
    view().w(px(1.0)).h(px(14.0)).bg(PAPER_EDGE).mx_1()
}

/// 源文本栏的篇名行：篇名 · 字符数。
pub fn source_meta(w: &Workspace) -> String {
    let chars = w.source().chars().filter(|c| !c.is_whitespace()).count();
    format!("{} · {chars} 字符", w.current_sample().title())
}

/// 导出完成后的底栏短反馈。
pub fn export_note(
    result: &std::io::Result<Vec<std::path::PathBuf>>,
    dir: &std::path::Path,
) -> String {
    match result {
        Ok(files) => format!("已导出 {} 个文件到 {}", files.len(), dir.display()),
        Err(e) => format!("导出失败：{e}"),
    }
}

/// 印匣面板里的提示：当前版式不盖印 / 已选印 / 还没选印。
pub fn tray_hint(w: &Workspace) -> &'static str {
    if !w.preset().shows_stamps() {
        "当前版式不显示印章，请切到刻本、批校或白文"
    } else if w.armed().is_some() {
        "点击纸面落印"
    } else {
        "选一方印，再点纸面落印"
    }
}

/// 选中印章的检视条文字：编号 · 尺寸 · 倾角。
pub fn inspector_text(w: &Workspace) -> String {
    match w.selected() {
        Some(s) => format!(
            "选中 {} · {:.1} em · {:+.1}°",
            s.id, s.width_em, s.rotation_deg
        ),
        None => String::new(),
    }
}

/// The application's root component.
#[component]
pub fn App() -> impl IntoElement {
    let ws = signal(Workspace::sample());
    tenglu_syntax::register();
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum EditMode {
        Source,
        Rich,
    }
    let edit_mode = signal(EditMode::Source);
    // `set_value` 整篇替换会把装饰随编辑挪走；替换之后加一，让装饰按新文本重新算。
    let deco_rev = signal(0u32);
    // 工具栏「查找」：有选区时用选区作查询，再 FindNext；无选区时在已有查询上继续找。
    let find_query = signal(String::new());
    let rich = signal(RichView::from_source(
        &ws.with_untracked(|w| w.source().to_owned()),
    ));
    // 拖拽中的上一点（纸面坐标）；None = 没在拖
    let drag = signal(None::<(f32, f32)>);
    // 底栏右侧的操作反馈（导出结果）
    let status = signal(String::new());
    // 印匣面板是否展开；源文本栏是否展开
    let tray = signal(false);
    let source_open = signal(true);
    // 主行（左栏 + 分隔条 + 案头）量到的总宽；用户拖定的源文本栏宽（None = 默认比例）；
    // 拖动中：按下时的 (指针 x, 栏宽)；刚拖完（吞掉随后落在案头上的那一下）。
    let main_w = signal(0.0_f32);
    let split_w = signal(None::<f32>);
    let split_drag = signal(None::<(f32, f32)>);
    let split_moved = signal(false);
    let just_dragged = signal(false);
    // 拖完：收尾，并记下「刚拖过」好让随后落在案头上的那一下不当成点空白
    let finish_drag = move || {
        if split_drag.get_untracked().is_some() {
            split_drag.set(None);
            if split_moved.get_untracked() {
                just_dragged.set(true);
            }
        }
    };
    let source_px = move || source_width(split_w.get(), main_w.get());
    let uris: Rc<BTreeMap<String, String>> = Rc::new(ws.with_untracked(|w| {
        w.assets()
            .iter()
            .map(|(k, v)| (k.clone(), model::svg_data_uri(v)))
            .collect()
    }));
    let (paper_w, paper_h) = ws.with_untracked(|w| w.paper_size());
    // 案头（右栏）量到的可用宽高；首帧还没量到时为 (0, 0)，纸面先按默认窗口缩放
    let desk_size = signal((0.0_f32, 0.0_f32));
    // 案头里只在打开时才出现的两块（印匣面板、印章检视条）各自量到的高度
    let tray_h = signal(0.0_f32);
    let inspector_h = signal(0.0_f32);
    // 纸面缩放随案头视口与「收起源码」而变：渲染里跟踪，事件里读当前值
    // 打开着的面板占掉的高度（各块高度 + 与纸叶之间的 LEAF_GAP_Y 间距）
    let panels_rx = move || {
        let mut y = 0.0;
        if tray.get() {
            y += tray_h.get() + LEAF_GAP_Y;
        }
        if ws.with(|w| w.selected().is_some()) {
            y += inspector_h.get() + LEAF_GAP_Y;
        }
        y
    };
    let panels_now = move || {
        let mut y = 0.0;
        if tray.get_untracked() {
            y += tray_h.get_untracked() + LEAF_GAP_Y;
        }
        if ws.with_untracked(|w| w.selected().is_some()) {
            y += inspector_h.get_untracked() + LEAF_GAP_Y;
        }
        y
    };
    let scale_rx = move || {
        let (w, h) = desk_size.get();
        fit_scale(w, h, paper_w, paper_h, panels_rx())
    };
    let source_px_now = move || source_width(split_w.get_untracked(), main_w.get_untracked());
    let scale_now = move || {
        let (w, h) = desk_size.get_untracked();
        fit_scale(w, h, paper_w, paper_h, panels_now())
    };
    // 左侧源文本编辑器的 API：切样例时换文本，右 → 左时挪光标、滚动、聚焦
    let ed = component_ref::<Editor>();

    // ── 顶栏：左 品牌 + 样例分段；中 预设分段；右 印匣开关 + 主按钮 ──
    let samples = segment_track().children(Sample::ALL.map(move |sample| {
        segment_item_icon(sample.label(), Some(icons::SAMPLE), move || {
            ws.with(|w| w.current_sample() == sample)
        })
        .on_press(move || {
            if ws.with_untracked(|w| w.current_sample() == sample) {
                return;
            }
            ws.update(|w| w.open_sample(sample));
            status.set(String::new());
            let view = RichView::from_source(sample.source());
            rich.set(view.clone());
            if let Some(api) = ed.api::<EditorApi>() {
                let text = match edit_mode.get_untracked() {
                    EditMode::Source => sample.source().to_owned(),
                    EditMode::Rich => view.display.clone(),
                };
                api.set_value(text);
                deco_rev.update(|n| *n += 1);
                api.set_selections(vec![EditorSelection::caret(EditorPosition::new(0, 0))]);
                api.scroll_to_line(0);
            }
        })
    }));

    let presets = segment_track().children(Preset::ALL.map(move |preset| {
        let icon = match preset {
            Preset::Keben => icons::PRESET_BLOCK,
            Preset::Annotated => icons::PRESET_ANNOTATE,
            Preset::Modern => icons::PRESET_MODERN,
            Preset::Baiwen => icons::PRESET_PLAIN,
        };
        segment_item_icon(preset.short_label(), Some(icon), move || {
            ws.with(|w| w.preset() == preset)
        })
        .on_press(move || {
            ws.update(|w| w.set_preset(preset));
            status.set(String::new());
        })
    }));

    let tray_toggle = view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_3()
        .py_1()
        .rounded(px(RADIUS_ITEM))
        .cursor_pointer()
        .hover(|s| s.bg(SOFT_HOVER))
        .bg(move || {
            if tray.get() {
                TRACK
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .child(icons::ui_icon(
            icons::SEAL_TRAY,
            13.0,
            AdaptiveColor::rgb(INK, 0xe8e2d8),
        ))
        .child(
            text("印匣")
                .text_size(px(TEXT_UI))
                .font_family(SERIF.family)
                .text_color(move || {
                    if tray.get() {
                        theme().foreground
                    } else {
                        theme().muted_foreground
                    }
                }),
        )
        .on_press(move || {
            if tray.get_untracked() {
                tray.set(false);
                ws.update(|w| w.disarm());
            } else {
                tray.set(true);
            }
        });

    let export_now = move || {
        let dir = export_dir();
        let result = ws.with_untracked(|w| w.export_all(&dir));
        status.set(export_note(&result, &dir));
    };
    let export = view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_4()
        .py_1()
        .rounded(px(RADIUS_PANEL))
        .cursor_pointer()
        .bg(VERMILION_FILL)
        .hover(|s| s.bg(VERMILION_HOVER))
        .active(|s| s.bg(VERMILION_PRESS))
        .child(icons::ui_icon(
            icons::EXPORT,
            13.0,
            AdaptiveColor::rgb(0xffffff, 0xffffff),
        ))
        .child(
            text("导出 SVG")
                .text_size(px(TEXT_UI))
                .font_family(SERIF.family)
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(0xffffff)),
        )
        .on_press(export_now);

    let header = view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .px_4()
        .py_2()
        .bg(move || theme().background)
        .border_b_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            image(icons::LOGO)
                                .w(px(22.0))
                                .h(px(22.0))
                                .rounded(px(4.0))
                                .flex_shrink_0(),
                        )
                        .child(
                            text("誊录")
                                .font_family(SERIF.family)
                                .text_size(px(TEXT_BRAND)),
                        ),
                )
                .child(samples),
        )
        .child(presets)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(tray_toggle)
                .child(export),
        );

    // 把选区 / 当前行变成源文本标记，再刷新编辑器与预览（富文本坐标先映回源码）。
    let apply_mark_op = move |op: MarkOp| {
        let Some(api) = ed.api::<EditorApi>() else {
            return;
        };
        let sels = api.selections();
        let Some(sel) = sels.last() else {
            return;
        };
        let mode = edit_mode.get_untracked();
        let source = ws.with_untracked(|w| w.source().to_owned());
        let (src_start, src_end) = match mode {
            EditMode::Source => {
                let a = model::position_to_offset(&source, sel.anchor.line, sel.anchor.column);
                let b = model::position_to_offset(&source, sel.head.line, sel.head.column);
                (a.min(b), a.max(b))
            }
            EditMode::Rich => {
                let view = rich.get_untracked();
                let a =
                    model::position_to_offset(&view.display, sel.anchor.line, sel.anchor.column);
                let b = model::position_to_offset(&view.display, sel.head.line, sel.head.column);
                let (a, b) = (a.min(b), a.max(b));
                (
                    view.display_offset_to_source(a),
                    view.display_offset_to_source(b),
                )
            }
        };
        let result = edit_marks::apply_mark(&source, src_start, src_end, op);
        ws.update(|w| w.set_source(&result.source));
        let view = RichView::from_source(&result.source);
        rich.set(view.clone());
        match mode {
            EditMode::Source => {
                api.set_value(result.source.clone());
                let (l1, c1) = model::offset_to_position(&result.source, result.caret_start);
                let (l2, c2) = model::offset_to_position(&result.source, result.caret_end);
                api.set_selections(vec![EditorSelection::new(
                    EditorPosition::new(l1, c1),
                    EditorPosition::new(l2, c2),
                )]);
            }
            EditMode::Rich => {
                api.set_value(view.display.clone());
                deco_rev.update(|n| *n += 1);
                let d1 = view.source_offset_to_display(result.caret_start);
                let d2 = view.source_offset_to_display(result.caret_end);
                let (l1, c1) = model::offset_to_position(&view.display, d1);
                let (l2, c2) = model::offset_to_position(&view.display, d2);
                api.set_selections(vec![EditorSelection::new(
                    EditorPosition::new(l1, c1),
                    EditorPosition::new(l2, c2),
                )]);
            }
        }
        api.focus();
    };

    // ── 左栏：源文本稿纸（篇名 · 字符数 + 收起；编辑器撑满） ──
    let source_column = when(
        move || source_open.get(),
        move || {
            let editor_el = editor()
                .component_ref(&ed)
                .default_value(ws.with_untracked(|w| w.source().to_owned()))
                .search(move || {
                    let q = find_query.get();
                    if q.is_empty() {
                        None
                    } else {
                        Some(EditorSearch::new(q))
                    }
                })
                .language(move || match edit_mode.get() {
                    EditMode::Source => SharedString::from(tenglu_syntax::LANG_SOURCE),
                    EditMode::Rich => SharedString::from(tenglu_syntax::LANG_RICH),
                })
                .decorations(move || {
                    let rev = deco_rev.get();
                    let mut out = if edit_mode.get() == EditMode::Rich {
                        rich.with(|v| v.decorations())
                    } else {
                        Vec::<EditorDecoration>::new()
                    };
                    // 装饰列表与上次相等时不会重新解析位置；整篇替换后靠这个空装饰让列表变化，
                    // 促使编辑器按当前文本重新解析。
                    if rev % 2 == 1 {
                        out.push(EditorDecoration::default());
                    }
                    out
                })
                .line_numbers(move || edit_mode.get() == EditMode::Source)
                .font_family(SERIF.family)
                .font_size(Points(14.0))
                .line_height(Points(22.0))
                .soft_wrap(true)
                .folding(false)
                .auto_close(false)
                .auto_indent(false)
                .indent_guides(false)
                .accessibility_label("源文本")
                .on_change(move |written: &SharedString| {
                    match edit_mode.get_untracked() {
                        EditMode::Source => {
                            ws.update(|w| w.set_source(written));
                            rich.set(RichView::from_source(written));
                        }
                        EditMode::Rich => {
                            let current = rich.get_untracked();
                            if let Some(source) = current.apply_display(written) {
                                ws.update(|w| w.set_source(&source));
                                rich.set(RichView::from_source(&source));
                            } else {
                                // 写回失败：恢复投影，避免弄丢标记
                                if let Some(api) = ed.api::<EditorApi>() {
                                    api.set_value(current.display.clone());
                                    deco_rev.update(|n| *n += 1);
                                }
                            }
                        }
                    }
                })
                .on_selection_change(move |selections: &Vec<EditorSelection>| {
                    if let Some(sel) = selections.last() {
                        match edit_mode.get_untracked() {
                            EditMode::Source => {
                                ws.update(|w| w.set_caret(sel.head.line, sel.head.column));
                            }
                            EditMode::Rich => {
                                let view = rich.get_untracked();
                                let disp_off = model::position_to_offset(
                                    &view.display,
                                    sel.head.line,
                                    sel.head.column,
                                );
                                let src_off = view.display_offset_to_source(disp_off);
                                ws.update(|w| {
                                    let (line, column) =
                                        model::offset_to_position(w.source(), src_off);
                                    w.set_caret(line, column);
                                });
                            }
                        }
                    }
                })
                .size_full();
            view()
                .w(move || px(source_px()))
                .flex_shrink_0()
                .min_w(px(0.0))
                .flex_col()
                .bg(move || theme().background)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_1()
                        .child(
                            text(move || ws.with(source_meta))
                                .text_size(px(TEXT_META))
                                .text_color(move || theme().muted_foreground),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .child(
                                    segment_track().children([
                                        segment_item_icon(
                                            "源码",
                                            Some(icons::SOURCE_MODE),
                                            move || edit_mode.get() == EditMode::Source,
                                        )
                                        .on_press(
                                            move || {
                                                if edit_mode.get_untracked() == EditMode::Source {
                                                    return;
                                                }
                                                edit_mode.set(EditMode::Source);
                                                if let Some(api) = ed.api::<EditorApi>() {
                                                    let src = ws
                                                        .with_untracked(|w| w.source().to_owned());
                                                    api.set_value(src);
                                                }
                                            },
                                        ),
                                        segment_item_icon(
                                            "富文本",
                                            Some(icons::RICH_MODE),
                                            move || edit_mode.get() == EditMode::Rich,
                                        )
                                        .on_press(
                                            move || {
                                                if edit_mode.get_untracked() == EditMode::Rich {
                                                    return;
                                                }
                                                let view = RichView::from_source(
                                                    &ws.with_untracked(|w| w.source().to_owned()),
                                                );
                                                rich.set(view.clone());
                                                edit_mode.set(EditMode::Rich);
                                                if let Some(api) = ed.api::<EditorApi>() {
                                                    api.set_value(view.display);
                                                    deco_rev.update(|n| *n += 1);
                                                }
                                            },
                                        ),
                                    ]),
                                )
                                .child(
                                    ghost_icon(
                                        "收起源码",
                                        Some((icons::COLLAPSE, AdaptiveColor::rgb(INK, 0xe8e2d8))),
                                    )
                                    .on_press(move || source_open.set(false)),
                                ),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .border_b_1()
                        .border_color(move || theme().border)
                        .bg(move || theme().background)
                        .child(tool_btn("撤销", "撤销上一步编辑", icons::UNDO).on_press(
                            move || {
                                if let Some(api) = ed.api::<EditorApi>() {
                                    api.run(EditorCommand::Undo);
                                    api.focus();
                                }
                            },
                        ))
                        .child(tool_btn("重做", "重做已撤销的编辑", icons::REDO).on_press(
                            move || {
                                if let Some(api) = ed.api::<EditorApi>() {
                                    api.run(EditorCommand::Redo);
                                    api.focus();
                                }
                            },
                        ))
                        .child(
                            tool_btn("查找", "用选区查找下一处；无选区则继续", icons::FIND)
                                .on_press(move || {
                                    if let Some(api) = ed.api::<EditorApi>() {
                                        let selected = api.selected_text();
                                        if !selected.is_empty() {
                                            find_query.set(selected);
                                        }
                                        if find_query.with_untracked(|q| !q.is_empty()) {
                                            api.run(EditorCommand::FindNext);
                                        }
                                        api.focus();
                                    }
                                }),
                        )
                        .child(tool_sep())
                        .child(
                            tool_btn("篇题", "整行写成 # 篇题", icons::HEADING)
                                .on_press(move || apply_mark_op(MarkOp::Heading)),
                        )
                        .child(
                            tool_btn("二级", "整行写成 ## 二级篇题", icons::SUBHEADING)
                                .on_press(move || apply_mark_op(MarkOp::Subheading)),
                        )
                        .child(
                            tool_btn("落款", "整行写成 > 落款", icons::COLOPHON)
                                .on_press(move || apply_mark_op(MarkOp::Colophon)),
                        )
                        .child(
                            tool_btn("注释", "整行写成 % 注释", icons::COMMENT)
                                .on_press(move || apply_mark_op(MarkOp::Comment)),
                        )
                        .child(tool_sep())
                        .child(
                            tool_btn("夹注", "把选区包成 {{小字}}", icons::JIAZHU)
                                .on_press(move || apply_mark_op(MarkOp::Jiazhu)),
                        )
                        .child(
                            tool_btn("校改", "把选区写成 [原>改]", icons::REVISION)
                                .on_press(move || apply_mark_op(MarkOp::Revision)),
                        )
                        .child(
                            tool_btn("增补", "写成 [>增]", icons::ADDITION)
                                .on_press(move || apply_mark_op(MarkOp::Addition)),
                        )
                        .child(
                            tool_btn("删除", "写成 [删>]", icons::DELETION)
                                .on_press(move || apply_mark_op(MarkOp::Deletion)),
                        )
                        .child(tool_sep())
                        .child(
                            tool_btn("侧批", "在选区后插入 {侧:}", icons::SIDE_NOTE)
                                .on_press(move || apply_mark_op(MarkOp::SideNote)),
                        )
                        .child(
                            tool_btn("眉批", "在选区后插入 {眉N:}", icons::HEAD_NOTE)
                                .on_press(move || apply_mark_op(MarkOp::HeadNote)),
                        )
                        .child(
                            tool_btn("脚注", "在选区后插入 {脚N:}", icons::FOOT_NOTE)
                                .on_press(move || apply_mark_op(MarkOp::FootNote)),
                        )
                        .child(
                            tool_btn("专名", "把选区包成 _专名_", icons::PROPER_NAME)
                                .on_press(move || apply_mark_op(MarkOp::ProperName)),
                        )
                        .child(
                            tool_btn("书名", "把选区包成 《书名》", icons::BOOK_TITLE)
                                .on_press(move || apply_mark_op(MarkOp::BookTitle)),
                        ),
                )
                .child(
                    view()
                        .test_id("source")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_hidden()
                        .child(editor_el),
                )
        },
    );

    // ── 右栏：案头阅览台（微暖灰底托纸叶；印匣面板在上，翻叶与印章检视在纸下） ──
    // 专注预览的「展开源码」浮在案头左上角，不占高度，纸叶仍按整个案头居中、尽量放大
    let expand_row = when(
        move || !source_open.get(),
        move || {
            view().absolute().top_0().left_0().child(
                ghost_icon(
                    "展开源码",
                    Some((icons::EXPAND, AdaptiveColor::rgb(INK, 0xe8e2d8))),
                )
                .on_press(move || source_open.set(true)),
            )
        },
    );

    let tray_panel = when(
        move || tray.get(),
        move || {
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .mt_3()
                .flex_shrink_0()
                .on_layout(move |b: &Bounds<Points>| {
                    let h = b.size.height.0;
                    if tray_h.with_untracked(|v| (v - h).abs() > 0.5) {
                        tray_h.set(h);
                    }
                })
                .rounded(px(RADIUS_PANEL))
                .border_1()
                .border_color(PAPER_EDGE)
                .bg(move || theme().background)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(icons::ui_icon(
                            icons::PICK_SEAL,
                            12.0,
                            AdaptiveColor::rgb(MUTED, MUTED),
                        ))
                        .child(
                            text("选印")
                                .text_size(px(TEXT_META))
                                .text_color(move || theme().muted_foreground),
                        ),
                )
                .children(STAMP_BOX.each_ref().map(move |t| {
                    let index = STAMP_BOX.iter().position(|x| x.key == t.key).unwrap_or(0);
                    let on = ws.with(|w| w.armed().is_some_and(|a| a.key == t.key));
                    chip(t.label.to_owned(), on).on_press(move || ws.update(|w| w.arm(index)))
                }))
                .child(
                    text(move || ws.with(tray_hint))
                        .text_size(px(TEXT_META))
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    ghost_icon(
                        "完成",
                        Some((icons::DONE, AdaptiveColor::rgb(INK, 0xe8e2d8))),
                    )
                    .on_press(move || {
                        tray.set(false);
                        ws.update(|w| w.disarm());
                    }),
                )
        },
    );

    // ── 左右分隔条：7pt 热区，内里 1pt 细线；悬停 / 拖动时线变朱色 ──
    // 移动与抬起由根视图监听（甩出热区也不断拖），这里只管按下与双击复位。
    let split_handle = when(
        move || source_open.get(),
        move || {
            view()
                .test_id("split-handle")
                .label("拖动调整源码栏与预览宽度")
                .w(px(SPLIT_HANDLE_PX))
                .flex_shrink_0()
                .flex_row()
                .justify_center()
                .cursor(Cursor::ColResize)
                .bg(move || {
                    if split_drag.get().is_some() {
                        SOFT_HOVER
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .hover(|s| s.bg(SOFT_HOVER))
                .on_press_down(move |e: &PressEvent| {
                    split_moved.set(false);
                    split_drag.set(Some((e.page_position.x.0, source_px_now())));
                })
                .on_press_up(finish_drag)
                // 双击热区：恢复默认宽度
                .on_press(move |e: &PressEvent| {
                    if e.clicks >= 2 {
                        split_w.set(None);
                    }
                })
                .child(view().w(px(1.0)).h_full().bg(move || {
                    if split_drag.get().is_some() {
                        AdaptiveColor::from(Hsla::from(rgb(VERMILION)))
                    } else {
                        theme().border
                    }
                }))
        },
    );

    let paper = {
        let uris = uris.clone();
        canvas(move || ws.with(|w| paint(w, &uris, scale_rx())))
            .w(move || px(paper_w * scale_rx()))
            .h(move || px(paper_h * scale_rx()))
            .test_id("paper")
            .label(move || format!("纸叶 {:.0}%", scale_rx() * 100.0))
            .on_press(move |e: &PressEvent| {
                let scale = scale_now();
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
                    let (line, column) = match edit_mode.get_untracked() {
                        EditMode::Source => (line, column),
                        EditMode::Rich => {
                            let view = rich.get_untracked();
                            let src_off = ws.with_untracked(|w| {
                                model::position_to_offset(w.source(), line, column)
                            });
                            let disp_off = view.source_offset_to_display(src_off);
                            model::offset_to_position(&view.display, disp_off)
                        }
                    };
                    let at = EditorPosition::new(line, column);
                    api.set_selections(vec![EditorSelection::caret(at)]);
                    api.scroll_to_line(line);
                    api.focus();
                }
            })
            // 鼠标按住移动 = 拖章：第一下命中印章才算开始
            .on_mouse_move(move |e: &MouseEvent| {
                let scale = scale_now();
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
    let paper_frame = view()
        .flex_shrink_0()
        .border_1()
        .border_color(PAPER_EDGE)
        .shadow_sm()
        .child(paper);

    let pager = view()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .gap_3()
        .child(
            pager_arrow("上一叶", icons::LEAF_PREV, move || {
                ws.with(|w| w.leaf() == 0)
            })
            .on_press(move || ws.update(|w| w.prev_leaf())),
        )
        .child(
            text(move || ws.with(|w| format!("第 {} / {} 叶", w.leaf() + 1, w.leaves())))
                .text_size(px(TEXT_UI))
                .text_color(move || theme().muted_foreground),
        )
        .child(
            pager_arrow("下一叶", icons::LEAF_NEXT, move || {
                ws.with(|w| w.leaf() + 1 >= w.leaves())
            })
            .on_press(move || ws.update(|w| w.next_leaf())),
        );

    // 选中纸面印章时才出现的微调条
    let inspector = when(
        move || ws.with(|w| w.selected().is_some()),
        move || {
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap_2()
                .px_3()
                .py_2()
                .mt_3()
                .flex_shrink_0()
                .on_layout(move |b: &Bounds<Points>| {
                    let h = b.size.height.0;
                    if inspector_h.with_untracked(|v| (v - h).abs() > 0.5) {
                        inspector_h.set(h);
                    }
                })
                .rounded(px(RADIUS_PANEL))
                .border_1()
                .border_color(PAPER_EDGE)
                .bg(move || theme().background)
                .child(
                    text(move || ws.with(inspector_text))
                        .text_size(px(TEXT_META))
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    chip_icon(
                        "放大".into(),
                        Some((icons::ZOOM_IN, AdaptiveColor::rgb(INK, 0xe8e2d8))),
                        false,
                    )
                    .on_press(move || ws.update(|w| w.scale_selected(SCALE_STEP))),
                )
                .child(
                    chip_icon(
                        "缩小".into(),
                        Some((icons::ZOOM_OUT, AdaptiveColor::rgb(INK, 0xe8e2d8))),
                        false,
                    )
                    .on_press(move || ws.update(|w| w.scale_selected(1.0 / SCALE_STEP))),
                )
                .child(
                    chip_icon(
                        "左倾".into(),
                        Some((icons::ROTATE_LEFT, AdaptiveColor::rgb(INK, 0xe8e2d8))),
                        false,
                    )
                    .on_press(move || ws.update(|w| w.rotate_selected(-ROTATE_STEP_DEG))),
                )
                .child(
                    chip_icon(
                        "右倾".into(),
                        Some((icons::ROTATE_RIGHT, AdaptiveColor::rgb(INK, 0xe8e2d8))),
                        false,
                    )
                    .on_press(move || ws.update(|w| w.rotate_selected(ROTATE_STEP_DEG))),
                )
                .child(
                    chip_icon(
                        "撤印".into(),
                        Some((icons::REMOVE_SEAL, AdaptiveColor::rgb(INK, 0xe8e2d8))),
                        false,
                    )
                    .on_press(move || ws.update(|w| w.remove_selected())),
                )
                .child(
                    ghost_icon(
                        "取消选中",
                        Some((icons::DESELECT, AdaptiveColor::rgb(INK, 0xe8e2d8))),
                    )
                    .on_press(move || ws.update(|w| w.deselect())),
                )
        },
    );

    // 点案头空白：放下手里的印、取消选中，并让编辑器失焦（之后方向键才能翻叶）
    let desk = scroll()
        .flex_1()
        .min_w(px(0.0))
        .bg(DESK)
        .on_layout(move |b: &Bounds<Points>| {
            let (w, h) = (b.size.width.0, b.size.height.0);
            if desk_size.with_untracked(|d| (d.0 - w).abs() > 0.5 || (d.1 - h).abs() > 0.5) {
                desk_size.set((w, h));
            }
        })
        .child(
            view()
                .w_full()
                .min_h(move || px(desk_size.get().1))
                .flex_col()
                .items_center()
                .px_6()
                .py_6()
                .relative()
                // 新的一下按下：清掉「刚拖完」标记，之后的 on_press 才是真点空白
                .on_press_down(move || just_dragged.set(false))
                .on_press(move || {
                    // 拖完分栏、鼠标恰好在案头上抬起：不算点空白
                    if just_dragged.get_untracked() {
                        just_dragged.set(false);
                        return;
                    }
                    ws.update(|w| {
                        w.dismiss_floating();
                    });
                    if let Some(api) = ed.api::<EditorApi>() {
                        api.blur();
                    }
                })
                .child(tray_panel)
                // 纸叶上下各一块弹性空白，平分剩余高度：纸叶 + 翻叶条在案头里垂直居中；
                // 放不下时缩到 0，案头照旧可以滚动。点它们 = 点案头空白。
                .child(view().w_full().flex_1().min_h(px(0.0)))
                // 纸叶与它下方的翻叶条是一组
                .child(
                    view()
                        .flex_col()
                        .items_center()
                        .flex_shrink_0()
                        .gap_3()
                        .child(paper_frame)
                        .child(pager),
                )
                .child(
                    view()
                        .w_full()
                        .flex_1()
                        .min_h(px(0.0))
                        .test_id("desk-blank"),
                )
                .child(inspector)
                .child(expand_row),
        );

    // ── 快捷键：文本框有焦点时不抢它的键（Esc / Cmd+E 除外，它们编辑器本来不用） ──
    // Esc 一次剥一层：手里的印 → 印匣面板 → 选中的印；都没有就让编辑器失焦
    on_key_with(
        "escape",
        KeyOptions {
            when: When::Always,
            ..KeyOptions::default()
        },
        move |_| {
            let mut step = EscapeStep::Nothing;
            ws.update(|w| step = w.escape_step(tray.get_untracked()));
            match step {
                EscapeStep::Tray => tray.set(false),
                EscapeStep::Nothing => {
                    if let Some(api) = ed.api::<EditorApi>() {
                        api.blur();
                    }
                }
                EscapeStep::Armed | EscapeStep::Selection => {}
            }
        },
    );
    on_key("mod+e", move |_| export_now());
    let not_editing = KeyOptions {
        when: When::NotEditing,
        ..KeyOptions::default()
    };
    on_key_with("delete", not_editing, move |_| {
        ws.update(|w| w.remove_selected())
    });
    on_key_with("backspace", not_editing, move |_| {
        ws.update(|w| w.remove_selected())
    });
    // 翻叶方向与纸下的 ‹ › 一致：右 / ] 下一叶，左 / [ 上一叶
    for key in ["right", "]"] {
        on_key_with(key, not_editing, move |_| ws.update(|w| w.next_leaf()));
    }
    for key in ["left", "["] {
        on_key_with(key, not_editing, move |_| ws.update(|w| w.prev_leaf()));
    }

    // ── 底栏：左 报错优先的双向定位；右 版式 · 叶数 · 印数 + 操作反馈 ──
    let footer = view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .px_4()
        .py_1()
        .bg(move || theme().background)
        .border_t_1()
        .border_color(move || theme().border)
        .child(
            text(move || ws.with(footer_left))
                .text_size(px(TEXT_META))
                .truncate()
                .flex_1()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || footer_right(&ws.with(status_line), &status.get()))
                .text_size(px(TEXT_META))
                .truncate()
                .text_color(move || theme().muted_foreground),
        );

    view()
        .flex_1()
        .flex_col()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .p_safe_area()
        // 分栏拖动：整个窗口都听移动与抬起（鼠标快速甩出 7pt 热区也不断拖）
        .on_mouse_move(move |e: &MouseEvent| {
            let Some((start_x, start_w)) = split_drag.get_untracked() else {
                return;
            };
            if e.pressed_button.is_none() {
                // 在窗口外松了手：收尾
                finish_drag();
                return;
            }
            let want = clamp_source_width(
                start_w + e.page_position.x.0 - start_x,
                main_w.get_untracked(),
            );
            if split_w.with_untracked(|c| c.is_none_or(|c| (c - want).abs() > 0.5)) {
                split_moved.set(true);
                split_w.set(Some(want));
            }
        })
        .on_mouse_up(move |_: &MouseEvent| finish_drag())
        .child(header)
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .on_layout(move |b: &Bounds<Points>| {
                    let w = b.size.width.0;
                    if main_w.with_untracked(|m| (m - w).abs() > 0.5) {
                        main_w.set(w);
                    }
                })
                .child(source_column)
                .child(split_handle)
                .child(desk),
        )
        .child(footer)
}

/// 底栏左侧：报错优先，否则双向定位。
pub fn footer_left(w: &Workspace) -> String {
    match w.error() {
        Some(error) => format!("源文本有误（右侧保留上一版）：{error}"),
        None => locate_line(w),
    }
}

/// 底栏右侧：版式 · 叶数 · 印数，后接操作反馈（有才接）。
pub fn footer_right(line: &str, note: &str) -> String {
    if note.is_empty() {
        line.to_owned()
    } else {
        format!("{line} · {note}")
    }
}

/// 定位：光标对应的字在第几叶、源文本第几行；没有光标时给出提示。
pub fn locate_line(w: &Workspace) -> String {
    let (Some(spot), Some(cursor)) = (w.caret_spot(), w.cursor()) else {
        return "点纸面上的字，或在左侧移动光标".to_owned();
    };
    // 源文本写坏时版面是上一版，区间可能对不上当前文本：取不到就不报字
    let Some(ch) = w.source().get(spot.span.start..spot.span.end) else {
        return "源文本有误，暂停定位".to_owned();
    };
    let ch = ch.chars().last().unwrap_or(' ');
    let line = model::offset_to_position(w.source(), cursor).0 + 1;
    format!("第 {} 叶 · 「{ch}」 · 第 {line} 行", spot.page + 1)
}

/// 版式 · 叶数 · 印数。（报错、落印与选印提示各自有位置，不再混在这一行。）
pub fn status_line(w: &Workspace) -> String {
    let stamps: usize = w.layout().pages.iter().map(|p| p.stamps().count()).sum();
    format!(
        "{} · 共 {} 叶 · 印 {} 方",
        w.preset().label(),
        w.leaves(),
        stamps
    )
}

fn export_dir() -> std::path::PathBuf {
    // 测试或脚本可用 TENGLU_EXPORT_DIR 改导出位置
    if let Some(dir) = std::env::var_os("TENGLU_EXPORT_DIR") {
        return std::path::PathBuf::from(dir);
    }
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
        .fill_color(rgb(w.paper().rgb()))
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
    let family = if w.uses_kaishu() {
        KAISHU
    } else {
        SERIF.family
    };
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
    fn footer_left_puts_errors_before_the_locate_hint() {
        let mut w = Workspace::sample();
        assert_eq!(footer_left(&w), "点纸面上的字，或在左侧移动光标");
        w.set_source("{{");
        assert!(footer_left(&w).starts_with("源文本有误（右侧保留上一版）"));
        assert!(!status_line(&w).contains("源文本有误"));
    }

    #[test]
    fn status_line_is_only_layout_leaves_and_stamps() {
        let mut w = Workspace::sample();
        assert_eq!(status_line(&w), "刻本 · 共 1 叶 · 印 3 方");
        // 选印、选中不再混进状态行：它们在印匣面板和印章检视条里
        w.arm(0);
        assert_eq!(status_line(&w), "刻本 · 共 1 叶 · 印 3 方");
        assert_eq!(
            footer_right(&status_line(&w), ""),
            "刻本 · 共 1 叶 · 印 3 方"
        );
        assert_eq!(
            footer_right(&status_line(&w), "已导出 3 个文件到 /tmp"),
            "刻本 · 共 1 叶 · 印 3 方 · 已导出 3 个文件到 /tmp"
        );
    }

    #[test]
    fn tray_hint_follows_the_armed_seal_and_the_preset() {
        let mut w = Workspace::sample();
        assert_eq!(tray_hint(&w), "选一方印，再点纸面落印");
        w.arm(1);
        assert_eq!(tray_hint(&w), "点击纸面落印");
        w.arm(1);
        assert_eq!(tray_hint(&w), "选一方印，再点纸面落印");
        w.set_preset(Preset::Modern);
        assert!(tray_hint(&w).starts_with("当前版式不显示印章"));
    }

    #[test]
    fn disarm_and_deselect_drop_only_the_hand_and_the_selection() {
        let mut w = Workspace::sample();
        w.arm(0);
        w.disarm();
        assert!(w.armed().is_none());
        w.arm(0);
        let at = guji_engine::Point { x: 100.0, y: 100.0 };
        w.press(at);
        assert!(w.selected().is_some());
        let n = w.stamps().len();
        w.deselect();
        assert!(w.selected().is_none());
        assert_eq!(w.stamps().len(), n, "取消选中不撤印");
        assert_eq!(inspector_text(&w), "");
    }

    #[test]
    fn inspector_text_names_the_selected_seal_size_and_tilt() {
        let mut w = Workspace::sample();
        w.arm(1);
        w.press(guji_engine::Point { x: 100.0, y: 100.0 });
        let text = inspector_text(&w);
        assert!(
            text.starts_with("选中 yajiao-") && text.contains("1.8 em") && text.contains("+0.0°"),
            "{text}"
        );
        w.rotate_selected(ROTATE_STEP_DEG);
        assert!(inspector_text(&w).ends_with("+2.0°"));
    }

    #[test]
    fn source_meta_names_the_piece_and_counts_chars() {
        let mut w = Workspace::sample();
        assert!(
            source_meta(&w).starts_with("心經 · "),
            "{}",
            source_meta(&w)
        );
        w.open_sample(Sample::TongjianXu);
        assert!(source_meta(&w).starts_with("通鑑紀事本末敘 · "));
        w.set_source("a b\nc");
        assert_eq!(source_meta(&w), "通鑑紀事本末敘 · 3 字符");
    }

    #[test]
    fn export_note_reports_count_dir_and_errors() {
        let dir = std::path::Path::new("/tmp/x");
        assert_eq!(
            export_note(&Ok(vec!["a.svg".into(), "b.svg".into()]), dir),
            "已导出 2 个文件到 /tmp/x"
        );
        let err = Err(std::io::Error::other("boom"));
        assert_eq!(export_note(&err, dir), "导出失败：boom");
    }

    #[test]
    fn the_paper_fits_the_default_window_for_every_sample() {
        let (paper_w, paper_h) = Workspace::sample().paper_size();
        let scale = display_scale(paper_w, paper_h);
        assert!(scale <= SCALE);
        assert!(paper_w * scale <= PAPER_MAX_PX + 1e-3);
        assert!(paper_h * scale <= PAPER_MAX_H_PX + 1e-3);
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
            locate_line(&w).starts_with("第 1 叶 · "),
            "{}",
            locate_line(&w)
        );
        w.open_sample(Sample::Xinjing);
        assert_eq!(status_line(&w), "刻本 · 共 1 叶 · 印 3 方");
        assert_eq!(locate_line(&w), "点纸面上的字，或在左侧移动光标");
    }

    #[test]
    fn locate_line_names_the_leaf_char_and_source_line() {
        let mut w = Workspace::sample();
        assert_eq!(locate_line(&w), "点纸面上的字，或在左侧移动光标");
        // 第 9 行（从 0 起第 8 行）开头是「觀」
        w.set_caret(8, 0);
        assert_eq!(locate_line(&w), "第 1 叶 · 「觀」 · 第 9 行");
    }

    /// 纸叶之外上下要留的高度：上下边距、纸框边线、纸叶与翻叶条的间距、翻叶条。
    const LEAF_CHROME_Y: f32 = 2.0 * DESK_PAD_Y + PAPER_FRAME_BORDER + LEAF_GAP_Y + PAGER_H;

    #[test]
    fn fit_scale_falls_back_to_the_default_window_before_the_desk_is_measured() {
        let (paper_w, paper_h) = Workspace::sample().paper_size();
        assert_eq!(
            fit_scale(0.0, 0.0, paper_w, paper_h, 0.0),
            display_scale(paper_w, paper_h)
        );
        assert_eq!(
            fit_scale(0.0, 600.0, paper_w, paper_h, 40.0),
            display_scale(paper_w, paper_h)
        );
    }

    #[test]
    fn fit_scale_fills_the_desk_height_leaving_only_the_leaf_chrome_and_margins() {
        let (paper_w, paper_h) = Workspace::sample().paper_size();
        // 1200×832 窗口：案头约 785 宽、726 高。纸叶由高度决定，正好填满扣掉翻叶条与上下边距后的高度。
        let s = fit_scale(785.0, 726.0, paper_w, paper_h, 0.0);
        assert!((paper_h * s - (726.0 - LEAF_CHROME_Y)).abs() < 1e-3);
        // 左右仍留有边距，不贴边
        assert!(paper_w * s + PAPER_FRAME_BORDER <= 785.0 - 2.0 * DESK_PAD_X + 1e-3);
        // 比旧算法（扣 150 + 76）明显更大
        let old = (726.0 - 150.0 - 76.0) / paper_h;
        assert!(s > old * 1.2, "new {s} should clearly beat old {old}");
    }

    #[test]
    fn open_panels_take_their_own_height_and_shrink_the_paper() {
        let (paper_w, paper_h) = Workspace::sample().paper_size();
        let plain = fit_scale(785.0, 726.0, paper_w, paper_h, 0.0);
        let panels = 56.0 + LEAF_GAP_Y;
        let with_panels = fit_scale(785.0, 726.0, paper_w, paper_h, panels);
        assert!(with_panels < plain);
        // 面板打开时，纸叶 + 翻叶条 + 面板仍放得进案头
        assert!(paper_h * with_panels + LEAF_CHROME_Y + panels <= 726.0 + 1e-3);
    }

    #[test]
    fn fit_scale_keeps_growing_with_a_big_window_and_shrinks_back() {
        let (paper_w, paper_h) = Workspace::sample().paper_size();
        // 旧版在 1.0 / 1.2 封顶：大屏拉大窗口纸叶就不动了。现在逐档严格变大。
        let mut last = 0.0;
        for (w, h) in [
            (733.0, 708.0),
            (1000.0, 900.0),
            (1400.0, 1100.0),
            (1800.0, 1300.0),
        ] {
            let s = fit_scale(w, h, paper_w, paper_h, 0.0);
            assert!(s > last, "scale {s} at {w}x{h} should beat {last}");
            last = s;
        }
        assert!(
            last > 1.0,
            "a big window must scale past the old 1.0 cap, got {last}"
        );
        // 放得下：宽高都不溢出案头
        let s = fit_scale(1800.0, 1300.0, paper_w, paper_h, 0.0);
        assert!(paper_w * s + PAPER_FRAME_BORDER <= 1800.0 - 2.0 * DESK_PAD_X + 1e-3);
        assert!(paper_h * s + LEAF_CHROME_Y <= 1300.0 + 1e-3);
        // 缩回来就缩回来
        assert!(fit_scale(733.0, 708.0, paper_w, paper_h, 0.0) < s);
    }

    #[test]
    fn fit_scale_is_set_by_the_tighter_of_width_and_height() {
        let (paper_w, paper_h) = Workspace::sample().paper_size();
        // 又宽又矮：由高度决定
        let wide = fit_scale(3000.0, 600.0, paper_w, paper_h, 0.0);
        assert!((wide - (600.0 - LEAF_CHROME_Y) / paper_h).abs() < 1e-4);
        // 又窄又高：由宽度决定
        let tall = fit_scale(600.0, 3000.0, paper_w, paper_h, 0.0);
        assert!((tall - (600.0 - 2.0 * DESK_PAD_X - PAPER_FRAME_BORDER) / paper_w).abs() < 1e-4);
        // 极端大屏也有天花板
        assert_eq!(fit_scale(1e6, 1e6, paper_w, paper_h, 0.0), FIT_MAX);
    }

    #[test]
    fn fit_scale_shrinks_with_the_window_but_never_below_the_floor() {
        let (paper_w, paper_h) = Workspace::sample().paper_size();
        let big = fit_scale(1600.0, 1000.0, paper_w, paper_h, 0.0);
        let small = fit_scale(500.0, 500.0, paper_w, paper_h, 0.0);
        assert!(small < big);
        assert_eq!(fit_scale(100.0, 100.0, paper_w, paper_h, 0.0), FIT_MIN);
    }

    #[test]
    fn source_width_defaults_to_a_third_and_clamps_both_sides() {
        // 默认：主区宽的 34%，夹在合法区间内
        assert_eq!(source_width(None, 0.0), SOURCE_FALLBACK_PX);
        assert_eq!(source_width(Some(500.0), 0.0), 500.0);
        let w = source_width(None, 1100.0);
        assert!((w - 1100.0 * SOURCE_DEFAULT_RATIO).abs() < 1e-3);
        // 拖到最左：不小于 220
        assert_eq!(clamp_source_width(-50.0, 1100.0), SOURCE_MIN_PX);
        // 拖到最右：案头至少留 360（含分隔条）
        let (min, max) = source_bounds(1100.0);
        assert_eq!(min, SOURCE_MIN_PX);
        assert_eq!(max, 1100.0 - DESK_MIN_PX - SPLIT_HANDLE_PX);
        assert_eq!(clamp_source_width(5000.0, 1100.0), max);
        // 窗口缩小后，之前拖定的宽度随之夹紧，两侧始终可用
        assert_eq!(source_width(Some(700.0), 500.0), SOURCE_FLOOR_MAX_PX);
        // 极窄窗口：上限不低于 260，且不小于下限
        let (min, max) = source_bounds(300.0);
        assert!(max >= SOURCE_FLOOR_MAX_PX && max >= min);
        // 窗口变大：同一个拖定宽度不变（只在越界时才夹）
        assert_eq!(source_width(Some(400.0), 1600.0), 400.0);
    }
}
