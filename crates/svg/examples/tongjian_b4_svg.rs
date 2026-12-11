//! 阶段 B4 新基准预览：《通鑑紀事本末・敘》两叶 +《卷一・三家分晉》两叶，刻本体例全量。
//!
//! 参数见 `support/tongjian_b4.rs`，印章见 `samples/tongjian-{xu,juan1}.tenglu.json`。
//!
//! ```sh
//! cargo run -p guji-svg --example tongjian_b4_svg            # 输出到 samples/preview/
//! cargo run -p guji-svg --example tongjian_b4_svg -- /tmp    # 或指定目录
//! ```

#[path = "support/tongjian_b4.rs"]
mod b4;

use guji_svg::render_pages;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("samples/preview"));
    std::fs::create_dir_all(&out_dir)?;

    for bench in b4::ALL {
        let leaves = render_pages(&b4::layout(bench).pages, &b4::paper(bench));
        assert_eq!(leaves.len(), 2, "{} 应恰好两叶", bench.key);
        for (i, svg) in leaves.iter().enumerate() {
            let name = b4::file_name(bench, i);
            let path = out_dir.join(&name);
            std::fs::write(&path, svg)?;
            println!("{name} → {}", path.canonicalize()?.display());
        }
    }
    Ok(())
}
