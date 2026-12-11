//! 阶段 B1 视觉层级预览：把 `samples/tongjian-xu.txt`（《通鑑紀事本末・敘》）的第一叶排成
//! `samples/preview/tongjian-xu-b1.svg`——深绛单框 + 发丝淡灰界行、9 列 × 21 字、列距 1.55em、
//! 行距 1.10em、刻本细朱圈句读、白纸楷体。参数见 `support/tongjian_b1.rs`。
//!
//! ```sh
//! cargo run -p guji-svg --example tongjian_b1_svg            # 输出到 samples/preview/
//! cargo run -p guji-svg --example tongjian_b1_svg -- /tmp    # 或指定目录
//! ```

#[path = "support/tongjian_b1.rs"]
mod b1;

use guji_svg::render_pages;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("samples/preview"));
    std::fs::create_dir_all(&out_dir)?;

    let pages = b1::pages();
    let svgs = render_pages(&pages, &b1::paper());
    let path = out_dir.join("tongjian-xu-b1.svg");
    std::fs::write(&path, &svgs[0])?;
    println!(
        "tongjian-xu-b1.svg 正文 {} 字 / 细朱圈 {}（全文共 {} 叶，预览只出第一叶）→ {}",
        pages[0].glyphs().filter(|g| g.size == b1::FONT).count(),
        pages[0].marks().count(),
        pages.len(),
        path.canonicalize()?.display()
    );
    Ok(())
}
