# 誊录 Tenglu · 项目规则

## 架构

- `crates/engine/` 是纯 Rust 排版引擎，**不允许依赖任何 UI 或渲染库**。
- `crates/svg/`（`guji-svg`）是 SVG 写出器，只依赖 `guji-engine` 的 `DisplayList`；引擎绝不反向依赖它。
- `app/` 是 NSH 应用，只做两件事：把源文本交给引擎，把 DisplayList 画到 Canvas。交互状态与规则放 `app/src/model.rs`（纯 Rust，可单测），`lib.rs` 只画和转发事件。
- 引擎与渲染器的唯一约定是 `DisplayList`。要加视觉效果，先加显示列表的 Item 变体，再在渲染器里实现。

## 约束

- NSH **没有 PDF/SVG 导出**。出版输出必须由独立的写出器消费 DisplayList，不要指望渲染器。
- 坐标：引擎原点在版面右上角（单网格是版心，整叶 `BookSpec` 是版框外缘）、x 向左增长；Canvas/SVG 原点左上角、x 向右。换算是渲染器的责任。
- 颜色：显示列表只带语义色 `Color`（墨 / 朱 / 淡墨），色值由渲染器定。版框、界行、鱼尾都由引擎生成为 `Stroke` / `Polygon`，渲染器不硬编码版式几何。
- 字形画在 Canvas 上，不进无障碍树，`nsh test` 读不到。竖排正确性靠引擎单测保证。

## 验证

```sh
cargo test --workspace             # 引擎坐标 + SVG 写出器 + 样例契约
cargo run -p guji-svg --example xinjing_svg   # 重新生成 samples/preview/*.svg
nsh test                           # 应用：model 单测 + App.test.tsx 交互（在 app/ 下）
```

改动引擎行为必须带一条能失败的测试。

## 文件契约

源文本语法与侧车 `*.tenglu.json` 见 `docs/format.md`；黄金样例是 `samples/xinjing.*`。改语法先改文档与样例，再改解析器。

## 日记

`wiki/` 下的 Markdown 是 GitHub Wiki 的源。写法和规矩见 `wiki/Writing-the-diary.md`：
每篇分 `## 知识` 和 `## 进度`，写"完成"必须指到测试、提交或截图。
