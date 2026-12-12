//! 应用状态模型：左文右纸的「源文本 + 侧车印章 + 预设」，不碰任何 UI。
//!
//! 画面层（`lib.rs`）只读这里算好的 [`Workspace::layout`]，再把点击、拖拽、
//! 按钮转成这里的方法调用。所以交互规则（预设切换、翻叶、落印、拖章、
//! 缩放倾角、导出）都能在 `cargo test` 里钉住，不依赖 Canvas。
//!
//! 坐标：与引擎一致，原点在版框外缘右上角、x 向左增长；纸面上另有
//! [`PAPER_MARGINS`] 的天头地脚与左右留白，换算由 [`Workspace::to_page`] /
//! [`Workspace::to_paper`] 负责。
//!
//! 左文右纸双向定位：引擎排版时给每个字记下源文本字节区间（`DocumentLayout::source_map`）。
//! - **右 → 左**：[`Workspace::click`] 点中纸面上的字，返回它在源文本里的 `(行, 列)`，
//!   画面层据此把编辑器光标挪过去、滚到那一行并聚焦。
//! - **左 → 右**：编辑器光标一动就调 [`Workspace::set_caret`]，按光标的字节偏移找字格；
//!   字不在当前叶就翻过去，纸面用淡琥珀底框标出它（[`Workspace::highlight`]）。
//!
//! 编辑器（NSH `Editor`）的位置是「行（从 0 起）+ 行内 UTF-16 码元数」，引擎的是 UTF-8 字节偏移，
//! 换算见 [`offset_to_position`] / [`position_to_offset`]。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use guji_engine::{
    BanxinSpec, BookSpec, Color, DocumentLayout, FrameStyle, GlyphSpot, JudouStyle, LayoutOptions,
    NoteOptions, PageSpec, Point, PunctMode, RevisionMode, RulingKind, RulingSpec, Span,
    StampAnchor, StampBlend, StampSpec, parse_with_spans,
};
use guji_pdf;
use guji_svg::{
    Margins, PageLayout, SvgOptions, XUAN_PAPER, parse_overlays, parse_page_layout, render_pages,
};

/// 黄金样例《心经》：源文本、侧车与印章素材都编进应用。
pub const SAMPLE_SOURCE: &str = include_str!("../../samples/xinjing.txt");
pub const SAMPLE_SIDECAR: &str = include_str!("../../samples/xinjing.tenglu.json");
pub const SAMPLE_STAMPS: [(&str, &str); 3] = [
    (
        "stamps/yinshou.svg",
        include_str!("../../samples/stamps/yinshou.svg"),
    ),
    (
        "stamps/yajiao.svg",
        include_str!("../../samples/stamps/yajiao.svg"),
    ),
    (
        "stamps/luokuan.svg",
        include_str!("../../samples/stamps/luokuan.svg"),
    ),
];

/// 新基准（阶段 B4）：《通鑑紀事本末・敘》与卷一《三家分晉》，各两叶，侧车印章为列格对齐小印。
pub const XU_SOURCE: &str = include_str!("../../samples/tongjian-xu.txt");
pub const XU_SIDECAR: &str = include_str!("../../samples/tongjian-xu.tenglu.json");
pub const JUAN1_SOURCE: &str = include_str!("../../samples/tongjian-juan1.txt");
pub const JUAN1_SIDECAR: &str = include_str!("../../samples/tongjian-juan1.tenglu.json");
/// 《通鑑》两份样例的印章素材（与《心经》三方一起放进每个工作区，切样例不用重载）。
pub const TONGJIAN_STAMPS: [(&str, &str); 6] = [
    (
        "stamps/luling.svg",
        include_str!("../../samples/stamps/luling.svg"),
    ),
    (
        "stamps/chengzhai.svg",
        include_str!("../../samples/stamps/chengzhai.svg"),
    ),
    (
        "stamps/yang-wanli-yin.svg",
        include_str!("../../samples/stamps/yang-wanli-yin.svg"),
    ),
    (
        "stamps/jianan.svg",
        include_str!("../../samples/stamps/jianan.svg"),
    ),
    (
        "stamps/jizhong.svg",
        include_str!("../../samples/stamps/jizhong.svg"),
    ),
    (
        "stamps/yuan-shu-zhi-yin.svg",
        include_str!("../../samples/stamps/yuan-shu-zhi-yin.svg"),
    ),
];

/// 内置的三份样例：工具栏一键切换。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sample {
    /// 黄金样例《般若波羅蜜多心經》：阶段 C1 的雅墨刻本（9 列 × 20 字一叶收全经）与精修批校本。
    Xinjing,
    /// 《通鑑紀事本末・敘》（宋 楊萬里）。
    TongjianXu,
    /// 《通鑑紀事本末》卷一《三家分晉》開篇。
    TongjianJuan1,
}

impl Sample {
    pub const ALL: [Sample; 3] = [Sample::Xinjing, Sample::TongjianXu, Sample::TongjianJuan1];

    /// 导出文件名前缀。
    pub fn key(self) -> &'static str {
        match self {
            Sample::Xinjing => "xinjing",
            Sample::TongjianXu => "tongjian-xu",
            Sample::TongjianJuan1 => "tongjian-juan1",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Sample::Xinjing => "《心經》",
            Sample::TongjianXu => "《通鑑・敘》",
            Sample::TongjianJuan1 => "《通鑑・卷一》",
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Sample::Xinjing => SAMPLE_SOURCE,
            Sample::TongjianXu => XU_SOURCE,
            Sample::TongjianJuan1 => JUAN1_SOURCE,
        }
    }

    pub fn sidecar(self) -> &'static str {
        match self {
            Sample::Xinjing => SAMPLE_SIDECAR,
            Sample::TongjianXu => XU_SIDECAR,
            Sample::TongjianJuan1 => JUAN1_SIDECAR,
        }
    }

    /// 版心中段的篇名。
    pub fn title(self) -> &'static str {
        match self {
            Sample::Xinjing => "心經",
            Sample::TongjianXu => "通鑑紀事本末敘",
            Sample::TongjianJuan1 => "通鑑紀事本末卷一",
        }
    }

    pub fn is_tongjian(self) -> bool {
        !matches!(self, Sample::Xinjing)
    }

    /// 打开时的预设：三份样例一律先看刻本（《心經》是阶段 C1 的雅墨刻本，《通鑑》是 B4 朱丝栏刻本）。
    pub fn default_preset(self) -> Preset {
        Preset::Keben
    }

    /// 导出时每份样例都排全部四个预设。
    pub fn presets(self) -> &'static [Preset] {
        &Preset::ALL
    }
}

/// 正文字号（引擎单位）。侧车字号 7.5mm，1mm = 4 单位，与 `xinjing_svg` 示例一致。
pub const FONT: f32 = 30.0;
const MM: f32 = FONT / 7.5;
const TOP_MM: f32 = 32.0;
const BOTTOM_MM: f32 = 24.0;
const SIDE_MM: f32 = 14.0;

/// 纸面留白（引擎单位）：天头、地脚、左右，取侧车 `page.margins_mm`。
pub const PAPER_MARGINS: Margins = Margins {
    top: TOP_MM * MM,
    right: SIDE_MM * MM,
    bottom: BOTTOM_MM * MM,
    left: SIDE_MM * MM,
};

/// 刻本（阶段 B4）的纸面留白：天头 24mm、地脚 18mm、左右 12mm（同 `tongjian_b4_svg` 示例）。
pub const KEBEN_MARGINS: Margins = Margins {
    top: 24.0 * MM,
    right: 12.0 * MM,
    bottom: 18.0 * MM,
    left: 12.0 * MM,
};

/// 渲染预设：侧车里的三个，加阶段 B4 的「刻本」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// 刻本：朱丝栏（深绛单框 + 发丝界行）、白纸楷体、三段式版心 + 扁平墨黑鱼尾、
    /// 空心细朱圈、书名线 / 专名线、卷首题低格、二级篇题朱色 `◎`、左末列卷尾题。
    Keben,
    Modern,
    Annotated,
    Baiwen,
}

impl Preset {
    pub const ALL: [Preset; 4] = [
        Preset::Keben,
        Preset::Annotated,
        Preset::Modern,
        Preset::Baiwen,
    ];

    /// 侧车 `presets` 里的键名，也是印章 `visible_in` 用的名字。
    pub fn key(self) -> &'static str {
        match self {
            Preset::Keben => "keben",
            Preset::Modern => "modern",
            Preset::Annotated => "annotated",
            Preset::Baiwen => "baiwen",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Preset::Keben => "刻本",
            Preset::Modern => "现代整理本",
            Preset::Annotated => "古籍批校本",
            Preset::Baiwen => "影刻白文本",
        }
    }

    /// 顶栏分段控件里的短标签。
    pub fn short_label(self) -> &'static str {
        match self {
            Preset::Keben => "刻本",
            Preset::Modern => "现代",
            Preset::Annotated => "批校",
            Preset::Baiwen => "白文",
        }
    }

    /// 某份样例在这个预设下的排版选项。刻本一律是刻本体例（B4 / C1 同一组）；
    /// 《通鑑》的批校本 / 白文本借用刻本的卷首题、篇题与卷尾题体例；
    /// 《心經》的批校本 / 白文本是 C1 精修版（见 [`xinjing_options`]）。
    pub fn options_for(self, sample: Sample) -> LayoutOptions {
        let classical = |options: LayoutOptions| {
            options
                .with_heading_indent(2)
                .with_subheading(1, Some(Color::Vermilion))
                .with_colophon_indent(5)
                .with_colophon_left_end()
        };
        match (self, sample.is_tongjian()) {
            (Preset::Keben, _) => keben_options(),
            (Preset::Annotated, true) => classical(
                LayoutOptions::new(PunctMode::Judou).with_revision(RevisionMode::Annotated),
            ),
            (Preset::Baiwen, true) => classical(LayoutOptions::new(PunctMode::None)),
            (Preset::Modern, true) => LayoutOptions::new(PunctMode::Normal),
            (Preset::Modern, false) => {
                let notes = NoteOptions::all().with_rooms(TOP_MM / 7.5, BOTTOM_MM / 7.5);
                LayoutOptions::new(PunctMode::Normal)
                    .with_revision(RevisionMode::Clean)
                    .with_notes(notes.show(false, false, true))
                    .run_on()
            }
            (preset, false) => xinjing_options(preset),
        }
    }

    /// 某份样例在这个预设下的版式。《通鑑》的批校本 / 白文本沿用刻本的 9 列 × 21 字
    /// （侧车印章是列格锚点），批校本换回双边乌丝栏与双黑鱼尾版心；现代本 18 列 × 21 字无框。
    /// 《心經》的刻本 / 批校本 / 白文本共用 C1 的 9 列 × 20 字雅墨版式；现代本 16 列 × 16 字无框。
    pub fn book_for(self, sample: Sample) -> BookSpec {
        match (self, sample.is_tongjian()) {
            (Preset::Keben, true) => keben_book(sample.title()),
            (Preset::Annotated, true) => tongjian_grid_book(21)
                .with_ruling(wusi())
                .spread(BanxinSpec::new(1.4 * FONT, sample.title())),
            (Preset::Baiwen, true) => keben_book(sample.title()),
            (Preset::Modern, true) => {
                BookSpec::new(PageSpec::new(18, 21, FONT).with_column_pitch_em(1.35)).with_ruling(
                    RulingSpec::wusi(FONT)
                        .with_kind(RulingKind::None)
                        .with_frame(FrameStyle::None),
                )
            }
            (Preset::Modern, false) => modern_book(),
            (_, false) => xinjing_book(),
        }
    }

    /// 某份样例在这个预设下的纸面留白：《通鑑》刻本、《心經》刻本与白文本取 B4 / C1 基准留白
    /// （天头 24mm、地脚 18mm、左右 12mm）；其余要给批注与脚注留天头地脚（32 / 24 / 14mm）。
    pub fn margins_for(self, sample: Sample) -> Margins {
        match (self, sample.is_tongjian()) {
            (Preset::Keben, _) | (Preset::Baiwen, false) => KEBEN_MARGINS,
            _ => PAPER_MARGINS,
        }
    }

    pub fn is_keben(self) -> bool {
        matches!(self, Preset::Keben)
    }

    /// 纸色：《通鑑》刻本白纸，《心經》各预设极浅米宣纸，其余仿古纸。
    pub fn paper(self, sample: Sample) -> Paper {
        match (sample.is_tongjian(), self) {
            (true, Preset::Keben) => Paper::White,
            (false, _) => Paper::Xuan,
            _ => Paper::Antique,
        }
    }

    /// 是不是楷体：刻本都是楷体；《心經》的批校本、白文本也换楷体，只有现代整理本仍是宋体。
    pub fn kaishu(self, sample: Sample) -> bool {
        match (sample.is_tongjian(), self) {
            (true, preset) => preset.is_keben(),
            (false, Preset::Modern) => false,
            (false, _) => true,
        }
    }

    /// `show.overlays`：现代本不盖章。
    pub fn shows_stamps(self) -> bool {
        !matches!(self, Preset::Modern)
    }
}

/// 纸色。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    /// 纯白（《通鑑》刻本）
    White,
    /// 极浅米宣纸 `#faf6ee`（《心經》）
    Xuan,
    /// 仿古纸 `#f3e9d2`
    Antique,
}

impl Paper {
    pub fn rgb(self) -> u32 {
        match self {
            Paper::White => 0xffffff,
            Paper::Xuan => 0xfaf6ee,
            Paper::Antique => 0xf3e9d2,
        }
    }
}

/// 《通鑑》批校本的双边乌丝栏线宽（毫米取侧车旧值：外 0.7、内 0.25、距 1.2、界行 0.2）。
fn wusi() -> RulingSpec {
    let mut ruling = RulingSpec::wusi(FONT);
    ruling.outer_width = 0.7 * MM;
    ruling.inner_width = 0.25 * MM;
    ruling.gap = 1.2 * MM;
    ruling.line_width = 0.2 * MM;
    ruling
}

/// 每半叶 `rows` 字的 9 列刻本行款：列距 1.55em、行距 1.10em（《通鑑》B4 取 21 字，《心經》C1 取 20 字）。
fn tongjian_grid_book(rows: u32) -> BookSpec {
    let grid = PageSpec::new(9, rows, FONT)
        .with_column_pitch_em(1.55)
        .with_row_pitch_em(1.10);
    BookSpec::new(grid).with_padding(0.3 * FONT)
}

/// 《心經》C1 版式（与 `crates/svg/examples/support/xinjing_c1.rs` 同参数）：
/// 9 列 × 20 字一叶收全经，清瘦雅墨单框 + 发丝界行、三段式版心 + 扁平墨黑鱼尾。
/// 刻本、批校本、白文本共用。
pub fn xinjing_book() -> BookSpec {
    tongjian_grid_book(20)
        .with_ruling(RulingSpec::wusi_fine(FONT))
        .spread(BanxinSpec::three_section(
            1.4 * FONT,
            Sample::Xinjing.title(),
        ))
}

/// 《心經》三个版式预设的排版选项（同 `xinjing_c1.rs`）：句读都是空心细朱圈、卷首题低两格、
/// 落款在最左列；批校本另有校改显痕与侧批 / 眉批 / 脚注，白文本无标点。
pub fn xinjing_options(preset: Preset) -> LayoutOptions {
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
        Preset::Annotated => base(PunctMode::Judou)
            .with_revision(RevisionMode::Annotated)
            .with_notes(NoteOptions::all().with_rooms(TOP_MM / 7.5, BOTTOM_MM / 7.5)),
        Preset::Baiwen => base(PunctMode::None),
        _ => base(PunctMode::Judou),
    }
}

/// 刻本版式（与 `crates/svg/examples/support/tongjian_b4.rs` 同参数）：
/// 深绛单框 + 发丝界行的朱丝栏、三段式版心（中段篇名、下段小号叶码）+ 扁平墨黑鱼尾。
pub fn keben_book(title: &str) -> BookSpec {
    tongjian_grid_book(21)
        .with_ruling(RulingSpec::zhusi_fine(FONT))
        .spread(BanxinSpec::three_section(1.4 * FONT, title))
}

/// 刻本体例：空心细朱圈句读、卷首题低两格、二级篇题朱色 `◎`、左末列卷尾题、朱色书名线 / 专名线。
pub fn keben_options() -> LayoutOptions {
    LayoutOptions::new(PunctMode::Judou)
        .with_judou(JudouStyle::HollowRing)
        .with_heading_indent(2)
        .with_subheading(1, Some(Color::Vermilion))
        .with_colophon_indent(5)
        .with_colophon_left_end()
        .with_title_lines(Color::Vermilion)
}

/// 现代整理本的版式（侧车 `presets.modern.show.ruling = false, banxin = false`）：
/// 单页连续 16 列 × 16 字、列距 1.35em——与筒子页 8 + 8 列同容量，同一份《心经》仍是两叶；
/// 不画版框、界行与鱼尾版心，只留正文、夹注与地脚脚注。
pub fn modern_book() -> BookSpec {
    let grid = PageSpec::new(16, 16, FONT).with_column_pitch_em(1.35);
    BookSpec::new(grid).with_ruling(
        RulingSpec::wusi(FONT)
            .with_kind(RulingKind::None)
            .with_frame(FrameStyle::None),
    )
}

/// 印匣里的一方印：可以反复盖到纸面上。
#[derive(Debug, Clone, PartialEq)]
pub struct StampTemplate {
    pub key: &'static str,
    pub label: &'static str,
    pub asset: &'static str,
    pub size_em: f32,
}

/// 印匣：样例自带的三方印。
pub const STAMP_BOX: [StampTemplate; 3] = [
    StampTemplate {
        key: "yinshou",
        label: "引首章",
        asset: "stamps/yinshou.svg",
        size_em: 2.2,
    },
    StampTemplate {
        key: "yajiao",
        label: "压角章",
        asset: "stamps/yajiao.svg",
        size_em: 1.8,
    },
    StampTemplate {
        key: "luokuan",
        label: "落款章",
        asset: "stamps/luokuan.svg",
        size_em: 1.6,
    },
];

/// 缩放与倾角的单步与边界。
pub const SCALE_STEP: f32 = 1.1;
pub const MIN_STAMP_EM: f32 = 0.6;
pub const MAX_STAMP_EM: f32 = 6.0;
pub const ROTATE_STEP_DEG: f32 = 2.0;
pub const MAX_TILT_DEG: f32 = 30.0;

/// 当前打开的文稿从哪来。
#[derive(Debug, Clone, PartialEq)]
pub enum DocKind {
    /// 内置样例（尚未另存到用户路径）。
    Sample(Sample),
    /// 尚未落盘的空白文稿。
    Untitled,
    /// 用户磁盘上的源文本（侧车是同主名的 `*.tenglu.json`）。
    File { source_path: PathBuf },
}

/// Esc 剥掉的一层（见 [`Workspace::escape_step`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeStep {
    /// 放下了手里准备盖的印（退出落印态）。
    Armed,
    /// 该关印匣面板了（面板状态在 UI 里）。
    Tray,
    /// 取消了纸面上选中的印。
    Selection,
    /// 没有可剥的层。
    Nothing,
}

/// 左文右纸的工作区。
#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    doc: DocKind,
    /// 内置样例切换时仍用来取默认版式；用户文稿时保留最近一次样例的版式参数。
    sample: Sample,
    source: String,
    stamps: Vec<StampSpec>,
    assets: BTreeMap<String, String>,
    /// 打开 / 上次保存时的源文本快照，用来判断是否有未保存修改。
    clean_source: String,
    /// 打开 / 上次保存时的印章快照。
    clean_stamps: Vec<StampSpec>,
    /// 侧车原文；保存时用来保留非 overlays 字段。内置样例打开时带上样例侧车。
    sidecar_text: Option<String>,
    /// 上次保存 / 打开时的侧车文本；版式改动靠它标脏。
    clean_sidecar: Option<String>,
    preset: Preset,
    leaf: usize,
    selected: Option<String>,
    armed: Option<usize>,
    /// 最近一次能排出来的结果；源文本写坏时保留它，右侧不白屏
    layout: DocumentLayout,
    error: Option<String>,
    placed: usize,
    /// 编辑器光标 / 选区终点（行, UTF-16 列）；每次按当前源文本换成字节偏移
    caret: Option<(u32, u32)>,
    /// 选区起点（行, UTF-16 列）。`None` 或与 [`Self::caret`] 相同表示折叠选区，只高亮光标字。
    sel_anchor: Option<(u32, u32)>,
    /// 源文本写坏、右侧还是上一版时为真：旧版面的区间对不上新文本，不做定位
    map_stale: bool,
}

impl Workspace {
    /// 打开《心经》黄金样例。
    pub fn sample() -> Self {
        Self::open(Sample::Xinjing)
    }

    /// 打开一份内置样例：它的源文本、侧车印章与默认预设。印章素材是全部样例的合集。
    pub fn open(sample: Sample) -> Self {
        let mut ws = Self::new(sample.source(), Vec::new(), builtin_assets());
        ws.open_sample(sample);
        ws
    }

    /// 工具栏切样例：换源文本、侧车印章与默认预设，回到第 1 叶，清掉选印、印匣与光标。
    pub fn open_sample(&mut self, sample: Sample) {
        self.doc = DocKind::Sample(sample);
        self.sample = sample;
        self.source = sample.source().to_owned();
        self.stamps = parse_overlays(sample.sidecar()).expect("样例侧车必须能解析");
        self.sidecar_text = Some(sample.sidecar().to_owned());
        self.preset = sample.default_preset();
        self.leaf = 0;
        self.selected = None;
        self.armed = None;
        self.placed = 0;
        self.caret = None;
        self.sel_anchor = None;
        self.mark_clean();
        self.relayout();
    }

    /// 空白文稿（尚未落盘）。版式沿用《心經》默认。
    pub fn new_blank(&mut self) {
        self.doc = DocKind::Untitled;
        self.sample = Sample::Xinjing;
        self.source = "# 未命名\n\n".to_owned();
        self.stamps = Vec::new();
        self.sidecar_text = None;
        self.preset = Preset::Keben;
        self.leaf = 0;
        self.selected = None;
        self.armed = None;
        self.placed = 0;
        self.caret = None;
        self.sel_anchor = None;
        self.mark_clean();
        self.relayout();
    }

    /// 从磁盘打开用户文稿（`.txt` 或 `.tenglu.json`）。
    pub fn load_path(&mut self, path: &Path) -> Result<(), String> {
        let loaded = crate::document::load_document(path)?;
        let remembered = loaded.source_path.clone();
        self.doc = DocKind::File {
            source_path: loaded.source_path,
        };
        // 用户文稿暂以《心經》样例族为底；侧车 `page` / `ruling` / `banxin` 有值时覆盖行款。
        self.sample = Sample::Xinjing;
        self.source = loaded.source;
        self.stamps = loaded.stamps;
        self.sidecar_text = loaded.sidecar_text;
        self.preset = Preset::Keben;
        self.leaf = 0;
        self.selected = None;
        self.armed = None;
        self.placed = 0;
        self.caret = None;
        self.sel_anchor = None;
        self.mark_clean();
        self.relayout();
        crate::recent::remember_recent(&remembered);
        Ok(())
    }

    /// 保存到当前路径。内置样例 / 未命名没有路径时返回 `None`，调用方应走另存。
    pub fn save(&mut self) -> Result<Option<PathBuf>, String> {
        match &self.doc {
            DocKind::File { source_path } => {
                let path = source_path.clone();
                crate::document::save_document(
                    &path,
                    &self.source,
                    &self.stamps,
                    self.sidecar_text.as_deref(),
                )?;
                // 重新读回侧车文本，保证下次保存仍能保留非 overlays 字段
                let sc = crate::document::sidecar_path_for(&path);
                self.sidecar_text = std::fs::read_to_string(sc).ok();
                crate::recent::remember_recent(&path);
                self.mark_clean();
                Ok(Some(path))
            }
            DocKind::Sample(_) | DocKind::Untitled => Ok(None),
        }
    }

    /// 另存为：写出源文本 + 侧车，并把当前文稿切到该路径。
    pub fn save_as(&mut self, path: &Path) -> Result<PathBuf, String> {
        let written = crate::document::save_document(
            path,
            &self.source,
            &self.stamps,
            self.sidecar_text.as_deref(),
        )?;
        let sc = crate::document::sidecar_path_for(&written);
        self.sidecar_text = std::fs::read_to_string(sc).ok();
        self.doc = DocKind::File {
            source_path: written.clone(),
        };
        crate::recent::remember_recent(&written);
        self.mark_clean();
        Ok(written)
    }

    pub fn mark_clean(&mut self) {
        self.clean_source = self.source.clone();
        self.clean_stamps = self.stamps.clone();
        self.clean_sidecar = self.sidecar_text.clone();
    }

    pub fn is_dirty(&self) -> bool {
        self.source != self.clean_source
            || self.stamps != self.clean_stamps
            || self.sidecar_text != self.clean_sidecar
    }

    pub fn doc_kind(&self) -> &DocKind {
        &self.doc
    }

    pub fn source_path(&self) -> Option<&Path> {
        match &self.doc {
            DocKind::File { source_path } => Some(source_path),
            _ => None,
        }
    }

    /// 顶栏 / 源码栏 / 版心显示用的篇名。
    /// 用户文稿优先源文本首个篇名行，其次侧车 meta.title，再没有用文件名或「未命名」。
    pub fn document_title(&self) -> String {
        match &self.doc {
            DocKind::Sample(s) => s.title().to_owned(),
            DocKind::Untitled => crate::document::title_from_source(&self.source)
                .or_else(|| crate::document::meta_title_from_sidecar(self.sidecar_text.as_deref()))
                .unwrap_or_else(|| "未命名".into()),
            DocKind::File { source_path } => crate::document::title_from_source(&self.source)
                .or_else(|| crate::document::meta_title_from_sidecar(self.sidecar_text.as_deref()))
                .unwrap_or_else(|| {
                    source_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("未命名")
                        .to_owned()
                }),
        }
    }

    /// 另存对话框建议的文件名。
    pub fn suggested_file_name(&self) -> String {
        match &self.doc {
            DocKind::File { source_path } => source_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("untitled.txt")
                .to_owned(),
            DocKind::Sample(s) => format!("{}.txt", s.key()),
            DocKind::Untitled => "untitled.txt".into(),
        }
    }

    pub fn current_sample(&self) -> Sample {
        self.sample
    }

    /// 当前是否正显示这份内置样例（用户文稿 / 空白不算）。
    pub fn is_showing_sample(&self, sample: Sample) -> bool {
        matches!(self.doc, DocKind::Sample(s) if s == sample)
    }

    pub fn new(source: &str, stamps: Vec<StampSpec>, assets: BTreeMap<String, String>) -> Self {
        let mut ws = Self {
            doc: DocKind::Untitled,
            sample: Sample::Xinjing,
            source: source.to_owned(),
            stamps: stamps.clone(),
            assets,
            clean_source: source.to_owned(),
            clean_stamps: stamps,
            sidecar_text: None,
            clean_sidecar: None,
            preset: Preset::Keben,
            leaf: 0,
            selected: None,
            armed: None,
            layout: DocumentLayout::default(),
            error: None,
            placed: 0,
            caret: None,
            sel_anchor: None,
            map_stale: false,
        };
        ws.relayout();
        ws
    }

    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn stamps(&self) -> &[StampSpec] {
        &self.stamps
    }
    pub fn assets(&self) -> &BTreeMap<String, String> {
        &self.assets
    }
    pub fn preset(&self) -> Preset {
        self.preset
    }
    pub fn layout(&self) -> &DocumentLayout {
        &self.layout
    }
    pub fn leaf(&self) -> usize {
        self.leaf
    }
    pub fn leaves(&self) -> usize {
        self.layout.pages.len().max(1)
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn selected(&self) -> Option<&StampSpec> {
        let id = self.selected.as_deref()?;
        self.stamps.iter().find(|s| s.id == id)
    }
    pub fn armed(&self) -> Option<&StampTemplate> {
        self.armed.map(|i| &STAMP_BOX[i])
    }

    /// 左侧编辑：换源文本并立即重排。写坏了就报错并保留上一版排版。
    pub fn set_source(&mut self, source: &str) {
        if self.source != source {
            self.source = source.to_owned();
            self.relayout();
            self.follow_caret();
        }
    }

    /// 编辑器光标所在的源文本字节偏移。
    pub fn cursor(&self) -> Option<usize> {
        let (line, column) = self.caret?;
        Some(position_to_offset(&self.source, line, column))
    }

    /// 左 → 右：编辑器光标移到 `(line, column)`（UTF-16 列）。折叠选区；对应的字不在当前叶就翻过去。
    pub fn set_caret(&mut self, line: u32, column: u32) {
        self.caret = Some((line, column));
        self.sel_anchor = None;
        self.follow_caret();
    }

    /// 左 → 右：编辑器选区。`head` 是光标；纸面高亮选区内全部对应字格。
    pub fn set_selection(&mut self, anchor: (u32, u32), head: (u32, u32)) {
        self.sel_anchor = Some(anchor);
        self.caret = Some(head);
        self.follow_caret();
    }

    fn follow_caret(&mut self) {
        if let Some(page) = self.caret_spot().map(|s| s.page) {
            self.leaf = page.min(self.leaves() - 1);
        }
    }

    /// 光标对应的字格（不论在哪一叶）。
    pub fn caret_spot(&self) -> Option<&GlyphSpot> {
        if self.map_stale {
            return None;
        }
        self.layout.spot_for_offset(self.cursor()?)
    }

    /// 选区在源文本中的字节区间 `[start, end)`；折叠时 `start == end` 为光标偏移。
    pub fn selection_byte_range(&self) -> Option<(usize, usize)> {
        let (hl, hc) = self.caret?;
        let head = position_to_offset(&self.source, hl, hc);
        let (al, ac) = self.sel_anchor.unwrap_or((hl, hc));
        let anchor = position_to_offset(&self.source, al, ac);
        if anchor <= head {
            Some((anchor, head))
        } else {
            Some((head, anchor))
        }
    }

    /// 纸面要高亮的字格：选区覆盖到的字，且在当前叶上；折叠选区时与旧的单字高亮相同。
    /// 选区跨叶时，翻到另一叶仍标出该叶上的对应字（翻叶本身不改选区、也不强行跟光标叶）。
    pub fn highlights(&self) -> Vec<&GlyphSpot> {
        if self.map_stale {
            return Vec::new();
        }
        let Some((start, end)) = self.selection_byte_range() else {
            return Vec::new();
        };
        self.layout
            .spots_for_range(start, end)
            .into_iter()
            .filter(|s| s.page == self.leaf)
            .collect()
    }

    /// 纸面要高亮的字格（折叠选区 / 取光标那一格）；保留给旧调用方。
    pub fn highlight(&self) -> Option<&GlyphSpot> {
        if self.sel_anchor.is_some_and(|a| Some(a) != self.caret) {
            self.highlights().into_iter().next()
        } else {
            self.caret_spot().filter(|s| s.page == self.leaf)
        }
    }

    /// 右 → 左：纸面点击。印章优先（选中、拖拽、印匣落印照旧）；否则点中字就把光标
    /// 挪到它在源文本里的起点，返回 `(行, UTF-16 列)` 与字节区间，供编辑器跳转。
    pub fn click(&mut self, at: Point) -> Option<(u32, u32, Span)> {
        if self.preset.shows_stamps() && (self.armed.is_some() || self.stamp_at(at).is_some()) {
            self.press(at);
            return None;
        }
        self.selected = None;
        if self.map_stale {
            return None;
        }
        let span = self.layout.spot_at(self.leaf, at)?.span;
        let (line, column) = offset_to_position(&self.source, span.start);
        self.caret = Some((line, column));
        self.sel_anchor = None;
        Some((line, column, span))
    }

    pub fn set_preset(&mut self, preset: Preset) {
        if self.preset != preset {
            self.preset = preset;
            if !preset.shows_stamps() {
                self.selected = None;
                self.armed = None;
            }
            self.relayout();
        }
    }

    pub fn next_leaf(&mut self) {
        self.leaf = (self.leaf + 1).min(self.leaves() - 1);
    }
    pub fn prev_leaf(&mut self) {
        self.leaf = self.leaf.saturating_sub(1);
    }

    /// 印匣：选一方印准备盖（再点一次同一方取消）。
    pub fn arm(&mut self, index: usize) {
        self.armed = if self.armed == Some(index) || index >= STAMP_BOX.len() {
            None
        } else {
            Some(index)
        };
    }

    /// 收起印匣：放下手里准备盖的印（已落纸面的印不动）。
    pub fn disarm(&mut self) {
        self.armed = None;
    }

    /// 取消选中纸面上的印（印本身留着）。
    pub fn deselect(&mut self) {
        self.selected = None;
    }

    /// 点案头空白：放下手里的印、取消选中；有变化返回 true。
    pub fn dismiss_floating(&mut self) -> bool {
        let changed = self.armed.is_some() || self.selected.is_some();
        self.armed = None;
        self.selected = None;
        changed
    }

    /// Esc 一次只剥最上面一层：手里的印 → 印匣面板（面板在 UI 里，这里只报告）→ 选中的印。
    pub fn escape_step(&mut self, tray_open: bool) -> EscapeStep {
        if self.armed.take().is_some() {
            EscapeStep::Armed
        } else if tray_open {
            EscapeStep::Tray
        } else if self.selected.take().is_some() {
            EscapeStep::Selection
        } else {
            EscapeStep::Nothing
        }
    }

    /// 当前样例、当前预设的版式；侧车若写了 `page` / `ruling` / `banxin`，按字段覆盖默认。
    /// 用户文稿的版心篇名用 document_title，不再沿用心经底子上的「心經」。
    pub fn book(&self) -> BookSpec {
        let mut book = self.preset.book_for(self.sample);
        let user_doc = !matches!(self.doc, DocKind::Sample(_));
        if let Some(page) = self.sidecar_layout() {
            apply_page_layout(&mut book, &page, self.preset, user_doc);
        }
        if user_doc && let Some(ref mut banxin) = book.banxin {
            banxin.title = self.document_title();
        }
        book
    }

    /// 当前预设的页面尺寸（含版框，引擎单位）。
    pub fn page_size(&self) -> (f32, f32) {
        self.book().page_size()
    }

    /// 当前预设的纸面留白；用户文稿的侧车 `page.margins_mm` 有值时覆盖。
    /// 内置样例仍走预设基准留白，避免《心經》侧车里的批注留白改掉刻本的 C1 留白。
    pub fn margins(&self) -> Margins {
        let base = self.preset.margins_for(self.sample);
        if matches!(self.doc, DocKind::Sample(_)) {
            return base;
        }
        match self.sidecar_layout().and_then(|p| p.margins_mm) {
            Some((top, bottom, left, right)) => Margins {
                top: top * MM,
                bottom: bottom * MM,
                left: left * MM,
                right: right * MM,
            },
            None => base,
        }
    }

    /// 侧车里的可选版式字段；没有侧车或没有相关字段时返回 `None`。
    fn sidecar_layout(&self) -> Option<PageLayout> {
        let text = self.sidecar_text.as_deref()?;
        let page = parse_page_layout(text).ok()?;
        if page == PageLayout::default() {
            None
        } else {
            Some(page)
        }
    }

    /// 刻本预设。
    pub fn is_keben(&self) -> bool {
        self.preset.is_keben()
    }

    /// 当前样例 × 预设的纸色（画面层据此填底）。
    pub fn paper(&self) -> Paper {
        self.preset.paper(self.sample)
    }

    /// 当前样例 × 预设是不是楷体（画面层据此换字体）。
    pub fn uses_kaishu(&self) -> bool {
        self.preset.kaishu(self.sample)
    }

    /// 桌面端纸面（页面 + 留白）的尺寸：取全部样例 × 全部预设里最大的一张，
    /// 切样例、切预设时画布不变；更小的页面在纸上水平居中、顶着天头。
    pub fn paper_size(&self) -> (f32, f32) {
        Sample::ALL
            .iter()
            .flat_map(|&s| Preset::ALL.iter().map(move |&p| (s, p)))
            .map(|(s, p)| {
                let (w, h) = p.book_for(s).page_size();
                let m = p.margins_for(s);
                (w + m.left + m.right, h + m.top + m.bottom)
            })
            .fold((0.0_f32, 0.0_f32), |a, b| (a.0.max(b.0), a.1.max(b.1)))
    }

    /// 当前页面在纸上的水平偏移（比最宽的纸窄时居中）。
    fn page_offset(&self) -> f32 {
        let (paper_w, _) = self.paper_size();
        let (w, _) = self.page_size();
        let m = self.margins();
        (paper_w - m.left - m.right - w) / 2.0
    }

    /// 纸面坐标（左上原点、x 向右）→ 版框坐标（右上原点、x 向左）。
    pub fn to_page(&self, x: f32, y: f32) -> Point {
        let (w, _) = self.page_size();
        let m = self.margins();
        Point {
            x: m.left + self.page_offset() + w - x,
            y: y - m.top,
        }
    }

    /// 版框坐标 → 纸面坐标。
    pub fn to_paper(&self, at: Point) -> (f32, f32) {
        let (w, _) = self.page_size();
        let m = self.margins();
        (m.left + self.page_offset() + w - at.x, at.y + m.top)
    }

    /// 当前叶上落在 `at`（版框坐标）的印章，取最上面那枚。
    pub fn stamp_at(&self, at: Point) -> Option<String> {
        let page = self.layout.pages.get(self.leaf)?;
        page.stamps()
            .filter(|s| {
                // 倾角不大，按外接正方形判定就够
                let half = s.width.max(s.height) / 2.0;
                (at.x - s.center.x).abs() <= half && (at.y - s.center.y).abs() <= half
            })
            .max_by_key(|s| s.z)
            .map(|s| s.id.clone())
    }

    /// 右侧纸面按下：有印就选中它（返回 true 表示开始拖拽）；
    /// 印匣里选着印就在这里落一方；否则取消选择。
    pub fn press(&mut self, at: Point) -> bool {
        if !self.preset.shows_stamps() {
            return false;
        }
        if let Some(id) = self.stamp_at(at) {
            self.selected = Some(id);
            return true;
        }
        if let Some(index) = self.armed.take() {
            self.place(index, at);
            return false;
        }
        self.selected = None;
        false
    }

    /// 从印匣落一方印：纸面锚点，只在当前预设可见。
    fn place(&mut self, index: usize, at: Point) {
        let template = &STAMP_BOX[index];
        let (w, h) = self.page_size();
        self.placed += 1;
        let id = format!("{}-{}", template.key, self.placed);
        let z = self.stamps.iter().map(|s| s.z).max().unwrap_or(0) + 1;
        self.stamps.push(StampSpec {
            id: id.clone(),
            asset: template.asset.to_owned(),
            width_em: template.size_em,
            height_em: template.size_em,
            rotation_deg: 0.0,
            opacity: 0.9,
            color: guji_engine::Color::Vermilion,
            blend: StampBlend::Multiply,
            z,
            anchor: StampAnchor::Page {
                page: self.leaf as u32 + 1,
                x: at.x / w,
                y: at.y / h,
            },
            visible_in: vec![self.preset.key().to_owned()],
        });
        self.selected = Some(id);
        self.relayout();
    }

    /// 拖拽选中的印：平移 `(dx, dy)`（版框坐标，x 向左为正）。
    /// 纸面锚点改比例，语义锚点改 em 偏移——锚点类型不变，落款章仍跟着落款走。
    pub fn drag_selected(&mut self, dx: f32, dy: f32) {
        let (w, h) = self.page_size();
        let Some(spec) = self.selected_mut() else {
            return;
        };
        match &mut spec.anchor {
            StampAnchor::Page { x, y, .. } => {
                *x = (*x + dx / w).clamp(-0.2, 1.2);
                *y = (*y + dy / h).clamp(-0.4, 1.3);
            }
            StampAnchor::Semantic { dx_em, dy_em, .. } | StampAnchor::Cell { dx_em, dy_em, .. } => {
                *dx_em += dx / FONT;
                *dy_em += dy / FONT;
            }
        }
        self.relayout();
    }

    /// 缩放选中的印（`factor` > 1 放大），宽高同比，夹在 [MIN, MAX] em。
    pub fn scale_selected(&mut self, factor: f32) {
        let Some(spec) = self.selected_mut() else {
            return;
        };
        let target = (spec.width_em * factor).clamp(MIN_STAMP_EM, MAX_STAMP_EM);
        let k = target / spec.width_em;
        spec.width_em = target;
        spec.height_em *= k;
        self.relayout();
    }

    /// 微调倾角（顺时针为正），夹在 ±[`MAX_TILT_DEG`]。
    pub fn rotate_selected(&mut self, delta_deg: f32) {
        let Some(spec) = self.selected_mut() else {
            return;
        };
        spec.rotation_deg = (spec.rotation_deg + delta_deg).clamp(-MAX_TILT_DEG, MAX_TILT_DEG);
        self.relayout();
    }

    pub fn remove_selected(&mut self) {
        if let Some(id) = self.selected.take() {
            self.stamps.retain(|s| s.id != id);
            self.relayout();
        }
    }

    fn selected_mut(&mut self) -> Option<&mut StampSpec> {
        let id = self.selected.clone()?;
        self.stamps.iter_mut().find(|s| s.id == id)
    }

    fn relayout(&mut self) {
        let (doc, spans) = match parse_with_spans(&self.source) {
            Ok(parsed) => parsed,
            Err(e) => {
                self.error = Some(format!("第 {} 行：{}", e.line, e.message));
                // 右侧保留上一版的画面，但它的源文本区间已对不上新文本，定位先停掉
                self.map_stale = true;
                return;
            }
        };
        let book = self.book();
        self.map_stale = false;
        let options = self.preset.options_for(self.sample);
        let mut layout = book.place_spanned(&doc, Some(&spans), &options);
        if self.preset.shows_stamps()
            && let Err(e) = book.place_overlays(&mut layout, &self.stamps, Some(self.preset.key()))
        {
            self.error = Some(e.to_string());
            self.layout = layout;
            self.clamp_leaf();
            return;
        }
        self.error = None;
        self.layout = layout;
        self.clamp_leaf();
    }

    fn clamp_leaf(&mut self) {
        self.leaf = self.leaf.min(self.leaves() - 1);
    }

    /// SVG 写出器的选项：纸色、字体、留白、印章素材。刻本是白纸楷体（同 B4 基准预览）。
    pub fn svg_options(&self) -> SvgOptions {
        let base = match (self.paper(), self.uses_kaishu()) {
            (Paper::White, _) => SvgOptions::kaishu_white(0.0, 0.0),
            (Paper::Xuan, true) => SvgOptions::kaishu_xuan(0.0, 0.0),
            (Paper::Xuan, false) => SvgOptions::new(0.0, 0.0).with_paper(Some(XUAN_PAPER)),
            (Paper::Antique, _) => SvgOptions::new(0.0, 0.0),
        };
        base.with_margins(self.margins())
            .with_stamp_assets(self.assets.clone())
    }

    /// 当前预设下每叶一份 SVG（桌面端导出与测试共用）。
    pub fn render_svgs(&self) -> Vec<String> {
        render_pages(&self.layout.pages, &self.svg_options())
    }

    /// 当前预设下整份 PDF（多页，一叶一页），视觉对齐 SVG。
    pub fn render_pdf(&self) -> std::io::Result<Vec<u8>> {
        guji_pdf::render_pages(&self.layout.pages, &self.svg_options())
    }

    /// 导出：样例的每个预设各排一遍，每叶一份 SVG（`<样例>-<预设>-leaf-<n>.svg`），
    /// 另写一份侧车 `overlays`。返回写出的文件。导出不改变当前预设。
    pub fn export_all(&self, dir: &Path) -> std::io::Result<Vec<PathBuf>> {
        std::fs::create_dir_all(dir)?;
        let mut written = Vec::new();
        let key = self.sample.key();
        for &preset in self.sample.presets() {
            let mut ws = self.clone();
            ws.set_preset(preset);
            if let Some(error) = ws.error() {
                return Err(std::io::Error::other(error.to_owned()));
            }
            for (i, svg) in ws.render_svgs().iter().enumerate() {
                let path = dir.join(format!("{key}-{}-leaf-{}.svg", preset.key(), i + 1));
                std::fs::write(&path, svg)?;
                written.push(path);
            }
        }
        let path = dir.join(format!("{key}.overlays.json"));
        std::fs::write(&path, overlays_json(&self.stamps))?;
        written.push(path);
        Ok(written)
    }

    /// 导出 PDF：每个预设一份多页 PDF（`<样例>-<预设>.pdf`）。不改变当前预设。
    /// 测试请设 `TENGLU_EXPORT_DIR`，避免写到 `~/Documents/Tenglu`。
    pub fn export_pdfs(&self, dir: &Path) -> std::io::Result<Vec<PathBuf>> {
        std::fs::create_dir_all(dir)?;
        let mut written = Vec::new();
        let key = self.sample.key();
        for &preset in self.sample.presets() {
            let mut ws = self.clone();
            ws.set_preset(preset);
            if let Some(error) = ws.error() {
                return Err(std::io::Error::other(error.to_owned()));
            }
            let path = dir.join(format!("{key}-{}.pdf", preset.key()));
            std::fs::write(&path, ws.render_pdf()?)?;
            written.push(path);
        }
        Ok(written)
    }

    /// 当前生效的版式字段（侧车解析结果；没有则空）。
    pub fn page_layout(&self) -> PageLayout {
        self.sidecar_layout().unwrap_or_default()
    }

    /// 版式面板：写入侧车内存稿并立刻重排。内置样例只改会话，不碰仓库里的 samples。
    pub fn set_page_layout(&mut self, layout: PageLayout) {
        let source_file = self
            .source_path()
            .and_then(|p| p.file_name().and_then(|s| s.to_str()))
            .unwrap_or("untitled.txt");
        let next = crate::document::sidecar_with_page_layout(
            self.sidecar_text.as_deref(),
            source_file,
            &self.source,
            &self.stamps,
            &layout,
        );
        self.sidecar_text = Some(next);
        self.relayout();
    }

    /// 在现有版式上改一两个字段（面板步进器用）。
    pub fn update_page_layout(&mut self, f: impl FnOnce(&mut PageLayout)) {
        let mut layout = self.page_layout();
        // 若侧车为空，用当前书页的行款填上，避免面板从全 None 起步
        if layout == PageLayout::default() {
            let book = self.book();
            layout.columns = Some(book.grid.columns);
            layout.chars_per_column = Some(book.grid.chars_per_column);
            layout.column_pitch_em = Some(book.grid.column_pitch / book.grid.font_size);
            layout.row_pitch_em = Some(book.grid.row_pitch / book.grid.font_size);
            let m = self.margins();
            layout.margins_mm = Some((m.top / MM, m.bottom / MM, m.left / MM, m.right / MM));
            layout.ruling_kind = Some(match book.ruling.kind {
                RulingKind::Zhusi => "zhusi".into(),
                RulingKind::None => "none".into(),
                _ => "wusi".into(),
            });
            layout.frame_style = Some(match book.ruling.frame {
                FrameStyle::DoubleSides => "double_sides".into(),
                FrameStyle::Single => "single".into(),
                FrameStyle::None => "none".into(),
                _ => "double".into(),
            });
            layout.banxin_enabled = Some(book.banxin.is_some());
            layout.leaf_layout = Some(if book.banxin.is_some() {
                "folded".into()
            } else {
                "single".into()
            });
        }
        f(&mut layout);
        self.set_page_layout(layout);
    }
}

/// 全部内置印章素材：《心经》三方 + 《通鑑》六方。
pub fn builtin_assets() -> BTreeMap<String, String> {
    SAMPLE_STAMPS
        .iter()
        .chain(TONGJIAN_STAMPS.iter())
        .map(|(path, svg)| (path.to_string(), svg.to_string()))
        .collect()
}

/// 把侧车 `page` / `ruling` / `banxin` 里有的字段盖到默认版式上；缺的字段不动。
/// 现代整理本自有无框单页行款，只接受显式的 ruling/banxin 关闭，不改它的列数。
fn apply_page_layout(book: &mut BookSpec, page: &PageLayout, preset: Preset, user_doc: bool) {
    let classical = !matches!(preset, Preset::Modern);
    // 行款：内置样例仍只在非现代本上盖列数，避免改掉《心經》现代本 16×16。
    // 用户文稿：面板 / 侧车给了列数时现代本也采用，保证面板数字与纸面一致。
    if classical || user_doc {
        if let Some(columns) = page.columns.filter(|&c| c > 0) {
            book.grid.columns = columns;
        }
        if let Some(rows) = page.chars_per_column.filter(|&c| c > 0) {
            book.grid.chars_per_column = rows;
        }
        if let Some(em) = page.column_pitch_em.filter(|&v| v > 0.0) {
            book.grid = book.grid.with_column_pitch_em(em);
        }
        if let Some(em) = page.row_pitch_em.filter(|&v| v > 0.0) {
            book.grid = book.grid.with_row_pitch_em(em);
        }
        if user_doc && let Some(mm) = page.font_size_mm.filter(|&v| v > 0.0) {
            let font = mm * (FONT / 7.5);
            let col_em = book.grid.column_pitch / book.grid.font_size;
            let row_em = book.grid.row_pitch / book.grid.font_size;
            book.grid.font_size = font;
            book.grid = book
                .grid
                .with_column_pitch_em(col_em)
                .with_row_pitch_em(row_em);
        }
    }

    // 版框 / 版心：只在用户文稿上覆盖，避免《心經》侧车的 single 框改掉批校本双边。
    if user_doc {
        if let Some(kind) = page.ruling_kind.as_deref() {
            book.ruling.kind = match kind {
                "zhusi" => RulingKind::Zhusi,
                "none" => RulingKind::None,
                _ => RulingKind::Wusi,
            };
        }
        if let Some(style) = page.frame_style.as_deref() {
            book.ruling.frame = match style {
                "double_sides" => FrameStyle::DoubleSides,
                "single" => FrameStyle::Single,
                "none" => FrameStyle::None,
                _ => FrameStyle::DoubleAll,
            };
        }
        if page.banxin_enabled == Some(false) {
            book.banxin = None;
        }
        if page.leaf_layout.as_deref() == Some("single") {
            book.banxin = None;
        }
    }
}

/// UTF-8 字节偏移 → 编辑器位置 `(行, 行内 UTF-16 码元数)`。偏移越界或落在字中间时向前取整。
pub fn offset_to_position(source: &str, offset: usize) -> (u32, u32) {
    let mut offset = offset.min(source.len());
    while !source.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &source[..offset];
    let line = before.matches('\n').count();
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let column: usize = source[line_start..offset]
        .chars()
        .map(char::len_utf16)
        .sum();
    (line as u32, column as u32)
}

/// 编辑器位置 `(行, UTF-16 列)` → UTF-8 字节偏移。行、列越界时夹到行尾 / 文末。
pub fn position_to_offset(source: &str, line: u32, column: u32) -> usize {
    let mut start = 0;
    for _ in 0..line {
        match source[start..].find('\n') {
            Some(i) => start += i + 1,
            None => return source.len(),
        }
    }
    let end = source[start..]
        .find('\n')
        .map_or(source.len(), |i| start + i);
    let mut units = 0u32;
    for (i, ch) in source[start..end].char_indices() {
        if units >= column {
            return start + i;
        }
        units += ch.len_utf16() as u32;
    }
    end
}

/// 把印章写回侧车 `overlays` 的 JSON（`{"tenglu":1,"overlays":[…]}`），
/// 能被 `guji_svg::parse_overlays` 原样读回。
pub fn overlays_json(stamps: &[StampSpec]) -> String {
    format!(
        "{{\n  \"tenglu\": 1,\n  \"overlays\": {}\n}}\n",
        overlays_array_json(stamps)
    )
}

/// 只序列化 `overlays` 数组（含方括号），供写入完整侧车时替换。
pub fn overlays_array_json(stamps: &[StampSpec]) -> String {
    let mut out = String::from("[");
    for (i, s) in stamps.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let anchor = match &s.anchor {
            StampAnchor::Page { page, x, y } => format!(
                "{{ \"type\": \"page\", \"page\": {page}, \"origin\": \"frame\", \"x\": {}, \"y\": {} }}",
                num(*x),
                num(*y)
            ),
            StampAnchor::Semantic { name, dx_em, dy_em } => format!(
                "{{ \"type\": \"semantic\", \"anchor\": {}, \"dx_em\": {}, \"dy_em\": {} }}",
                json_str(name),
                num(*dx_em),
                num(*dy_em)
            ),
            StampAnchor::Cell {
                page,
                col,
                row,
                dx_em,
                dy_em,
            } => format!(
                "{{ \"type\": \"cell\", \"page\": {page}, \"col\": {col}, \"row\": {row}, \"dx_em\": {}, \"dy_em\": {} }}",
                num(*dx_em),
                num(*dy_em)
            ),
        };
        let visible: Vec<String> = s.visible_in.iter().map(|p| json_str(p)).collect();
        out.push_str(&format!(
            "\n    {{\n      \"id\": {},\n      \"kind\": \"stamp\",\n      \"asset\": {},\n      \"color\": \"#c0392b\",\n      \"size_em\": {{ \"width\": {}, \"height\": {} }},\n      \"anchor\": {anchor},\n      \"rotation_deg\": {},\n      \"opacity\": {},\n      \"blend\": \"{}\",\n      \"z\": {},\n      \"visible_in\": [{}]\n    }}",
            json_str(&s.id),
            json_str(&s.asset),
            num(s.width_em),
            num(s.height_em),
            num(s.rotation_deg),
            num(s.opacity),
            match s.blend {
                StampBlend::Multiply => "multiply",
                StampBlend::Normal => "normal",
            },
            s.z,
            visible.join(", ")
        ));
    }
    out.push_str("\n  ]");
    out
}

/// 四位小数够用，去掉尾随 0。
fn num(v: f32) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

pub fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 印章素材 → Canvas `draw_image` 能吃的 `data:` URI（百分号编码）。
pub fn svg_data_uri(svg: &str) -> String {
    let mut out = String::from("data:image/svg+xml,");
    for b in svg.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~ =:/;,".contains(&b) {
            out.push(if b == b' ' { ' ' } else { b as char });
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out.replace(' ', "%20")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp_ids(ws: &Workspace) -> Vec<String> {
        ws.layout()
            .pages
            .iter()
            .flat_map(|p| p.stamps().map(|s| s.id.clone()))
            .collect()
    }

    #[test]
    fn sample_opens_as_the_ink_keben_with_one_leaf_and_three_stamps() {
        let ws = Workspace::sample();
        assert_eq!(ws.preset(), Preset::Keben);
        assert!(ws.error().is_none());
        assert_eq!(ws.leaves(), 1, "9 列 × 20 字一叶收全经");
        assert_eq!(stamp_ids(&ws), ["yinshou", "yajiao", "luokuan"]);
        // 卷首题、句读、批注都在
        let first = &ws.layout().pages[0];
        assert!(first.text().contains('觀'));
        assert!(first.marks().count() > 0);
    }

    #[test]
    fn presets_follow_the_sidecar() {
        let mut ws = Workspace::sample();
        ws.set_preset(Preset::Modern);
        assert!(stamp_ids(&ws).is_empty(), "现代本不盖章");
        assert_eq!(ws.layout().pages[0].marks().count(), 0, "现代本无句读圈点");
        ws.set_preset(Preset::Baiwen);
        assert_eq!(
            stamp_ids(&ws),
            ["yajiao"],
            "白文本只留 visible_in 含 baiwen 的压角章"
        );
        let text: String = ws.layout().pages.iter().map(|p| p.text()).collect();
        assert!(
            !text.contains('，') && !text.contains('。'),
            "白文本不出标点"
        );
        ws.set_preset(Preset::Annotated);
        assert_eq!(stamp_ids(&ws).len(), 3);
    }

    #[test]
    fn modern_preset_is_bare_two_leaves_with_text_jiazhu_and_footnote() {
        let mut ws = Workspace::sample();
        ws.set_preset(Preset::Modern);
        assert!(ws.error().is_none());
        assert_eq!(ws.leaves(), 2, "16 列 × 16 字与筒子页同容量，仍是两叶");
        for page in &ws.layout().pages {
            assert_eq!(page.strokes().count(), 0, "无版框、无界行");
            assert_eq!(page.polygons().count(), 0, "无鱼尾");
        }
        let text: String = ws.layout().pages.iter().map(|p| p.text()).collect();
        for want in ['觀', '謂'] {
            assert!(text.contains(want));
        }
        let small = ws
            .layout()
            .pages
            .iter()
            .flat_map(|p| p.glyphs())
            .filter(|g| g.size < FONT * 0.7)
            .count();
        assert!(small > 0, "夹注与脚注都在");
        // 现代本比筒子页窄，在固定纸面上居中，坐标仍能来回换算
        let (w, _) = ws.page_size();
        let (paper_w, _) = ws.paper_size();
        assert!(w < paper_w - PAPER_MARGINS.left - PAPER_MARGINS.right);
        let at = Point { x: 77.0, y: 12.0 };
        let (px, py) = ws.to_paper(at);
        assert_eq!(ws.to_page(px, py), at);
        let (left, _) = ws.to_paper(Point { x: w, y: 0.0 });
        let (right, _) = ws.to_paper(Point { x: 0.0, y: 0.0 });
        assert!(
            ((left - PAPER_MARGINS.left) - (paper_w - PAPER_MARGINS.right - right)).abs() < 1e-3,
            "左右留白对称"
        );
    }

    #[test]
    fn leaves_turn_within_bounds() {
        let mut ws = Workspace::sample();
        ws.next_leaf();
        assert_eq!(ws.leaf(), 0, "《心經》刻本只有一叶，翻不动");
        let mut ws = Workspace::open(Sample::TongjianXu);
        ws.prev_leaf();
        assert_eq!(ws.leaf(), 0);
        ws.next_leaf();
        ws.next_leaf();
        assert_eq!(ws.leaf(), 1);
    }

    #[test]
    fn editing_relayouts_and_bad_source_keeps_last_layout() {
        let mut ws = Workspace::sample();
        let before = ws.layout().pages[0].text();
        ws.set_source(&SAMPLE_SOURCE.replace("觀自在菩薩", "觀自在大菩薩"));
        assert!(ws.error().is_none());
        assert_ne!(ws.layout().pages[0].text(), before);
        let good = ws.layout().clone();
        ws.set_source("未閉合{{夾注");
        assert!(ws.error().unwrap().contains('行'));
        assert_eq!(ws.layout(), &good, "写坏时右侧保留上一版");
    }

    /// 一方跟着 `{锚:落款}` 走的语义锚点章（C1 的样例章都是列格锚点，语义锚点由这里造）。
    fn semantic_workspace() -> Workspace {
        let json = r#"{"overlays":[{"id":"luokuan","kind":"stamp","asset":"stamps/luokuan.svg",
            "size_em":{"width":0.9,"height":0.9},
            "anchor":{"type":"semantic","anchor":"落款","dx_em":-0.5,"dy_em":0.6},
            "visible_in":["keben","annotated"]}]}"#;
        Workspace::new(
            SAMPLE_SOURCE,
            parse_overlays(json).unwrap(),
            builtin_assets(),
        )
    }

    #[test]
    fn deleting_the_colophon_anchor_reports_the_semantic_stamp() {
        let mut ws = semantic_workspace();
        assert!(ws.error().is_none());
        ws.set_source(&SAMPLE_SOURCE.replace("{锚:落款}", ""));
        assert!(ws.error().unwrap().contains("落款"));
        // 换到不盖落款章的白文本就恢复正常
        ws.set_preset(Preset::Baiwen);
        assert!(ws.error().is_none());
    }

    #[test]
    fn paper_and_page_coordinates_round_trip() {
        let ws = Workspace::sample();
        let margins = ws.margins();
        let at = Point { x: 123.0, y: -40.0 };
        let (px, py) = ws.to_paper(at);
        assert_eq!(ws.to_page(px, py), at);
        // 版框右上角在纸面上是 (左留白 + 居中偏移 + 页宽, 天头)；纸面取全部样例里最大的一张，
        // 《心经》在上面水平居中
        let (w, _) = ws.page_size();
        let (paper_w, _) = ws.paper_size();
        let offset = (paper_w - margins.left - margins.right - w) / 2.0;
        assert!(offset >= 0.0);
        assert_eq!(
            ws.to_paper(Point { x: 0.0, y: 0.0 }),
            (margins.left + offset + w, margins.top)
        );
    }

    fn center_of(ws: &Workspace, id: &str) -> Point {
        ws.layout()
            .pages
            .iter()
            .flat_map(|p| p.stamps())
            .find(|s| s.id == id)
            .unwrap()
            .center
    }

    #[test]
    fn pressing_a_stamp_selects_it_and_dragging_moves_it() {
        let mut ws = Workspace::sample();
        let c = center_of(&ws, "yinshou");
        assert!(ws.press(c));
        assert_eq!(ws.selected().unwrap().id, "yinshou");
        ws.drag_selected(15.0, 30.0);
        let moved = center_of(&ws, "yinshou");
        assert!((moved.x - (c.x + 15.0)).abs() < 0.01);
        assert!((moved.y - (c.y + 30.0)).abs() < 0.01);
        // 按空白处取消选择
        assert!(!ws.press(Point { x: 300.0, y: 200.0 }));
        assert!(ws.selected().is_none());
    }

    #[test]
    fn dragging_a_cell_stamp_keeps_its_cell_and_moves_by_the_drag() {
        let mut ws = Workspace::sample();
        let before = center_of(&ws, "luokuan");
        assert!(ws.press(before));
        ws.drag_selected(-30.0, 0.0);
        let StampAnchor::Cell {
            col, row, dx_em, ..
        } = &ws.selected().unwrap().anchor
        else {
            panic!("落款章是列格锚点");
        };
        assert_eq!((*col, *row), (18, 19));
        assert!((*dx_em - (-1.0)).abs() < 1e-4);
        let after = center_of(&ws, "luokuan");
        assert!((after.x - (before.x - 30.0)).abs() < 1e-3 && (after.y - before.y).abs() < 1e-3);
    }

    #[test]
    fn dragging_a_semantic_stamp_keeps_it_on_the_colophon() {
        let mut ws = semantic_workspace();
        let c = center_of(&ws, "luokuan");
        assert!(ws.press(c));
        ws.drag_selected(-30.0, 0.0);
        let StampAnchor::Semantic { name, dx_em, .. } = &ws.selected().unwrap().anchor else {
            panic!("落款章仍是语义锚点");
        };
        assert_eq!(name, "落款");
        assert!((*dx_em - (-1.5)).abs() < 1e-4);
        // 前面加字让落款挪动，印跟着走
        let before = center_of(&ws, "luokuan");
        ws.set_source(
            &SAMPLE_SOURCE
                .replace("{锚:落款}", "")
                .replace("敬書。", "敬書。謹識。{锚:落款}"),
        );
        assert!(ws.error().is_none());
        assert_ne!(center_of(&ws, "luokuan"), before);
    }

    #[test]
    fn scale_and_tilt_are_clamped() {
        let mut ws = Workspace::sample();
        let c = center_of(&ws, "yajiao");
        ws.press(c);
        ws.scale_selected(SCALE_STEP);
        assert!((ws.selected().unwrap().width_em - 0.99).abs() < 1e-4);
        for _ in 0..100 {
            ws.scale_selected(SCALE_STEP);
            ws.rotate_selected(ROTATE_STEP_DEG);
        }
        let s = ws.selected().unwrap();
        assert_eq!(s.width_em, MAX_STAMP_EM);
        assert_eq!(s.width_em, s.height_em);
        assert_eq!(s.rotation_deg, MAX_TILT_DEG);
        let placed = ws.layout().pages[0]
            .stamps()
            .find(|s| s.id == "yajiao")
            .unwrap();
        assert_eq!(placed.width, MAX_STAMP_EM * FONT);
        assert_eq!(placed.rotation_deg, MAX_TILT_DEG);
    }

    #[test]
    fn stamp_box_places_a_new_stamp_where_pressed() {
        let mut ws = Workspace::sample();
        ws.arm(1);
        assert_eq!(ws.armed().unwrap().label, "压角章");
        let at = Point { x: 200.0, y: 150.0 };
        assert!(!ws.press(at));
        assert!(ws.armed().is_none(), "盖一次就收回印匣");
        let id = ws.selected().unwrap().id.clone();
        assert_eq!(id, "yajiao-1");
        let placed = ws.layout().pages[0]
            .stamps()
            .find(|s| s.id == id)
            .unwrap()
            .clone();
        assert!((placed.center.x - at.x).abs() < 0.01 && (placed.center.y - at.y).abs() < 0.01);
        // 新章只属于当前预设
        ws.set_preset(Preset::Baiwen);
        assert!(!stamp_ids(&ws).contains(&id));
        ws.set_preset(Preset::Keben);
        ws.press(placed.center);
        ws.remove_selected();
        assert!(!stamp_ids(&ws).contains(&id));
    }

    #[test]
    fn arming_twice_disarms_and_modern_preset_ignores_presses() {
        let mut ws = Workspace::sample();
        ws.arm(0);
        ws.arm(0);
        assert!(ws.armed().is_none());
        ws.set_preset(Preset::Modern);
        ws.arm(0);
        assert!(!ws.press(Point { x: 100.0, y: 100.0 }));
        assert_eq!(ws.stamps().len(), 3);
    }

    #[test]
    fn overlays_json_round_trips_through_the_sidecar_parser() {
        let mut ws = Workspace::sample();
        ws.arm(2);
        ws.press(Point { x: 80.0, y: 90.0 });
        let json = overlays_json(ws.stamps());
        let back = parse_overlays(&json).unwrap();
        assert_eq!(back.len(), 4);
        for (a, b) in back.iter().zip(ws.stamps()) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.anchor_kind(), b.anchor_kind());
            assert!((a.width_em - b.width_em).abs() < 1e-3);
            assert!((a.rotation_deg - b.rotation_deg).abs() < 1e-3);
            assert_eq!(a.visible_in, b.visible_in);
            assert_eq!(a.blend, b.blend);
        }
    }

    trait AnchorKind {
        fn anchor_kind(&self) -> &'static str;
    }
    impl AnchorKind for StampSpec {
        fn anchor_kind(&self) -> &'static str {
            match self.anchor {
                StampAnchor::Page { .. } => "page",
                StampAnchor::Semantic { .. } => "semantic",
                StampAnchor::Cell { .. } => "cell",
            }
        }
    }

    #[test]
    fn sidecar_grid_overrides_columns_for_user_documents() {
        let dir = std::env::temp_dir().join(format!("tenglu-layout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("custom.txt");
        std::fs::write(&src, "# 試\n\n甲乙丙丁戊己庚辛。\n").unwrap();
        let sc = dir.join("custom.tenglu.json");
        std::fs::write(
            &sc,
            "{\n  \"tenglu\": 1,\n  \"source\": \"custom.txt\",\n  \"page\": {\n    \"margins_mm\": { \"top\": 20, \"bottom\": 16, \"left\": 10, \"right\": 10 },\n    \"grid\": { \"columns\": 6, \"chars_per_column\": 12, \"font_size_mm\": 7.5, \"column_pitch_em\": 1.4, \"row_pitch_em\": 1.05 }\n  },\n  \"overlays\": []\n}\n",
        )
        .unwrap();
        let mut ws = Workspace::sample();
        ws.load_path(&src).unwrap();
        assert_eq!(ws.book().grid.columns, 6);
        assert_eq!(ws.book().grid.chars_per_column, 12);
        assert!((ws.book().grid.column_pitch / ws.book().grid.font_size - 1.4).abs() < 1e-5);
        assert!((ws.margins().top - 20.0 * MM).abs() < 1e-5);
        let sample = Workspace::sample();
        assert_eq!(sample.margins().top, KEBEN_MARGINS.top);
        assert_eq!(sample.book().grid.columns, 9);
        let svg = ws.render_svgs();
        assert!(!svg.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_pdfs_writes_one_pdf_per_preset() {
        let dir = std::env::temp_dir().join(format!("tenglu-pdf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ws = Workspace::sample();
        let files = ws.export_pdfs(&dir).unwrap();
        assert!(!files.is_empty());
        for path in &files {
            assert_eq!(path.extension().and_then(|e| e.to_str()), Some("pdf"));
            let bytes = std::fs::read(path).unwrap();
            assert!(bytes.starts_with(b"%PDF"), "{path:?}");
            assert!(bytes.windows(5).any(|w| w == b"%%EOF"));
        }
        // 矢量文字：子集字体、无整页 JPEG
        let first = &files[0];
        let bytes = std::fs::read(first).unwrap();
        assert!(
            !bytes.windows(9).any(|w| w == b"DCTDecode") && !bytes.windows(4).any(|w| w == b"JFIF"),
            "不得整页 JPEG 栅格，got {} bytes",
            bytes.len()
        );
        assert!(bytes.windows(8).any(|w| w == b"FontFile"), "应嵌入子集字体");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_writes_every_preset_and_the_overlays() {
        let dir = std::env::temp_dir().join(format!("tenglu-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ws = Workspace::sample();
        let files = ws.export_all(&dir).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        for preset in ["keben", "annotated", "modern", "baiwen"] {
            assert!(names.contains(&format!("xinjing-{preset}-leaf-1.svg")));
        }
        assert!(names.contains(&"xinjing.overlays.json".to_owned()));
        let annotated = std::fs::read_to_string(dir.join("xinjing-annotated-leaf-1.svg")).unwrap();
        assert!(annotated.contains("data-stamp"));
        let modern = std::fs::read_to_string(dir.join("xinjing-modern-leaf-1.svg")).unwrap();
        assert!(!modern.contains("data-stamp"));
        assert!(!modern.contains("<line") && !modern.contains("<polygon"));
        assert!(modern.contains('觀'));
        assert_eq!(ws.preset(), Preset::Keben, "导出不改当前预设");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn data_uri_escapes_markup() {
        let uri = svg_data_uri("<svg fill=\"#c0392b\">心</svg>");
        assert!(uri.starts_with("data:image/svg+xml,%3Csvg%20fill"));
        assert!(uri.contains("%23c0392b"));
        assert!(!uri.contains('<') && !uri.contains('#') && !uri.contains('"'));
    }

    // ———————————————————————— 左文右纸双向定位 ————————————————————————

    fn spot_text<'a>(ws: &'a Workspace, spot: &GlyphSpot) -> &'a str {
        &ws.source()[spot.span.start..spot.span.end]
    }

    fn position_of(ws: &Workspace, needle: &str, last: bool) -> (u32, u32) {
        let at = if last {
            ws.source().rfind(needle)
        } else {
            ws.source().find(needle)
        };
        offset_to_position(ws.source(), at.unwrap())
    }

    #[test]
    fn offsets_and_editor_positions_round_trip_in_utf16() {
        let src = "甲乙\n𠀀丙a\n";
        assert_eq!(offset_to_position(src, 0), (0, 0));
        assert_eq!(offset_to_position(src, 3), (0, 1));
        assert_eq!(offset_to_position(src, 7), (1, 0));
        // 𠀀 是 4 字节、2 个 UTF-16 码元
        assert_eq!(offset_to_position(src, 11), (1, 2));
        assert_eq!(offset_to_position(src, 12), (1, 2), "字中间向前取整");
        for offset in [0, 3, 6, 7, 11, 14, 15, src.len()] {
            let (line, column) = offset_to_position(src, offset);
            assert_eq!(position_to_offset(src, line, column), offset);
        }
        assert_eq!(position_to_offset(src, 0, 99), 6, "列越界夹到行尾");
        assert_eq!(position_to_offset(src, 9, 0), src.len(), "行越界夹到文末");
    }

    #[test]
    fn caret_on_a_char_highlights_its_cell() {
        let mut ws = Workspace::sample();
        assert!(ws.highlight().is_none());
        let (line, column) = position_of(&ws, "觀自在", false);
        ws.set_caret(line, column);
        let spot = *ws.highlight().expect("光标所在的字要高亮");
        assert_eq!(spot_text(&ws, &spot), "觀");
        assert_eq!((ws.leaf(), spot.page), (0, 0));
        // 光标停在夹注小字上：高亮小字格
        let (line, column) = position_of(&ws, "即觀世音", false);
        ws.set_caret(line, column);
        let small = *ws.highlight().unwrap();
        assert_eq!(spot_text(&ws, &small), "即");
        assert!(small.bounds.width < FONT);
    }

    #[test]
    fn selection_highlights_every_glyph_in_the_source_range() {
        let mut ws = Workspace::sample();
        // 「觀自在菩薩」在正文里连续排成多格
        let (line, col0) = position_of(&ws, "觀自在菩薩", false);
        let start = position_to_offset(ws.source(), line, col0);
        let end = start + "觀自在菩薩".len();
        let (_, col_end) = offset_to_position(ws.source(), end);
        ws.set_selection((line, col0), (line, col_end));
        let spots = ws.highlights();
        let texts: Vec<&str> = spots.iter().map(|s| spot_text(&ws, s)).collect();
        assert_eq!(texts, ["觀", "自", "在", "菩", "薩"], "{texts:?}");
        // 折叠选区仍只高亮光标那一格
        ws.set_caret(line, col0);
        assert_eq!(spot_text(&ws, ws.highlight().unwrap()), "觀");
        assert_eq!(ws.highlights().len(), 1);
    }

    #[test]
    fn caret_on_a_later_leaf_turns_the_page() {
        let mut ws = Workspace::sample();
        ws.set_preset(Preset::Modern);
        let (line, column) = position_of(&ws, "揭", true);
        ws.set_caret(line, column);
        assert_eq!(ws.leaf(), 1, "字在第 2 叶就翻过去");
        let spot = *ws.highlight().unwrap();
        assert_eq!(spot_text(&ws, &spot), "揭");
        ws.prev_leaf();
        assert!(ws.highlight().is_none(), "翻离那一叶就不画高亮");
        // 光标回到首叶的字：自动翻回
        ws.set_caret(position_of(&ws, "舍利子", false).0, 0);
        assert_eq!(ws.leaf(), 0);
    }

    #[test]
    fn editing_keeps_the_caret_following_the_text() {
        let mut ws = Workspace::sample();
        let (line, column) = position_of(&ws, "觀自在", false);
        ws.set_caret(line, column);
        // 在光标所在行前面插一段很长的文字：同一光标位置换成别的字，照样能定位
        let longer = ws
            .source()
            .replacen("# 般若", &format!("{}\n\n# 般若", "天".repeat(300)), 1);
        ws.set_source(&longer);
        let spot = *ws.highlight().expect("编辑后照样定位");
        assert_eq!(ws.leaf(), spot.page);
        // 写坏源文本：右侧保留上一版，但不再拿旧区间定位
        ws.set_source("{{");
        assert!(ws.error().is_some());
        assert!(ws.highlight().is_none());
        let first = ws.layout().source_map[0];
        let center = Point {
            x: first.bounds.x + 1.0,
            y: first.bounds.y + 1.0,
        };
        assert!(ws.click(center).is_none());
    }

    #[test]
    fn clicking_a_char_moves_the_editor_caret_to_it() {
        let mut ws = Workspace::sample();
        let target = *ws
            .layout()
            .source_map
            .iter()
            .find(|s| ws.source()[s.span.start..s.span.end] == *"照")
            .unwrap();
        let center = Point {
            x: target.bounds.x + target.bounds.width / 2.0,
            y: target.bounds.y + target.bounds.height / 2.0,
        };
        let (line, column, span) = ws.click(center).expect("点中字");
        assert_eq!(span, target.span);
        assert_eq!((line, column), offset_to_position(ws.source(), span.start));
        assert_eq!(ws.cursor(), Some(span.start));
        assert_eq!(ws.highlight().map(|s| s.span), Some(span));
        // 点空白处：不动光标
        assert!(
            ws.click(Point {
                x: -500.0,
                y: -500.0
            })
            .is_none()
        );
        assert_eq!(ws.cursor(), Some(span.start));
    }

    #[test]
    fn clicking_a_char_on_the_second_leaf_maps_to_its_line() {
        let mut ws = Workspace::sample();
        ws.set_preset(Preset::Modern);
        ws.next_leaf();
        let target = *ws.layout().source_map.iter().find(|s| s.page == 1).unwrap();
        let center = Point {
            x: target.bounds.x + target.bounds.width / 2.0,
            y: target.bounds.y + target.bounds.height / 2.0,
        };
        let (line, _, span) = ws.click(center).unwrap();
        assert_eq!(span, target.span);
        let expected = ws.source()[..span.start].matches('\n').count() as u32;
        assert_eq!(line, expected);
    }

    #[test]
    fn stamps_win_over_text_when_clicking() {
        let mut ws = Workspace::sample();
        let id = ws.stamps()[0].id.clone();
        let at = center_of(&ws, &id);
        assert!(ws.click(at).is_none(), "点在印上是选印，不是定位");
        assert_eq!(ws.selected().map(|s| s.id.clone()), Some(id));
        // 印匣选着印：点纸面是落印
        let before = ws.stamps().len();
        ws.arm(0);
        let glyph = ws.layout().source_map[5];
        let at = Point {
            x: glyph.bounds.x + 1.0,
            y: glyph.bounds.y + 1.0,
        };
        assert!(ws.click(at).is_none());
        assert_eq!(ws.stamps().len(), before + 1);
    }

    // ---- 阶段 B4：多样例切换与刻本预设 ----

    const B4_PREVIEWS: [(Sample, [&str; 2]); 2] = [
        (
            Sample::TongjianXu,
            [
                include_str!("../../samples/preview/tongjian-xu-b4-leaf1.svg"),
                include_str!("../../samples/preview/tongjian-xu-b4-leaf2.svg"),
            ],
        ),
        (
            Sample::TongjianJuan1,
            [
                include_str!("../../samples/preview/tongjian-juan1-b4-leaf1.svg"),
                include_str!("../../samples/preview/tongjian-juan1-b4-leaf2.svg"),
            ],
        ),
    ];

    #[test]
    fn tongjian_samples_open_as_keben_exactly_like_the_b4_previews() {
        for (sample, previews) in B4_PREVIEWS {
            let ws = Workspace::open(sample);
            assert_eq!(ws.current_sample(), sample);
            assert_eq!(ws.preset(), Preset::Keben);
            assert!(ws.is_keben());
            assert!(ws.error().is_none(), "{:?}", ws.error());
            assert_eq!(ws.leaves(), 2);
            let svgs = ws.render_svgs();
            for (i, want) in previews.iter().enumerate() {
                assert!(
                    svgs[i] == *want,
                    "{} 第 {} 叶与 B4 基准预览不一致",
                    sample.key(),
                    i + 1
                );
            }
        }
    }

    #[test]
    fn switching_samples_resets_the_workspace_and_every_preset_still_works() {
        let mut ws = Workspace::sample();
        ws.set_preset(Preset::Modern);
        ws.next_leaf();
        ws.set_caret(8, 0);
        ws.open_sample(Sample::TongjianXu);
        assert_eq!(ws.source(), XU_SOURCE);
        assert_eq!(ws.preset(), Preset::Keben);
        assert_eq!(ws.leaf(), 0);
        assert!(ws.armed().is_none() && ws.selected().is_none() && ws.cursor().is_none());
        assert_eq!(stamp_ids(&ws), ["luling", "chengzhai", "yang-wanli-yin"]);
        // 刻本：扁平墨黑双鱼尾、朱色书名线 / 专名线、空心细朱圈
        let first = &ws.layout().pages[0];
        assert_eq!(first.polygons().count(), 2);
        assert!(first.strokes().any(|s| s.color == Color::Vermilion));
        assert!(first.marks().any(|m| !m.filled));
        // 同一文本切到现代本：无框无印、标点占格
        ws.set_preset(Preset::Modern);
        assert!(ws.error().is_none());
        assert!(stamp_ids(&ws).is_empty());
        for page in &ws.layout().pages {
            assert_eq!(page.strokes().count(), 0);
            assert_eq!(page.polygons().count(), 0);
        }
        let text: String = ws.layout().pages.iter().map(|p| p.text()).collect();
        assert!(
            text.contains("子袁子") && text.contains('︽'),
            "现代本书名号竖排：{text}"
        );
        // 白文本：不出标点、不画圈、不盖章
        ws.set_preset(Preset::Baiwen);
        assert!(ws.error().is_none());
        assert_eq!(ws.leaves(), 2);
        assert!(stamp_ids(&ws).is_empty());
        assert!(ws.layout().pages.iter().all(|p| p.marks().count() == 0));
        // 批校本：乌丝栏双黑鱼尾，侧车列格印照落
        ws.set_preset(Preset::Annotated);
        assert!(ws.error().is_none(), "{:?}", ws.error());
        assert_eq!(stamp_ids(&ws).len(), 3);
        assert_eq!(ws.leaves(), 2);
        // 卷一
        ws.open_sample(Sample::TongjianJuan1);
        assert_eq!(ws.preset(), Preset::Keben);
        assert_eq!(stamp_ids(&ws), ["jianan", "jizhong", "yuan-shu-zhi-yin"]);
        let text: String = ws.layout().pages.iter().map(|p| p.text()).collect();
        assert!(text.contains("三家分晉") && text.contains("趙襄子"));
        // 回到《心经》：一切照旧
        ws.open_sample(Sample::Xinjing);
        assert_eq!(ws.source(), SAMPLE_SOURCE);
        assert_eq!(ws.preset(), Preset::Keben);
        assert_eq!(stamp_ids(&ws), ["yinshou", "yajiao", "luokuan"]);
        assert_eq!(ws, Workspace::sample());
    }

    #[test]
    fn keben_preset_also_sets_the_heart_sutra() {
        let mut ws = Workspace::sample();
        ws.set_preset(Preset::Keben);
        assert!(ws.error().is_none(), "{:?}", ws.error());
        assert!(ws.is_keben());
        assert_eq!(ws.margins().top, KEBEN_MARGINS.top);
        assert!(
            ws.render_svgs()[0].contains(r##"fill="#faf6ee""##),
            "《心經》是极浅米宣纸"
        );
        let text: String = ws.layout().pages.iter().map(|p| p.text()).collect();
        assert!(text.contains('觀'));
    }

    #[test]
    fn tongjian_leaves_turn_and_locate_both_ways() {
        let mut ws = Workspace::open(Sample::TongjianJuan1);
        ws.prev_leaf();
        assert_eq!(ws.leaf(), 0);
        ws.next_leaf();
        ws.next_leaf();
        assert_eq!(ws.leaf(), 1);
        // 右 → 左：点第 2 叶上的字，光标跳到它所在的源文本行
        let target = *ws.layout().source_map.iter().find(|s| s.page == 1).unwrap();
        let center = Point {
            x: target.bounds.x + target.bounds.width / 2.0,
            y: target.bounds.y + target.bounds.height / 2.0,
        };
        let (line, _, span) = ws.click(center).unwrap();
        assert_eq!(span, target.span);
        assert_eq!(line, ws.source()[..span.start].matches('\n').count() as u32);
        // 左 → 右：光标放回首段「初」，纸面翻回第 1 叶并高亮它
        let (line, column) = position_of(&ws, "初，_智宣子_", false);
        ws.set_caret(line, column);
        assert_eq!(ws.leaf(), 0);
        let spot = *ws.highlight().unwrap();
        assert_eq!(spot_text(&ws, &spot), "初");
        // 卷尾题在第 2 叶最左列
        let (line, column) = position_of(&ws, "> 通鑑紀事本末卷一", true);
        ws.set_caret(line, column + 2);
        assert_eq!(ws.leaf(), 1);
        assert_eq!(spot_text(&ws, ws.highlight().unwrap()), "通");
        // 坐标在刻本留白下也能来回换算
        let at = Point { x: 321.0, y: 45.0 };
        let (px, py) = ws.to_paper(at);
        assert_eq!(ws.to_page(px, py), at);
    }

    #[test]
    fn tongjian_seals_select_drag_and_stamp_box_place() {
        let mut ws = Workspace::open(Sample::TongjianJuan1);
        let before = center_of(&ws, "jianan");
        assert!(ws.press(before));
        assert_eq!(ws.selected().map(|s| s.id.as_str()), Some("jianan"));
        ws.drag_selected(3.0, 6.0);
        let after = center_of(&ws, "jianan");
        assert!((after.x - before.x - 3.0).abs() < 1e-3 && (after.y - before.y - 6.0).abs() < 1e-3);
        assert!(matches!(
            ws.selected().unwrap().anchor,
            StampAnchor::Cell { .. }
        ));
        // 印匣落一方，只在刻本可见
        ws.arm(2);
        let (w, h) = ws.page_size();
        ws.press(Point {
            x: w * 0.75,
            y: h * 0.9,
        });
        assert_eq!(ws.stamps().len(), 4);
        assert_eq!(ws.stamps()[3].visible_in, ["keben"]);
        assert_eq!(stamp_ids(&ws).len(), 4);
        ws.set_preset(Preset::Annotated);
        assert_eq!(stamp_ids(&ws).len(), 3);
    }

    #[test]
    fn tongjian_export_writes_keben_and_every_other_preset() {
        let dir = std::env::temp_dir().join(format!("tenglu-export-b4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ws = Workspace::open(Sample::TongjianXu);
        let files = ws.export_all(&dir).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        for preset in ["keben", "annotated", "modern", "baiwen"] {
            assert!(
                names.contains(&format!("tongjian-xu-{preset}-leaf-1.svg")),
                "{names:?}"
            );
        }
        assert!(names.contains(&"tongjian-xu.overlays.json".to_owned()));
        let keben = std::fs::read_to_string(dir.join("tongjian-xu-keben-leaf-2.svg")).unwrap();
        assert!(keben == B4_PREVIEWS[0].1[1], "刻本导出就是 B4 基准预览");
        let json = std::fs::read_to_string(dir.join("tongjian-xu.overlays.json")).unwrap();
        assert_eq!(parse_overlays(&json).unwrap().len(), 3);
        assert_eq!(ws.preset(), Preset::Keben, "导出不改当前预设");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // ---- 阶段 C1：《心經》雅墨刻本与精修批校本 ----

    const C1_PREVIEWS: [(Preset, &str); 3] = [
        (
            Preset::Keben,
            include_str!("../../samples/preview/xinjing-keben-leaf-1.svg"),
        ),
        (
            Preset::Annotated,
            include_str!("../../samples/preview/xinjing-leaf-1.svg"),
        ),
        (
            Preset::Baiwen,
            include_str!("../../samples/preview/xinjing-baiwen-leaf-1.svg"),
        ),
    ];

    #[test]
    fn xinjing_presets_render_exactly_like_the_c1_previews() {
        for (preset, want) in C1_PREVIEWS {
            let mut ws = Workspace::open(Sample::Xinjing);
            ws.set_preset(preset);
            assert!(ws.error().is_none(), "{preset:?} {:?}", ws.error());
            assert_eq!(ws.leaves(), 1, "{preset:?} 一叶收全经");
            assert!(
                ws.render_svgs()[0] == want,
                "{preset:?} 与 C1 基准预览不一致"
            );
        }
    }

    #[test]
    fn xinjing_keben_is_xuan_paper_kaishu_with_ink_frame_and_cell_seals() {
        let ws = Workspace::sample();
        assert_eq!(ws.paper(), Paper::Xuan);
        assert!(ws.uses_kaishu() && ws.is_keben());
        let page = &ws.layout().pages[0];
        // 扁平墨黑双鱼尾；外框是墨色实体，界行是发丝淡灰，没有深绛与朱丝
        assert_eq!(page.polygons().count(), 2);
        assert!(page.polygons().all(|p| p.fill == Some(Color::Ink)));
        assert!(page.strokes().any(|s| s.color == Color::Hairline));
        assert!(page.strokes().all(|s| s.color != Color::Crimson));
        assert!(page.marks().any(|m| !m.filled), "空心细朱圈");
        // 三方小印都在版框之内、不超过一个字宽
        let (w, h) = ws.page_size();
        for stamp in page.stamps() {
            assert!(stamp.width <= FONT && stamp.height <= FONT, "{}", stamp.id);
            assert!(stamp.center.x > 0.0 && stamp.center.x < w);
            assert!(stamp.center.y > 0.0 && stamp.center.y < h);
        }
        // 批校本、白文本也是宣纸楷体，现代本宣纸宋体
        for (preset, kaishu) in [
            (Preset::Annotated, true),
            (Preset::Baiwen, true),
            (Preset::Modern, false),
        ] {
            let mut ws = ws.clone();
            ws.set_preset(preset);
            assert_eq!((ws.paper(), ws.uses_kaishu()), (Paper::Xuan, kaishu));
        }
        // 《通鑑》的批校本不受影响：仿古纸
        let mut tj = Workspace::open(Sample::TongjianXu);
        tj.set_preset(Preset::Annotated);
        assert_eq!((tj.paper(), tj.uses_kaishu()), (Paper::Antique, false));
    }
    #[test]
    fn dismiss_floating_puts_down_the_seal_and_clears_the_selection() {
        let mut w = Workspace::sample();
        assert!(!w.dismiss_floating());
        w.arm(1);
        assert!(w.armed().is_some());
        assert!(w.dismiss_floating());
        assert!(w.armed().is_none());
        w.arm(1);
        let (pw, ph) = w.page_size();
        w.click(Point {
            x: pw * 0.5,
            y: ph * 0.5,
        });
        assert!(w.selected().is_some());
        assert!(w.dismiss_floating());
        assert!(w.selected().is_none());
        assert!(!w.dismiss_floating());
    }

    #[test]
    fn escape_peels_one_layer_at_a_time() {
        let mut w = Workspace::sample();
        assert_eq!(w.escape_step(false), EscapeStep::Nothing);
        // 印匣开着、手里有印、纸上有选中的印：先放印，再关面板，最后取消选中
        w.arm(1);
        let (pw, ph) = w.page_size();
        w.click(Point {
            x: pw * 0.5,
            y: ph * 0.5,
        });
        assert!(w.selected().is_some());
        w.arm(0);
        assert_eq!(w.escape_step(true), EscapeStep::Armed);
        assert!(w.armed().is_none() && w.selected().is_some());
        assert_eq!(w.escape_step(true), EscapeStep::Tray);
        assert!(w.selected().is_some());
        assert_eq!(w.escape_step(false), EscapeStep::Selection);
        assert!(w.selected().is_none());
        assert_eq!(w.escape_step(false), EscapeStep::Nothing);
    }

    #[test]
    fn clicking_blank_paper_deselects_without_moving_the_caret() {
        let mut w = Workspace::sample();
        w.arm(1);
        let (pw, ph) = w.page_size();
        let at = Point {
            x: pw * 0.5,
            y: ph * 0.5,
        };
        assert!(w.click(at).is_none());
        assert!(w.selected().is_some());
        let before = w.cursor();
        // 版心 / 列缝上没有字，也没有印：只取消选中
        assert!(w.stamp_at(Point { x: 1.0, y: 1.0 }).is_none());
        assert!(w.click(Point { x: 1.0, y: 1.0 }).is_none());
        assert!(w.selected().is_none());
        assert_eq!(w.cursor(), before);
    }

    #[test]
    fn dirty_after_source_or_stamp_edit_and_clean_after_save() {
        let dir = std::env::temp_dir().join(format!(
            "tenglu-dirty-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut ws = Workspace::sample();
        assert!(!ws.is_dirty());
        assert!(matches!(ws.doc_kind(), DocKind::Sample(Sample::Xinjing)));

        ws.set_source(&format!("{}\n", ws.source()));
        assert!(ws.is_dirty(), "改源文本应标脏");
        ws.open_sample(Sample::Xinjing);
        assert!(!ws.is_dirty(), "重新打开样例应干净");

        // 拖章
        let c = ws
            .layout()
            .pages
            .iter()
            .flat_map(|p| p.stamps())
            .find(|s| s.id == "yinshou")
            .unwrap()
            .center;
        assert!(ws.press(c));
        ws.drag_selected(2.0, 0.0);
        assert!(ws.is_dirty(), "挪印应标脏");

        let path = dir.join("copy.txt");
        ws.save_as(&path).unwrap();
        assert!(!ws.is_dirty());
        assert!(matches!(ws.doc_kind(), DocKind::File { .. }));
        assert!(dir.join("copy.tenglu.json").exists());

        // 再改再保存
        ws.set_source(&ws.source().replace("觀自在", "觀自在菩薩"));
        assert!(ws.is_dirty());
        assert_eq!(ws.save().unwrap().as_deref(), Some(path.as_path()));
        assert!(!ws.is_dirty());

        let mut again = Workspace::sample();
        again.load_path(&path).unwrap();
        assert!(!again.is_dirty());
        assert_eq!(again.source(), ws.source());
        assert_eq!(again.stamps().len(), ws.stamps().len());

        again.new_blank();
        assert!(!again.is_dirty());
        assert!(matches!(again.doc_kind(), DocKind::Untitled));
        assert_eq!(again.document_title(), "未命名");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_document_banxin_uses_source_title_not_xinjing() {
        let dir = std::env::temp_dir().join(format!(
            "tenglu-banxin-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("essay.txt");
        std::fs::write(&src, "# 陋室銘\n\n山不在高，有仙則名。\n").unwrap();
        // 侧车 meta.title 故意写成别的，源文本篇名应优先
        std::fs::write(
            dir.join("essay.tenglu.json"),
            "{\n  \"tenglu\": 1,\n  \"source\": \"essay.txt\",\n  \"meta\": { \"title\": \"侧车旧题\" },\n  \"overlays\": []\n}\n",
        )
        .unwrap();
        let mut ws = Workspace::sample();
        ws.load_path(&src).unwrap();
        assert_eq!(ws.document_title(), "陋室銘");
        let banxin = ws.book().banxin.expect("刻本应有版心");
        assert_eq!(banxin.title, "陋室銘");
        let svg = ws.render_svgs();
        assert!(!svg.is_empty());
        let body: String = svg[0]
            .split('<')
            .filter_map(|chunk| chunk.split('>').nth(1))
            .collect();
        assert!(
            body.contains("陋") && body.contains("室") && body.contains("銘"),
            "版心篇名应出现在 SVG 文本里"
        );
        // 内置样例仍是「心經」
        let sample = Workspace::sample();
        assert_eq!(
            sample.book().banxin.as_ref().unwrap().title,
            Sample::Xinjing.title()
        );

        // 无篇名行时退到侧车 meta.title
        std::fs::write(&src, "山不在高，有仙則名。\n").unwrap();
        ws.load_path(&src).unwrap();
        assert_eq!(ws.document_title(), "侧车旧题");
        assert_eq!(ws.book().banxin.as_ref().unwrap().title, "侧车旧题");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cross_leaf_selection_highlights_on_each_leaf() {
        let mut ws = Workspace::sample();
        ws.set_preset(Preset::Modern);
        assert!(ws.leaves() >= 2, "现代本至少两叶");
        // 从首叶一个字选到次叶「揭」，选区跨叶
        let (l0, c0) = position_of(&ws, "觀自在", false);
        let (l1, c1) = position_of(&ws, "揭", true);
        let end = position_to_offset(ws.source(), l1, c1) + "揭".len();
        let (lend, cend) = offset_to_position(ws.source(), end);
        ws.set_selection((l0, c0), (lend, cend));
        assert_eq!(ws.leaf(), 1, "光标叶跟随选区头");
        let on_leaf1: Vec<&str> = ws.highlights().iter().map(|s| spot_text(&ws, s)).collect();
        assert!(on_leaf1.contains(&"揭"), "第 2 叶应标出揭: {on_leaf1:?}");
        // 手动翻回第 1 叶：选区保留，该叶上的字仍高亮
        ws.prev_leaf();
        assert_eq!(ws.leaf(), 0);
        let on_leaf0: Vec<&str> = ws.highlights().iter().map(|s| spot_text(&ws, s)).collect();
        assert!(on_leaf0.contains(&"觀"), "第 1 叶应标出觀: {on_leaf0:?}");
        assert!(!on_leaf0.contains(&"揭"), "当前叶不该画出另一叶的字");
        ws.next_leaf();
        assert_eq!(ws.leaf(), 1);
        assert!(ws.highlights().iter().any(|s| spot_text(&ws, s) == "揭"));
    }

    #[test]
    fn layout_panel_updates_sidecar_and_marks_dirty() {
        let mut ws = Workspace::sample();
        ws.new_blank();
        assert!(!ws.is_dirty());
        ws.update_page_layout(|p| {
            p.columns = Some(6);
            p.chars_per_column = Some(12);
        });
        assert!(ws.is_dirty(), "改版式应标脏");
        assert_eq!(ws.book().grid.columns, 6);
        assert_eq!(ws.book().grid.chars_per_column, 12);
        let sc = ws.sidecar_text.as_deref().unwrap_or("");
        assert!(
            sc.contains("\"columns\": 6") || sc.contains("\"columns\":6"),
            "{sc}"
        );
    }

    #[test]
    fn user_modern_adopts_sidecar_columns_sample_modern_does_not() {
        let dir = std::env::temp_dir().join(format!(
            "tenglu-modern-cols-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("essay.txt");
        std::fs::write(&src, "# 試\n\n甲乙丙丁戊己。\n").unwrap();
        std::fs::write(
            dir.join("essay.tenglu.json"),
            "{\n  \"tenglu\": 1,\n  \"source\": \"essay.txt\",\n  \"page\": { \"grid\": { \"columns\": 5, \"chars_per_column\": 10 } },\n  \"overlays\": []\n}\n",
        )
        .unwrap();
        let mut ws = Workspace::sample();
        ws.load_path(&src).unwrap();
        ws.set_preset(Preset::Modern);
        assert_eq!(ws.book().grid.columns, 5, "用户文稿现代本跟侧车列数");
        let mut sample = Workspace::sample();
        sample.set_preset(Preset::Modern);
        assert_eq!(sample.book().grid.columns, 16, "内置现代本仍是 16");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
