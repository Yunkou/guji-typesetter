# guji-typesetter · 项目规则

## 架构

- `crates/engine/` 是纯 Rust 排版引擎，**不允许依赖任何 UI 或渲染库**。
- `app/` 是 NSH 应用，只做两件事：把源文本交给引擎，把 DisplayList 画到 Canvas。
- 引擎与渲染器的唯一约定是 `DisplayList`。要加视觉效果，先加显示列表的 Item 变体，再在渲染器里实现。

## 约束

- NSH **没有 PDF/SVG 导出**。出版输出必须由独立的写出器消费 DisplayList，不要指望渲染器。
- 坐标：引擎原点在版心右上角、x 向左增长；Canvas 原点左上角、x 向右。换算是渲染器的责任。
- 字形画在 Canvas 上，不进无障碍树，`nsh test` 读不到。竖排正确性靠引擎单测保证。

## 验证

```sh
cargo test -p guji-engine          # 引擎坐标
nsh test                           # 应用挂载（在 app/ 下）
```

改动引擎行为必须带一条能失败的测试。

## 日记

`wiki/` 下的 Markdown 是 GitHub Wiki 的源。写法和规矩见 `wiki/Writing-the-diary.md`：
每篇分 `## 知识` 和 `## 进度`，写"完成"必须指到测试、提交或截图。
