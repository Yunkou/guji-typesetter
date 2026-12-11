//! 把 `samples/xinjing.txt` 排成 SVG 预览，输出到 `samples/preview/`：
//!
//! - `xinjing-{normal,judou,baiwen}.svg`：单网格三态对比（阶段 0，无版框）
//! - `xinjing-leaf-{1,2,…}.svg`：古籍批校本的整叶（阶段 2–4）——直接排 `Document`：
//!   卷首题 + 署名夹注、句读、双行夹注、校改显痕、朱色侧批与眉批、地脚墨色脚注、
//!   四周双边乌丝栏、双黑鱼尾版心，并按侧车落下引首 / 压角 / 落款章
//! - `xinjing-modern-leaf-{1,2,…}.svg`：现代标点（避头尾 + 挤压）+ 净本，无版框、无界行、无版心
//!   （`presets.modern.show.ruling / banxin = false`，单页连续 16 列）；只留夹注与脚注、不盖印章
//! - `xinjing-baiwen-leaf-{1,2,…}.svg`：影刻白文本——无标点、净本、不画批注，只盖压角章
//!
//! ```sh
//! cargo run -p guji-svg --example xinjing_svg            # 输出到 samples/preview/
//! cargo run -p guji-svg --example xinjing_svg -- /tmp    # 或指定目录
//! ```

use guji_engine::{
    BanxinSpec, BookSpec, DisplayList, FrameStyle, LayoutOptions, NoteOptions, PageSpec, PunctMode,
    RevisionMode, RevisionView, RulingKind, RulingSpec, VerticalGrid, parse,
};
use guji_svg::{Margins, SvgOptions, parse_overlays, render, render_pages};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 字号（引擎单位）。侧车里字号 7.5mm，所以 1mm = 4 单位。
const FONT: f32 = 30.0;
const MM: f32 = FONT / 7.5;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let samples = root.join("samples");
    let out_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| samples.join("preview"));
    std::fs::create_dir_all(&out_dir)?;

    let doc = parse(&std::fs::read_to_string(samples.join("xinjing.txt"))?)?;
    let body = doc.body_text(RevisionView::Revised);

    // —— 阶段 0：单网格三态对比 ——
    let grid = VerticalGrid::new(PageSpec::new(18, 20, FONT));
    let (width, height) = grid.spec().block_size();
    let options = SvgOptions::new(width, height).with_margins(Margins::uniform(30.0));
    for (mode, name) in [
        (PunctMode::Normal, "normal"),
        (PunctMode::Judou, "judou"),
        (PunctMode::None, "baiwen"),
    ] {
        let page = grid.layout_punct(&body, mode);
        let path = out_dir.join(format!("xinjing-{name}.svg"));
        std::fs::write(&path, render(&page, &options))?;
        println!(
            "{:<7} {} 字 {} 标记 → {}",
            name,
            page.glyphs().count(),
            page.marks().count(),
            path.canonicalize()?.display()
        );
    }

    // —— 阶段 2–4：整叶 + 批注 + 侧车印章 ——
    let sidecar = std::fs::read_to_string(samples.join("xinjing.tenglu.json"))?;
    let stamps = parse_overlays(&sidecar)?;
    let assets = load_stamp_assets(&samples, &stamps)?;

    let (top_mm, bottom_mm) = (32.0, 24.0);
    let paper = SvgOptions::new(0.0, 0.0)
        .with_margins(Margins {
            top: top_mm * MM,
            bottom: bottom_mm * MM,
            left: 14.0 * MM,
            right: 14.0 * MM,
        })
        .with_stamp_assets(assets);
    let notes = NoteOptions::all().with_rooms(top_mm / 7.5, bottom_mm / 7.5);
    let annotated = LayoutOptions::new(PunctMode::Judou)
        .with_revision(RevisionMode::Annotated)
        .with_notes(notes)
        .run_on();
    let modern = LayoutOptions::new(PunctMode::Normal)
        .with_revision(RevisionMode::Clean)
        .with_notes(notes.show(false, false, true))
        .run_on();

    // 批校本：presets.annotated.show.overlays = true
    let mut annotated_layout = book().place_document(&doc, &annotated);
    book().place_overlays(&mut annotated_layout, &stamps, Some("annotated"))?;
    write_leaves(&annotated_layout.pages, &paper, &out_dir, "xinjing-leaf")?;

    // 现代本：presets.modern.show.overlays = false → 不盖章
    let modern_pages = modern_book().layout_document(&doc, &modern);
    write_leaves(&modern_pages, &paper, &out_dir, "xinjing-modern-leaf")?;

    // 影刻白文本：presets.baiwen —— 无标点、净本、不画批注，只盖 visible_in 含 baiwen 的章
    let baiwen = LayoutOptions::new(PunctMode::None)
        .with_revision(RevisionMode::Clean)
        .with_notes(notes.show(false, false, false))
        .run_on();
    let mut baiwen_layout = book().place_document(&doc, &baiwen);
    book().place_overlays(&mut baiwen_layout, &stamps, Some("baiwen"))?;
    write_leaves(
        &baiwen_layout.pages,
        &paper,
        &out_dir,
        "xinjing-baiwen-leaf",
    )?;
    Ok(())
}

fn load_stamp_assets(
    samples: &Path,
    stamps: &[guji_engine::StampSpec],
) -> Result<BTreeMap<String, String>, Box<dyn std::error::Error>> {
    let mut assets = BTreeMap::new();
    for stamp in stamps {
        if assets.contains_key(&stamp.asset) {
            continue;
        }
        let path = samples.join(&stamp.asset);
        assets.insert(stamp.asset.clone(), std::fs::read_to_string(path)?);
    }
    Ok(assets)
}

/// 每叶写一份 SVG，并删掉上次多出来的旧叶。
fn write_leaves(
    pages: &[DisplayList],
    paper: &SvgOptions,
    out_dir: &Path,
    prefix: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    for (index, svg) in render_pages(pages, paper).iter().enumerate() {
        let path = out_dir.join(format!("{prefix}-{}.svg", index + 1));
        std::fs::write(&path, svg)?;
        println!(
            "{:<22} 正文 {} 字 / 小字 {} / 印 {} → {}",
            path.file_name().unwrap().to_string_lossy(),
            pages[index].glyphs().filter(|g| g.size == FONT).count(),
            pages[index]
                .glyphs()
                .filter(|g| g.size < FONT * 0.7)
                .count(),
            pages[index].stamps().count(),
            path.canonicalize()?.display()
        );
    }
    let keep = pages.len();
    for entry in std::fs::read_dir(out_dir)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if let Some(rest) = name.strip_prefix(&format!("{prefix}-"))
            && let Some(num) = rest.strip_suffix(".svg")
            && num.parse::<usize>().ok().is_some_and(|n| n > keep)
        {
            let _ = std::fs::remove_file(&path);
        }
    }
    Ok(())
}

fn book() -> BookSpec {
    let grid = PageSpec::new(8, 16, FONT).with_column_pitch_em(1.35);
    let mut ruling = RulingSpec::wusi(FONT);
    ruling.outer_width = 0.7 * MM;
    ruling.inner_width = 0.25 * MM;
    ruling.gap = 1.2 * MM;
    ruling.line_width = 0.2 * MM;
    BookSpec::new(grid)
        .with_ruling(ruling)
        .spread(BanxinSpec::new(1.6 * FONT, "心經"))
}

/// 现代整理本：无版框、无界行、无版心，单页连续 16 列 × 16 字（与筒子页 8 + 8 列同容量）。
fn modern_book() -> BookSpec {
    BookSpec::new(PageSpec::new(16, 16, FONT).with_column_pitch_em(1.35)).with_ruling(
        RulingSpec::wusi(FONT)
            .with_kind(RulingKind::None)
            .with_frame(FrameStyle::None),
    )
}
