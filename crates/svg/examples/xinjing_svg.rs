//! 把 `samples/xinjing.txt` 排成 SVG 预览，输出到 `samples/preview/`：
//!
//! - `xinjing-{normal,judou,baiwen}.svg`：单网格三态对比（阶段 0，无版框）
//! - `xinjing-leaf-{1,2,…}.svg`：古籍批校本的整叶——筒子页、四周双边乌丝栏、
//!   双黑鱼尾版心（「心經」+ 叶码）、句读，按 `samples/xinjing.tenglu.json` 的行款分页
//!
//! ```sh
//! cargo run -p guji-svg --example xinjing_svg            # 输出到 samples/preview/
//! cargo run -p guji-svg --example xinjing_svg -- /tmp    # 或指定目录
//! ```

use guji_engine::{
    BanxinSpec, Block, BookSpec, Document, Inline, PageSpec, PunctMode, RevisionView, RulingSpec,
    VerticalGrid, parse,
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

    // —— 阶段 1：整叶（批校本：句读 + 乌丝栏 + 版心） ——
    let pages = book().layout(&leaf_text(&doc), PunctMode::Judou);
    let paper = SvgOptions::new(0.0, 0.0).with_margins(Margins {
        top: 32.0 * MM,
        bottom: 24.0 * MM,
        left: 14.0 * MM,
        right: 14.0 * MM,
    });
    for (index, svg) in render_pages(&pages, &paper).iter().enumerate() {
        let path = out_dir.join(format!("xinjing-leaf-{}.svg", index + 1));
        std::fs::write(&path, svg)?;
        println!(
            "leaf-{}  {} 字 {} 标记 → {}",
            index + 1,
            pages[index].glyphs().filter(|g| g.size == FONT).count(),
            pages[index].marks().count(),
            path.canonicalize()?.display()
        );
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

/// 卷首题一列、译者一列（低三格）、正文、落款（另起一列，低四格）。
/// `\n` 是强制换列，`　`（全角空格）占格当缩进。
fn leaf_text(doc: &Document) -> String {
    let (mut head, mut tail) = (String::new(), String::new());
    for block in &doc.blocks {
        match block {
            Block::Heading(title) => {
                head.push_str(title);
                head.push('\n');
            }
            // 只有夹注的段落是署名行（「唐三藏法師玄奘譯」）
            Block::Paragraph(inlines) if inlines.iter().all(|i| matches!(i, Inline::Jiazhu(_))) => {
                head.push_str("　　　");
                for inline in inlines {
                    if let Inline::Jiazhu(text) = inline {
                        head.push_str(text);
                    }
                }
                head.push('\n');
            }
            Block::Paragraph(_) => {}
            Block::Colophon(inlines) => {
                tail.push_str("\n　　　　");
                for inline in inlines {
                    if let Inline::Text(text) = inline {
                        tail.push_str(text);
                    }
                }
            }
        }
    }
    format!("{head}{}{tail}", doc.body_text(RevisionView::Revised))
}
