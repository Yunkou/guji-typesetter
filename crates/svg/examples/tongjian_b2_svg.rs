//! 阶段 B2 古籍体例预览：
//!
//! - `tongjian-xu-b2-leaf1.svg` / `tongjian-xu-b2-leaf2.svg`：《通鑑紀事本末・敘》两叶——
//!   扁平墨黑鱼尾的三段式版心、卷首题低两格、落款排在末叶最左列；
//! - `tongjian-conventions-b2.svg`：小样例——版心上段短栏题 / 中段卷名 / 下段总书名与小号叶码，
//!   二级篇题前的朱色 `◎`，卷尾题在最左列。
//!
//! 参数见 `support/tongjian_b2.rs`。
//!
//! ```sh
//! cargo run -p guji-svg --example tongjian_b2_svg            # 输出到 samples/preview/
//! cargo run -p guji-svg --example tongjian_b2_svg -- /tmp    # 或指定目录
//! ```

#[path = "support/tongjian_b2.rs"]
mod b2;

use guji_svg::render_pages;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("samples/preview"));
    std::fs::create_dir_all(&out_dir)?;

    let xu = render_pages(&b2::xu_pages(), &b2::paper());
    assert_eq!(xu.len(), 2, "《敘》应恰好两叶");
    let conventions = render_pages(&b2::conventions_pages(), &b2::paper());
    assert_eq!(conventions.len(), 1, "体例样例应恰好一叶");

    for (name, svg) in [
        ("tongjian-xu-b2-leaf1.svg", &xu[0]),
        ("tongjian-xu-b2-leaf2.svg", &xu[1]),
        ("tongjian-conventions-b2.svg", &conventions[0]),
    ] {
        let path = out_dir.join(name);
        std::fs::write(&path, svg)?;
        println!("{name} → {}", path.canonicalize()?.display());
    }
    Ok(())
}
