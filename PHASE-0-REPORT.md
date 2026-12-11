# 阶段 0 完成报告

**时间**：2026-12-11  
**目标**：定好《心经》数据契约、补上极简 SVG 写出器，并清理现有测试小债

## ✅ 交付成果

### 1. 《心经》数据契约与黄金基准样例

#### 新增文档

- **`docs/source-text-spec.md`**（源文本规范）
  - 设计原则：纯现代文本为底 + 渐进式轻量标记
  - 基础层：现代汉语文本 + 现代标点，三种渲染模式（Normal/Judou/None）
  - 扩展层：6 种轻量标记语法
    - `{{双行夹注}}`
    - `[底本字/校改字]`
    - `((侧批))`
    - `【眉批】`
    - `[注X]` 脚注锚点
    - `^字数^` 抬头挪抬

- **`docs/sidecar-config-spec.md`**（侧车配置规范）
  - JSON 格式，与源文本一一对应（`*.tenglu.json`）
  - 四大板块：
    - `meta`：元数据（标题、作者、版本、底本）
    - `layout`：版式参数（纸张、留白、字格网格、乌丝栏、版心鱼尾）
    - `overlays`：印章层（支持纸面锚点与语义锚点）
    - `footnotes`：脚注内容映射

#### 新增样例

- **`samples/xinjing.txt`**（《般若波罗蜜多心经》源文本）
  - 约 260 字，1–2 个筒子页
  - 覆盖全部 9 个特性：版心、乌丝栏、鱼尾、句读、夹注、改字、侧批、眉批、脚注
  - 完整演示轻量标记的实际用法

- **`samples/xinjing.tenglu.json`**（心经侧车配置）
  - 完整版式参数：A4 纸、10 列 × 20 字、全黑口乌丝栏、双鱼尾
  - 三个典型印章位置：
    - 引首章（纸面锚点，首页右上角）
    - 落款印（语义锚点，跟随咒语末尾）
    - 压角藏书印（纸面锚点，末页左下角）
  - 脚注内容映射示例

- **`samples/README.md`**（样例说明与特性覆盖矩阵）
  - 10 项特性清单与实现状态
  - 三种渲染模式对比表
  - 验证方式说明

### 2. 极简 SVG 写出器

#### 新增 crate：`crates/svg-writer/`

**核心模块**（`src/lib.rs`）：

- **零外部依赖**：只依赖 `guji-engine`，保持引擎纯净
- **坐标系转换**：正确处理引擎坐标（版心右上角原点、x 向左）→ SVG 坐标（左上角原点、x 向右）
- **完整 Item 支持**：
  - `Glyph` → `<text>` 元素（支持中文字体回退列表）
  - `Stroke` → `<line>` 元素
  - `Mark` → `<circle>` 元素（实心点 `fill="black"` / 空心圈 `fill="none" stroke="black"`）
- **XML 安全**：`escape_xml()` 函数处理 `& < > " '` 五个特殊字符
- **输出模式**：`pretty` 模式人类可读（带缩进换行），`compact` 模式紧凑

**测试覆盖**（9 个单元测试，全部通过）：

```rust
✓ coord_transform_flips_x_axis        // 坐标换算正确性
✓ xml_escaping                        // XML 特殊字符转义
✓ renders_valid_svg_document          // 输出合法 SVG 文档结构
✓ glyph_at_right_edge_maps_to_svg_left // 字形坐标映射
✓ renders_judou_marks                 // 句读标记渲染
✓ renders_stroke                      // 笔画渲染
✓ normal_mode_outputs_vertical_forms  // Normal 模式输出竖排替代形
✓ baiwen_mode_drops_punctuation       // 白文模式丢弃标点
✓ pretty_mode_adds_newlines           // pretty 模式输出换行
```

**示例程序**（`examples/xinjing_svg.rs`）：

- 生成《心经》三种模式的 SVG（现代整理本 / 句读本 / 白文本）
- 验证输出：
  - 现代整理本：200 字形，0 句读标记
  - 句读本：200 字形，37 句读标记
  - 白文本：200 字形，0 句读标记

### 3. 清理现有测试小债

- ✅ **修正 `app/App.test.tsx`**：断言从 `"古籍排版"` 更新为 `"誊录 · Tenglu"`
- ✅ **改造 `crates/engine/tests/dump.rs`**：
  - 从纯调试打印改造为带真实断言的测试用例
  - 拆分为两个独立测试：`layout_千字文_in_normal_mode` 和 `layout_千字文_in_judou_mode`
  - 验证字符数、句读标记数量、句/读类型区分
- ✅ **修正 `README.md`**：NSH 版本号从 0.8.x 更正为 0.5.1

## 📊 验收结果

### 测试通过情况

```bash
# 引擎测试（19 个测试全部通过）
cargo +nightly test -p guji-engine
# ✓ 17 个单元测试 (src/lib.rs)
# ✓ 2 个集成测试 (tests/dump.rs)

# SVG 写出器测试（9 个测试全部通过）
cargo +nightly test -p guji-svg-writer
# ✓ 9 个单元测试 (src/lib.rs)

# 示例程序运行成功
cargo +nightly run --example xinjing_svg -p guji-svg-writer
# ✓ 生成三种模式 SVG，输出统计正确
```

### 架构约束遵守情况

- ✅ **`guji-engine` 保持零依赖**：`Cargo.toml` 中 `[dependencies]` 为空
- ✅ **引擎与渲染器分离**：SVG 写出器作为独立 crate 消费 `DisplayList`
- ✅ **坐标系正确性**：引擎坐标（版心右上角原点、x 向左）由 SVG 写出器负责换算
- ✅ **改动引擎行为附带单测**：所有新增功能都有对应测试

## 📝 提交记录

```
bac3c62 chore: 清理测试小债
abb0a16 feat: 定义《心经》数据契约与黄金基准样例
0f00248 feat: 实现极简 SVG 写出器
```

## 🚀 下一步：阶段 1–4

**阶段 1**：乌丝栏、版心鱼尾、多页分页  
**阶段 2**：流式正文（句读完善、夹注、改字）  
**阶段 3**：批注（侧批、眉批、脚注）  
**阶段 4**：左文右纸交互 + 印章系统

---

**验收人签字栏**：__________  
**日期**：2026-12-11
