//! 验收：同一份《心经》源文本一键排出古籍批校本 / 现代整理本 / 影刻白文本并导出。
//! 走的是桌面端「导出 SVG」按钮同一条路径（`model::Workspace::export_all`）。
//!
//! ```sh
//! cargo run -p nsh-app-app --example export_sample -- /tmp/tenglu-export
//! ```

use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("tenglu-export"));
    for path in nsh_app_app::model::Workspace::sample().export_all(&dir)? {
        println!("{}", path.display());
    }
    Ok(())
}
