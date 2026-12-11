//! 把 `samples/xinjing.txt` 的正文按三种标点模式排版并写成 SVG。
//!
//! ```sh
//! cargo run -p guji-svg --example xinjing_svg            # 输出到 samples/preview/
//! cargo run -p guji-svg --example xinjing_svg -- /tmp    # 或指定目录
//! ```

use guji_engine::{PageSpec, PunctMode, RevisionView, VerticalGrid, parse};
use guji_svg::{Margins, SvgOptions, render};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("samples/preview"));
    std::fs::create_dir_all(&out_dir)?;

    let source = std::fs::read_to_string(root.join("samples/xinjing.txt"))?;
    let body = parse(&source)?.body_text(RevisionView::Revised);

    let grid = VerticalGrid::new(PageSpec::new(18, 20, 30.0));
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
    Ok(())
}
