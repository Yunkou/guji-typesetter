# 誊录 · Tenglu

**誊录**（Tenglu）是一款面向古籍整理与复刻的桌面排版工具。

> 名字取自《永乐大典》的誊录。嘉靖重录时从国子监、郡县学经考试招收善书人，日抄三页——本书所做之事，正是把文本一字一格誊成书页。

以现代输入（简体/繁体文本 + 现代标点）为源，按传统刻本版式输出竖排、句读圈点、带版心鱼尾的页面。

**核心原则**：源文本始终保留现代标点。句读、圈点等古籍形态在**渲染期**映射，同一份源可在「现代整理本」与「影刻本」之间切换。

## 目录

```
app/            NSH (Rust) 桌面应用：窗口、工具栏、预览
crates/engine/  排版引擎 guji-engine：纯 Rust，零依赖，只产出 DisplayList
crates/svg/     SVG 写出器 guji-svg：消费 DisplayList，只依赖引擎
docs/format.md  文件契约：源文本语法 + 侧车 *.tenglu.json
samples/        《心经》黄金样例（源文本、侧车、印章素材、预览 SVG）
wiki/           开发者日记的源文件（同步到 GitHub Wiki）
```

## 关键约束：引擎不依赖渲染器

NSH 提供屏幕绘制，**没有 PDF/SVG 导出**。所以引擎只产出「已定位字形 + 路径」的显示列表（display list），不含任何渲染器代码：

```
源文本 ─→ 引擎 ─→ DisplayList ─┬─→ NSH Canvas        屏幕预览
                              └─→ SVG / PDF 写出器    出版输出（crates/svg 已落地 SVG）
```

这条约束同时让引擎可以在 `cargo test` 里做坐标级黄金比对，对齐 [luatex-cn](https://github.com/open-guji/luatex-cn) 那 119 条 PDF 度量断言。

## 开发

需要 [NSH](https://nsh.dev/docs/rust) 0.5.x（以 `app/Cargo.toml` 为准，当前 0.5.1）与 Rust 1.99+。

```sh
cargo run --manifest-path app/Cargo.toml   # 桌面窗口：左文右纸
(cd app && nsh test)                       # 无头 UI 测试：预设切换、翻叶、印匣、编辑报错
cargo test --workspace                     # 引擎 + SVG 写出器的单元/集成测试
cargo run -p guji-svg --example xinjing_svg   # 把《心经》排成 SVG，输出到 samples/preview/
cargo run -p nsh-app-app --example export_sample -- /tmp/tenglu   # 三个预设一键导出（同桌面端「导出 SVG」）
```

预览文件，用浏览器直接打开：

- `xinjing-normal.svg` / `xinjing-judou.svg` / `xinjing-baiwen.svg`：单网格三态对比（现代标点 / 句读圈点 / 白文）
- `xinjing-keben-leaf-1.svg`：**雅墨刻本**（阶段 C1）——极浅米宣纸楷体、清瘦墨框 + 发丝界行、三段式版心 + 扁平黑鱼尾、空心细朱圈、列格小印，一叶收全经
- `xinjing-leaf-1.svg`：整叶批校本——同一版式，另有夹注、校改显痕、侧批 / 眉批 / 脚注
- `xinjing-modern-leaf-*.svg`：现代整理本（现代标点 + 净本，只留脚注、不盖章）
- `xinjing-baiwen-leaf-*.svg`：影刻白文本（无标点、净本、不画批注，只盖压角章）

## 桌面端：左文右纸

左侧编辑源文本，右侧实时排出整叶古籍预览；工具栏一键切换「刻本 / 古籍批校本 / 现代整理本 / 影刻白文本」、翻叶、导出 SVG。
印章直接在纸面上操作：印匣选印后点纸面落印，点选、拖拽、放大 / 缩小、左倾 / 右倾、撤印。规则见 `docs/format.md`「桌面端：左文右纸」。

## 参考

- [luatex-cn](https://github.com/open-guji/luatex-cn) — 古籍版式最完整的开源实现，含 CLREQ 符合度矩阵
- [tiqian-rs](https://github.com/tiqian-cjk/tiqian-rs) — Rust CJK 排印库
- [W3C CLREQ](https://www.w3.org/TR/clreq/) — 中文排版需求
- 开发者日记见 [Wiki](https://github.com/Yunkou/guji-typesetter/wiki)
