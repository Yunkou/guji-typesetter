//! 把 `samples/xinjing.txt` 排成 SVG 预览，输出到 `samples/preview/`：
//!
//! - `xinjing-{normal,judou,baiwen}.svg`：单网格三态对比（阶段 0，无版框）
//! - `xinjing-keben-leaf-{1,…}.svg`：阶段 C1 **雅墨刻本**——极浅米宣纸、楷体、清瘦墨框 + 发丝界行、
//!   三段式版心 + 扁平黑鱼尾、空心细朱圈，一叶收全经，按侧车落列格对齐小印
//! - `xinjing-leaf-{1,2,…}.svg`：古籍批校本的整叶（阶段 2–4，C1 精修）——同一版式上再排
//!   校改显痕、朱色侧批与眉批、地脚墨色脚注、双行夹注，并按侧车落下小印
//! - `xinjing-modern-leaf-{1,2,…}.svg`：现代标点（避头尾 + 挤压）+ 净本，无版框、无界行、无版心
//!   （`presets.modern.show.ruling / banxin = false`，单页连续 16 列）；只留夹注与脚注、不盖印章
//! - `xinjing-baiwen-leaf-{1,2,…}.svg`：影刻白文本——无标点、净本、不画批注，只盖压角章
//!
//! 刻本 / 批校本 / 白文本三份共用 `support/xinjing_c1.rs` 的行款与版式（测试 `tests/xinjing_c1.rs` 同源）。
//!
//! ```sh
//! cargo run -p guji-svg --example xinjing_svg            # 输出到 samples/preview/
//! cargo run -p guji-svg --example xinjing_svg -- /tmp    # 或指定目录
//! ```

#[path = "support/xinjing_c1.rs"]
mod c1;

use c1::{FONT, MM, Preset};
use guji_engine::{
    BookSpec, DisplayList, FrameStyle, LayoutOptions, NoteOptions, PageSpec, PunctMode,
    RevisionView, RulingKind, RulingSpec, VerticalGrid, parse,
};
use guji_svg::{Margins, SvgOptions, XUAN_PAPER, render, render_pages};
use std::path::{Path, PathBuf};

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

    // —— 阶段 0：单网格三态对比（C1 起同样是浅宣纸楷体） ——
    let grid = VerticalGrid::new(PageSpec::new(18, 20, FONT));
    let (width, height) = grid.spec().block_size();
    let options = SvgOptions::kaishu_xuan(width, height).with_margins(Margins::uniform(30.0));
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

    // —— 阶段 C1：雅墨刻本、古籍批校本、影刻白文本（共用 support/xinjing_c1.rs） ——
    for preset in Preset::ALL {
        let layout = c1::layout(preset);
        write_leaves(
            &layout.pages,
            &c1::paper(preset),
            &out_dir,
            preset.file_prefix(),
        )?;
    }

    // —— 现代本：presets.modern.show.overlays = false → 不盖章；无框无界行无版心 ——
    let modern_paper = SvgOptions::new(0.0, 0.0)
        .with_paper(Some(XUAN_PAPER))
        .with_margins(Margins {
            top: 32.0 * MM,
            bottom: 24.0 * MM,
            left: 14.0 * MM,
            right: 14.0 * MM,
        });
    let notes = NoteOptions::all().with_rooms(32.0 / 7.5, 24.0 / 7.5);
    let modern = LayoutOptions::new(PunctMode::Normal)
        .with_revision(guji_engine::RevisionMode::Clean)
        .with_notes(notes.show(false, false, true))
        .run_on();
    let modern_pages = modern_book().layout_document(&doc, &modern);
    write_leaves(
        &modern_pages,
        &modern_paper,
        &out_dir,
        "xinjing-modern-leaf",
    )?;
    Ok(())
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

/// 现代整理本：无版框、无界行、无版心，单页连续 16 列 × 16 字（与筒子页 8 + 8 列同容量）。
fn modern_book() -> BookSpec {
    BookSpec::new(PageSpec::new(16, 16, FONT).with_column_pitch_em(1.35)).with_ruling(
        RulingSpec::wusi(FONT)
            .with_kind(RulingKind::None)
            .with_frame(FrameStyle::None),
    )
}
