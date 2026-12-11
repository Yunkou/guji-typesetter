//! 阶段 B3 预览：《通鑑紀事本末・敘》两叶——
//! 书名号去字、左侧朱色波浪书名线，`_专名_` 左侧朱色直线，3 枚列格对齐的列宽内小印。
//!
//! 参数见 `support/tongjian_b3.rs`，印章见 `samples/tongjian-xu.tenglu.json`。
//!
//! ```sh
//! cargo run -p guji-svg --example tongjian_b3_svg            # 输出到 samples/preview/
//! cargo run -p guji-svg --example tongjian_b3_svg -- /tmp    # 或指定目录
//! ```

#[path = "support/tongjian_b3.rs"]
mod b3;

use guji_svg::render_pages;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("samples/preview"));
    std::fs::create_dir_all(&out_dir)?;

    let xu = render_pages(&b3::layout().pages, &b3::paper());
    assert_eq!(xu.len(), 2, "《敘》应恰好两叶");
    for (name, svg) in [
        ("tongjian-xu-b3-leaf1.svg", &xu[0]),
        ("tongjian-xu-b3-leaf2.svg", &xu[1]),
    ] {
        let path = out_dir.join(name);
        std::fs::write(&path, svg)?;
        println!("{name} → {}", path.canonicalize()?.display());
    }
    Ok(())
}
