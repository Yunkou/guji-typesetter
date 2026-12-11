//! 把 `samples/xinjing.txt` 排成 SVG 预览，输出到 `samples/preview/`：
//!
//! - `xinjing-{normal,judou,baiwen}.svg`：单网格三态对比（阶段 0，无版框）
//! - `xinjing-leaf-{1,2,…}.svg`：古籍批校本的整叶（阶段 2、3）——直接排 `Document`：
//!   卷首题 + 署名夹注、句读、双行夹注、校改显痕、朱色侧批与眉批、地脚墨色脚注、
//!   四周双边乌丝栏、双黑鱼尾版心
//! - `xinjing-modern-leaf-{1,2,…}.svg`：现代标点（避头尾 + 挤压）+ 净本，同一套乌丝栏与版心；
//!   按侧车 `presets.modern.show` 只留脚注，不画侧批、眉批
//!
//! ```sh
//! cargo run -p guji-svg --example xinjing_svg            # 输出到 samples/preview/
//! cargo run -p guji-svg --example xinjing_svg -- /tmp    # 或指定目录
//! ```

use guji_engine::{
    BanxinSpec, BookSpec, DisplayList, LayoutOptions, NoteOptions, PageSpec, PunctMode,
    RevisionMode, RevisionView, RulingSpec, VerticalGrid, parse,
};
use guji_svg::{Margins, SvgOptions, render, render_pages};
use std::path::PathBuf;

/// 字号（引擎单位）。侧车里字号 7.5mm，所以 1mm = 4 单位。
const FONT: f32 = 30.0;
const MM: f32 = FONT / 7.5;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("samples/preview"));
    std::fs::create_dir_all(&out_dir)?;

    let doc = parse(&std::fs::read_to_string(root.join("samples/xinjing.txt"))?)?;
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

    // —— 阶段 2、3：直接排 Document 的整叶 ——
    // 侧车 margins_mm：天头 32、地脚 24、左右 14；天头地脚高折成正文 em 交给引擎排眉批、脚注
    let (top_mm, bottom_mm) = (32.0, 24.0);
    let paper = SvgOptions::new(0.0, 0.0).with_margins(Margins {
        top: top_mm * MM,
        bottom: bottom_mm * MM,
        left: 14.0 * MM,
        right: 14.0 * MM,
    });
    let notes = NoteOptions::all().with_rooms(top_mm / 7.5, bottom_mm / 7.5);
    let annotated = LayoutOptions::new(PunctMode::Judou)
        .with_revision(RevisionMode::Annotated)
        .with_notes(notes)
        .run_on();
    let modern = LayoutOptions::new(PunctMode::Normal)
        .with_revision(RevisionMode::Clean)
        .with_notes(notes.show(false, false, true))
        .run_on();
    for (options, prefix) in [(annotated, "xinjing-leaf"), (modern, "xinjing-modern-leaf")] {
        let pages = book().layout_document(&doc, &options);
        write_leaves(&pages, &paper, &out_dir, prefix)?;
    }
    Ok(())
}

/// 每叶写一份 SVG，并删掉上次多出来的旧叶。
fn write_leaves(
    pages: &[DisplayList],
    paper: &SvgOptions,
    out_dir: &std::path::Path,
    prefix: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    for (index, svg) in render_pages(pages, paper).iter().enumerate() {
        let path = out_dir.join(format!("{prefix}-{}.svg", index + 1));
        std::fs::write(&path, svg)?;
        println!(
            "{prefix}-{}  {} 字 {} 小字（夹注 / 校改 / 批注）{} 标记 → {}",
            index + 1,
            pages[index].glyphs().filter(|g| g.size == FONT).count(),
            pages[index]
                .glyphs()
                .filter(|g| g.size < FONT * 0.7)
                .count(),
            pages[index].marks().count(),
            path.canonicalize()?.display()
        );
    }
    let mut stale = pages.len() + 1;
    while std::fs::remove_file(out_dir.join(format!("{prefix}-{stale}.svg"))).is_ok() {
        stale += 1;
    }
    Ok(())
}

/// 侧车 `page.grid` + `ruling` + `banxin`：每半叶 8 列 × 16 字、列距 1.35em、
/// 四周双边乌丝栏、版心宽 1.6em 双黑鱼尾。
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
