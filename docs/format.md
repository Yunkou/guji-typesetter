# 文件契约

誊录的一份作品由两个文件组成，二者分工明确：

| 文件 | 管什么 | 谁来改 |
| --- | --- | --- |
| `*.txt`（源文本） | 文字流：正文、标点、夹注、校改、批注、命名锚点 | 左侧编辑器 |
| `*.tenglu.json`（侧车） | 版式参数、渲染预设、印章等纸面覆盖层 | 版式面板 / 右侧纸面直接操作 |

**黄金样例**：[`samples/xinjing.txt`](../samples/xinjing.txt) + [`samples/xinjing.tenglu.json`](../samples/xinjing.tenglu.json)（唐玄奘译《般若波罗蜜多心经》）。
样例由 `crates/engine/tests/xinjing_sample.rs` 钉住：改坏语法或正文会让测试失败。

---

## 一、源文本

### 原则

1. **不写任何标记的现代文本就是合法源文本。** 随手粘一段带现代标点的古文，不需要先学语法。
2. 标点永远写现代标点。句读、白文是渲染期的映射，不写进源文本。
3. 标记只补充古籍特有的结构，全部用 ASCII 括号，与现代标点（`，。！？「」『』《》（）【】`）互不冲突。
4. 源文本里**没有任何坐标和样式**。位置、颜色、字号归侧车和版式。

### 语法一览

| 写法 | 含义 | 例 |
| --- | --- | --- |
| `# 篇名` | 卷首题（单独一行）。不进正文流，供卷首/版心使用 | `# 般若波羅蜜多心經` |
| `## 篇题` | 二级篇题（单独一行，`##` 后要有空格）。进正文流、自成一列；古籍体例在题前画朱色 `◎`，现代本只是清爽的标题 | `## 三家分晉` |
| 空行 | 分段。段内换行不算数，直接接上 | |
| `> 落款` | 落款行 / 卷尾题（单独一行）。不算正文，是印章语义锚点的常见落脚处；古籍体例可排到末叶最左列 | `> 歲在丙午冬月，謄錄樣本敬書。` / `> 通鑑紀事本末卷一終` |
| `% 注释` | 行首 `%`：整行忽略 | |
| `{{小字}}` | 双行夹注 | `菩薩{{即觀世音菩薩}}` |
| `[原>改]` | 校改：保留底本原字与校改字。`[>度]` 是增补，`[衍>]` 是删除 | `心無[挂>罣]礙` |
| `{侧:批语}` | 侧批，锚在紧邻其前的 1 个正文字 | `色即是空{侧4:…}` |
| `{侧N:批语}` | 同上，锚在紧邻其前的 N 个正文字（N ≥ 1） | |
| `{眉:批语}` / `{眉N:批语}` | 眉批（天头） | |
| `{脚:释文}` / `{脚N:释文}` | 脚注（地脚），按出现顺序自动编号 | |
| `{锚:名}` | 不占位的命名锚点，供侧车里的语义锚点引用 | `敬書{锚:落款}` |
| `《书名》` | 书名号（就是现代标点）。现代本竖排成 `︽︾`；句读 / 白文本整对删除；古籍书名线打开时去掉括号、在字左侧画朱色波浪书名线 | `蓋《通鑑》之本末也` |
| `_专名_` | 专名号（人名、地名、朝代名）。`_` 永远不占格；古籍书名线打开时在字左侧画朱色单细直线，其余模式什么也不画 | `則_林甫_之爲也`、`_廬陵__楊萬里_敘` |
| `\x` | 转义：`\{ \} \[ \] \> \\` 当字面字符 | |

补充规则：

- 标签名接受繁体别名：`側`、`腳`、`錨`。冒号接受 `:` 与 `：`。
- 批注标记写在被批文字**之后、后随标点之前**（`…苦厄{眉5:…}。`），这样锚定文字是连续的。
- **锚点字数 N** 数的是紧邻其前的**正文字**，按**校改后**的文字计，跳过标点、夹注与其他批注。
- 标记不嵌套（夹注里不能再放批注，批语里不能再放夹注）。夹注/批语里要写 `}` 就转义。
- 专名号 `_` 成对出现、按出现顺序开合：`_廬陵__楊萬里_` 是两个相邻专名（中间留断口），未闭合的 `_` 只是不画线。
  `_` 是 ASCII，与现代标点不冲突；古文正文里不会出现字面下划线，所以不提供转义。书名号 `《》` 就用现代标点本身，不另设语法。
- 孤立的 `}` `]`、未闭合的标记、未知标签、缺 `:` 或 `>`、空内容都是**解析错误**，报错带段落起始行号，不会悄悄吞掉。

### 校改的两种呈现

校改本身不含样式，呈现由侧车的预设决定：

- `revision: "revised"`（净本）：只用改后的字。
- `revision: "marked"`（校改本）：原字旁加朱点，改字小字写在旁边。引擎里是 `RevisionMode::Annotated`：
  替换在原字左上加朱点、改字 0.45em 朱色小字落在原字右侧界行上；删除在原字上画朱色删除线；
  增补不占正文格，在字缝右侧画朱色小三角并写朱色小字。`"revised"` 对应 `RevisionMode::Clean`。
- 取底本原字（`Original`）用于对照与导出校勘记。

### 解析 API

`guji_engine::parse(&str) -> Result<Document, ParseError>`（`crates/engine/src/source.rs`）。
`Document::body_text(RevisionView)` 取只含正文的纯文本，供当前的网格排版使用；
整书排版直接吃 `Document`：`BookSpec::layout_document(&Document, &LayoutOptions)`（见「与引擎的关系」）。

**源文本位置**：`guji_engine::parse_with_spans(&str) -> Result<(Document, DocumentSpans), ParseError>`
另外返回与 `Document` 平行的位置表（`parse` 只是丢掉它，`Document` / `Inline` 本身不变）：

| 结构 | 字段 | 含义 |
| --- | --- | --- |
| `Span { start, end }` | UTF-8 字节区间 `[start, end)` | 相对传入的原文（含 BOM、`\r\n` 原样计数）；`contains(offset)` 判断光标是否落在里面 |
| `DocumentSpans` | `blocks[i]` ↔ `doc.blocks[i]` | 每块一项 |
| `BlockSpans` | `span`、`chars`、`inlines` | 整块；篇名的每个字；段落 / 落款里 `inlines[j]` ↔ 第 j 个行内节点 |
| `InlineSpans` | `span`、`chars`、`revised` | 整个节点（含括号）；主文字的每个字（正文字、夹注小字、批语、锚名；改字取原字一侧）；改字一侧的每个字 |

段内换行接排后，每个字的区间仍指回它所在的那一行；转义字（`\}`）的区间连同反斜杠；批语首尾空白去掉后再记。

---

## 二、侧车配置 `*.tenglu.json`

JSON，UTF-8，顶层 `"tenglu": 1` 为契约版本。未知字段必须忽略（向前兼容）。长度单位在键名里写明（`_mm`、`_em`、`_ratio`）。

### 顶层

| 键 | 说明 |
| --- | --- |
| `tenglu` | 契约版本，目前 `1` |
| `source` | 对应的源文本文件名（同目录） |
| `meta` | `title`、`edition`、`language`（BCP 47，如 `lzh-Hant`） |
| `page` | 纸张与行款 |
| `ruling` | 版框与乌丝栏 |
| `banxin` | 版心（鱼尾、书名、叶码） |
| `annotations` | 夹注、侧批、眉批、脚注、校改的字号与颜色 |
| `presets` | 渲染预设：同一份源文本切换「现代整理本 / 古籍批校本 / 影刻白文本」 |
| `overlays` | 纸面覆盖层（目前只有印章） |

### `page`

```json
"paper":   { "width_mm": 200, "height_mm": 290, "color": "#f3e9d2" },
"margins_mm": { "top": 32, "bottom": 24, "left": 14, "right": 14 },   // 天头、地脚、左右
"leaf":    { "layout": "folded", "side": "right" },                   // 筒子页：folded；单叶：single
"grid":    { "columns": 8, "chars_per_column": 16, "font_size_mm": 7.5, "column_pitch_em": 1.35 }
```

`columns` 是**每半叶**的列数（样例取 9 列 × 20 字，《心經》C1 刻本一叶收全经；早期 8 行 16 字版会溢出到第二叶，现代整理本的 16 × 16 仍用来演示分页）。
`column_pitch_em` 是列距（相邻两列中线距离，含界行与留白）占字号的倍数，对应引擎 `PageSpec::with_column_pitch_em`；字在列内居中。
`leaf.layout`：`folded`（筒子页，引擎 `LeafLayout::Spread`：右半叶 → 版心 → 左半叶）/ `single`（单半叶，`LeafLayout::HalfLeaf`，不画版心）。

**现代整理本的版式**：`presets.modern.show.ruling = false, banxin = false` 时，不再借用筒子页，而是排成
无框、无界行、无版心的单页——`LeafLayout::HalfLeaf` + `RulingKind::None` + `FrameStyle::None` + `banxin: None`，
此时 `BookSpec::skeleton` 只产出页面尺寸，0 条线、0 个鱼尾。《心经》样例取 16 列 × 16 字、列距 1.35em（648 × 495 引擎单位），
与筒子页 8 + 8 列同容量，所以仍是两叶（现代标点占格，第一叶正文 240 字、第二叶 96 字，不留孤字）；
没有版心也就没有叶码。桌面端画布取三个预设里最大的一张纸，现代本较窄、在纸上左右居中。
引擎里对应 `modern_book()`（`app/src/model.rs`、`crates/svg/examples/xinjing_svg.rs`）。

**行距**（阶段 B1）：`grid.row_pitch_em`（可选，默认 1.0）是同列相邻两字的竖向步进占字号的倍数，对应
`PageSpec::with_row_pitch_em`；大于 1 时字在步进内上下居中，字间留出 `(row_pitch_em - 1)` em 的呼吸，
版心高 = `chars_per_column × row_pitch`。整叶文档排版在 em 空间排完后按 `k = row_pitch_em` **只平移中心**
（字形、圈点、批注小字、校改符号都不变形），所以避头尾、挤压、夹注、侧批的规则不受影响；默认 1.0 时输出逐位不变。

### `ruling`（乌丝栏）

- `frame`：版框。`style` 为 `double`（四周双边）/ `double_sides`（左右双边、上下单边）/ `single` / `none`，另有外框粗、内框粗、间距、颜色。
  引擎对应 `FrameStyle::{DoubleAll, DoubleSides, Single, None}`，外粗内细两道框都以 `Item::Stroke` 输出。
- `column_lines`：界行。`kind: "wusi"`（乌丝栏，墨线）/ `"zhusi"`（朱丝栏，朱线；版框、版心边线、鱼尾随之用朱）/ `"none"`（不画界行，版框照画）。
  引擎对应 `RulingKind`。每半叶 `columns - 1` 条界行，半叶与版框、版心相接处由版框线与版心边线代替。
- **框与界行解耦**（阶段 B1）：`RulingSpec::frame_color` / `line_color`（`Option<Color>`，`None` 跟 `kind` 走）
  可分别指定颜色，`with_frame_color` / `with_line_color` / `with_line_width` 是对应 builder；`kind: none` 时始终不画界行。
  预设 `RulingSpec::zhusi_fine(font)`：四周单边**深绛粗框**（`Color::Crimson`，0.08em）+ **发丝淡灰界行**（`Color::Hairline`，0.012em），
  预设 `RulingSpec::wusi_fine(font)`（阶段 C1）：四周单边**清瘦墨框**（`Color::Ink`，0.055em）+ 同一条发丝淡灰界行（0.012em），《心經》雅墨刻本用。
  版心边线与鱼尾随框色。`guji-svg` / 桌面端色值：`Crimson #8f252c`（比朱批 `Vermilion` 沉）、`Hairline #cdc6bc`。

### `banxin`（版心）

`elements` 自上而下排布：`fishtail`（`style` 黑/白，`position` upper/lower，`direction` 方向）、`book_title`（竖排书名）、`leaf_number`（叶码，`numerals: "hanzi"`）。

引擎对应 `BanxinSpec`（`crates/engine/src/book.rs`）：

- 上鱼尾平边朝上、分叉朝下，顶边在版框内高 18% 处；下鱼尾平边朝下、分叉朝上，底边在 82% 处。上下都有即「双鱼尾」。
  黑鱼尾是实心 `Item::Polygon`，白鱼尾只描边。几何由引擎算好，渲染器不硬编码。
- 书名排在上鱼尾之下，叶码（`hanzi_numeral`：一、二……十、十一……一百零五）排在下鱼尾之下，版心字号默认版心宽的 0.6。
- 一个筒子页是一叶，第 *i* 页叶码为 *i*。

**扁平轻量鱼尾与三段式版心**（阶段 B2）：以上是 `BanxinSpec::new` 的默认行为（B2 前后逐字节不变）。新增：

- `FishtailStyle::Flat`：实心扁平鱼尾，高 0.3 个版心宽（黑鱼尾 0.55）、缺口深为其高的 0.45（黑鱼尾 0.5），不再是抢眼的大块色块。
  `BanxinSpec::with_fishtail_color(Color::Ink)` 单独指定鱼尾色：深绛框里的鱼尾仍是墨黑；不指定时跟版框色（旧版行为）。
- `BanxinSpec::three_section(width, title)`：双扁平墨黑鱼尾，上鱼尾在版框内高 20%、下鱼尾底边在 72%（`with_fishtail_positions` 可调），叶码字号取版心宽的 0.5。三段自上而下：
  1. **上段**（上鱼尾之上）：默认留白；`with_top_label("通鑑紀事")` 放短栏题；
  2. **中段**（两鱼尾之间）：卷名 / 篇名 `title`（如 `通鑑紀事本末敘`、`卷第一`），紧贴上鱼尾之下；
  3. **下段**（下鱼尾之下）：`with_book_title("…")` 可选的总书名，其下是居中的**小号叶码**（`leaf_size`；没给 `leaf_size` 时仍是旧版：叶码同 `title_size`、紧贴下鱼尾）。
  短栏题与总书名的字号是 `label_size`（默认版心宽的 0.42）。所有版心字都在版心内居中。

**古籍体例**（阶段 B2，`LayoutOptions`，默认全部关闭，输出与 B1 逐位一致）：

| 选项 | 作用 |
| --- | --- |
| `with_heading_indent(n)` | 卷首题（`# `）低 `n` 格起排，题折行的续列同样缩进；缩进最多到「留一格」。正文仍另起一列顶格 |
| `with_subheading(n, Some(color))` | 二级篇题（`## `）低 `n` 格起排，并在题前占一格画 `◎`：外圈（0.30em，描边 0.05em）+ 内点（0.12em），`Mark` 画成，颜色由 `color` 给（朱 `Vermilion` 或深绛 `Crimson`），圈心在该格正中，随 `row_pitch` 一起拉开。`None`（默认）不画，篇题就是一列清爽的标题 |
| `with_colophon_left_end()` | 卷尾题 / 落款（连续的 `> ` 行，每行一列）排到**末叶最左列**：这一组整体靠左，最后一行落在最左列；仍低 `colophon_indent` 格。正文已占到那一叶的末列（或放不下这组）时顺延到下一叶的最左列。默认关闭：紧接正文另起一列 |

**自然段**：空行分段，`paragraph_breaks`（默认开）下每段另起一列顶格，上一段末列余下的空着，不接排下一段；`run_on()` 才接排。

《通鑑紀事本末・敘》B2 参数在 `crates/svg/examples/support/tongjian_b2.rs`：B1 的版框 / 界行 / 细朱圈 + `three_section` + 卷首题低 2 格 + 落款低 5 格排在末叶最左列。
体例小样例 `samples/tongjian-conventions.txt`（卷首题、两个 `## ` 篇题、卷尾题；版心上段短栏题 / 中段卷名 / 下段总书名 + 小号叶码）。
`cargo run -p guji-svg --example tongjian_b2_svg` 生成 `samples/preview/tongjian-xu-b2-leaf1.svg`、`…-leaf2.svg`、`tongjian-conventions-b2.svg`（`tests/tongjian_b2.rs` 校验它们没过期）。

### `presets`

每个预设决定一种「看法」，同一份源文本不变：

```json
"annotated": {
  "label": "古籍批校本",
  "punct": "judou",          // normal | judou | none  → 对应引擎 PunctMode
  "revision": "marked",      // revised | marked
  "show": { "ruling": true, "banxin": true, "jiazhu": true, "side": true, "head": true, "foot": true, "overlays": true }
}
```

### `overlays`（印章）

印章**不进源文本**，只存在侧车。每个覆盖层：

| 键 | 说明 |
| --- | --- |
| `id` / `kind` / `label` | 标识；`kind` 目前只有 `"stamp"` |
| `asset` | 印章素材（SVG/PNG），相对侧车目录 |
| `style` | `zhuwen`（朱文）/ `baiwen`（白文）；影响素材着色方式 |
| `color`, `opacity`, `blend` | 朱泥色、透明度、混合（`multiply` 让墨迹透过印泥） |
| `size_em` | `{width, height}`，以正文字号为单位，随版式缩放 |
| `rotation_deg` | 自然倾角，顺时针为正 |
| `z` | 叠放次序 |
| `visible_in` | 在哪些预设里出现（`modern` 默认不盖章） |
| `anchor` | 见下 |

**锚点两种**，坐标约定与引擎一致（原点在**版框**右上角，x 向左增长）：

- **纸面锚点** `{"type":"page","page":1,"origin":"frame","x":0.06,"y":0.04}`
  第 `page` 页、相对版框宽高的比例位置。适合引首章、压角章、藏书印；正文增删不会让它动。
- **语义锚点** `{"type":"semantic","anchor":"落款","dx_em":-1.0,"dy_em":1.5}`
  绑定源文本里的 `{锚:落款}`，再偏移 `(dx, dy)` 个字号（x 仍向左为正）。落款挪到下一页，印章跟着走。引用了不存在的锚点必须报错。
- **列格锚点**（阶段 B3）`{"type":"cell","page":1,"col":1,"row":13,"dx_em":0,"dy_em":0}`
  第 `page` 叶、第 `col` 列（从 1 起、自右向左，右半叶接左半叶连续计；9 列的筒子页是 1–18）、第 `row` 格（从 1 起）的
  **字格中心**，可再按字号微调。列宽内的小印（`size_em` 取 0.6–0.92）用它严丝合缝地落进空格：不压正文、不压界行。
  `page` / `col` / `row` 必须是从 1 起的整数；越出行款报错（`OverlayError::CellOutOfRange`）。

**《通鑑紀事本末・敘》样例**（`samples/tongjian-xu.tenglu.json`）的 3 枚列宽内小印，都是列格锚点：

| id | 印式 | 尺寸（em） | 落位 |
| --- | --- | --- | --- |
| `luling` | 椭圆朱文引首印「廬陵」 | 0.62 × 0.92 | 第 1 叶第 1 列第 11 格（卷首题下空位） |
| `chengzhai` | 朱文方印「誠齋」 | 0.88 × 0.88 | 第 1 叶第 1 列第 13 格 |
| `yang-wanli-yin` | 白文方印「楊萬里印」 | 0.90 × 0.90 | 第 2 叶第 18 列（落款列）第 21 格，落款「敘」下 |

### 与引擎的关系

引擎只产出 `DisplayList`。整叶排版 `BookSpec::layout(text, mode) -> Vec<DisplayList>` 每页一份，
原点在**版框外缘右上角**（与 `overlays` 的 `"origin": "frame"` 一致），`DisplayList::size` 是含版框的页面尺寸；
天头、地脚、左右留白（`margins_mm`）由渲染器加在外面。正文里的 `\n` 是强制换列（排版层用，不是源文本语法）。
**直接排文档**（阶段 2）：`BookSpec::layout_document(&doc, &LayoutOptions { punct, revision, paragraph_breaks, colophon_indent, notes })`
返回每页显示列表；`place_document` 另外返回 `{锚:名}` 的落点与批注锚字的字格。块的排法：
卷首题另起一列从顶格排；只含夹注的段落是署名行，紧跟卷首题且放得下时与题同列、底端对齐；
正文段落默认每段另起一列（`run_on()` 接排）；落款另起一列低 `colophon_indent`（默认 4）格，续列同样缩进。
行内规则（句读去重、避头尾、标点挤压、双行夹注均分与跨列续排、校改两种呈现）写在 `crates/engine/src/layout.rs` 模块文档里，由同文件单测钉住。

**批注**（阶段 3）：`LayoutOptions::with_notes(NoteOptions)` 控制侧批、眉批、脚注画不画（默认都不画，
与阶段 2 的输出一致）；对应侧车预设的 `show.side / show.head / show.foot` 与 `annotations.{side,head,foot}`。
天头、地脚高度由调用方以正文 em 交给引擎：`NoteOptions::all().with_rooms(margins_mm.top / font_size_mm, margins_mm.bottom / font_size_mm)`。
规则写在 `crates/engine/src/notes.rs` 模块文档里，由同文件与 `layout.rs` 的单测钉住：

| 类别 | 位置 | 字号 / 颜色 | 排法 |
| --- | --- | --- | --- |
| 侧批 `{侧:…}` | 锚字所在列的**右界行**上（与校改旁注同一列缝，字心压线） | 0.45em，朱 `Vermilion` | 从首个锚字顶边起竖排；遇校改旁注、补字符号、前一条侧批则下移（留 0.1em 缝）；锚字以下放不下就上提到列底；整列放不下则填满后顺延到下一列右界行，不丢字 |
| 眉批 `{眉:…}` | 天头：y ∈ `[-head_room + 呼吸, -0.4em]`（y 为负，在版框外缘之上） | 0.5em，朱 `Vermilion` | 右起左行分短列，每列至多 5 字并按天头可用高度自适应、各列均分、顶端齐平；首列对齐首个锚字所在列中线，同半叶后一条向左让开，超出半叶左缘则向右收回，不跨版心 |
| 脚注 `{脚:…}` | 地脚：y ∈ `[页高 + 0.4em, 页高 + foot_room - 呼吸]` | 0.6em，墨 `Ink`（侧车 `annotations.foot.color`） | 同眉批，上下镜像 |

呼吸留白：离版框 0.4em，离纸边 `max(0.5em, 天头/地脚高 × 15%)`。短列列距为批注字号的 1.3 倍。
句读模式下批注里的标点同样变成小号圈点；现代标点模式下保留竖排标点，且结束类标点不落短列列首（能挂则挂在上一列末，否则连同前一字推到新列）。
《心经》样例天头 32mm ≈ 4.27em、地脚 24mm = 3.2em，眉批每列 4 字两列、脚注每列 3 字，排布从容，故侧车留白不改。
预览里批校本（`xinjing-leaf-*`）画全部批注；现代本（`xinjing-modern-leaf-*`）按 `presets.modern.show` 只留脚注。
`HalfLeaf` 单页没有半叶分界：眉批、脚注的避让边界就是整页宽，不会被截断或越出页宽。

显示列表里的颜色是语义色 `Color::{Ink, Vermilion, Muted, Crimson, Hairline}`，色值由渲染器决定。

**句读画法**（阶段 B1）：`LayoutOptions::with_judou(JudouStyle)`。`Classic`（默认）句圈读点，挂在锚字右下四分之一处；
`HollowRing` 是刻本细朱圈：句与读一律画成朱色空心小圈（半径 0.12em、描边 0.022em，由 `Mark::stroke_width` 交给渲染器），
圆心在锚字右缘外 0.03em、底边上，且离右界行至少 0.02em；配 `row_pitch_em ≈ 1.1` 时小圈正好落在上下两字的字缝正中。
夹注小字的句读按小字号同比缩小。侧批 / 眉批 / 脚注里的句读仍用 `Classic`。

**刻本白纸楷体**（阶段 B1）：`SvgOptions::kaishu_white(w, h)`：纸色 `#ffffff`、朱 `#b3261e`、字体链 `guji_svg::KAISHU_FONTS`
（`Kaiti TC, STKaiti, BiauKai, Kaiti SC, FZKai-Z03, LXGW WenKai TC, …, AR PL UKai TW/CN, Songti TC, Noto Serif CJK TC, …, serif`：
macOS 用系统楷体，Linux 上有 `fonts-arphic-ukai` 就用文鼎楷体，都没有回退宋体）；`with_paper` / `with_font_family` 可单独改。
《通鑑紀事本末・敘》基准（`samples/tongjian-xu.txt`）的 B1 参数在 `crates/svg/examples/support/tongjian_b1.rs`：
筒子页每半叶 9 列 × 21 字、列距 1.55em、行距 1.10em、`zhusi_fine`、`HollowRing`、白纸楷体；
`cargo run -p guji-svg --example tongjian_b1_svg` 生成第一叶 `samples/preview/tongjian-xu-b1.svg`（测试 `tests/tongjian_b1.rs` 校验它没过期）。
B1 的版心仍是简式（书名 + 叶码）；三段版心、卷首题缩进、`◎` 篇题、卷尾题见上文 B2，书名线、印章在 B3。

**书名线 / 专名线**（阶段 B3）：`LayoutOptions::with_title_lines(Color::Vermilion)`（字段 `title_lines: Option<Color>`，默认 `None`，
旧样例逐字节不变）。打开后：

| 源文本 | 古籍模式（`title_lines = Some`） | 现代本 / 关闭时 |
| --- | --- | --- |
| `《通鑑》` | `《》` 不占格；被包裹字左侧画朱色细波浪线（振幅 0.035em、波长 0.34em、线宽 0.028em） | 现代标点竖排 `︽通鑑︾`；句读 / 白文本整对删除，不画线 |
| `_林甫_` | `_` 不占格；字左侧画朱色单细直线（线宽 0.028em） | `_` 不占格，不画线 |

线的中轴在字格左缘外 `min(0.10em, 列缝 × 0.45)`（列距 1.55em 时离左界行还有 0.175em），上下各缩进 0.06em，
所以相邻专名、相邻字之间自然留出断口；书名跨列时在上一列末字底端断开、在下一列首字顶端续画（跨叶同理）。
线段都是普通的 `Item::Stroke`（波浪线拆成首尾相接的圆头短线段），SVG 写出器与桌面端不需要新图元。
`source_map` 只记排出来的字，每个字的区间仍指回它自己的字节——`《》`、`_` 不占字格也不进映射。
B3 预览：`cargo run -p guji-svg --example tongjian_b3_svg` 生成 `samples/preview/tongjian-xu-b3-leaf{1,2}.svg`
（参数在 `crates/svg/examples/support/tongjian_b3.rs`，测试 `tests/tongjian_b3.rs` 校验没过期、线不压字不压界行、印章在列宽内不压正文）。

**字格 → 源文本（SourceMap）**：`BookSpec::place_spanned(&doc, Some(&spans), &options)` 与 `place_document` 排出同样的页，
另外填 `DocumentLayout::source_map: Vec<GlyphSpot>`（`place_document` 留空）。`GlyphSpot { page, bounds, span }`：
`bounds` 是版框坐标的字格（右上原点、x 向左，`x..x+width` 是字格从右缘到左缘，与 `Glyph::origin` / `size` 一致），
`span` 是这个字在源文本里的区间。覆盖正文字与现代标点、双行夹注小字、校改（显痕本的原字与旁注改字、增补小字、
被删的原字；净本只有改后字）、侧批 / 眉批 / 脚注的每个小字；句读模式下变成圈点的标点、白文本里删掉的标点不占字格。
映射是排版时与显示列表并行记下的，推出（避头）、跨列、跨叶都跟着走；`DisplayList` 仍只管画。查询：

- `DocumentLayout::spot_at(page, Point)`：点命中的字格，重叠时取面积最小的（夹注、旁注小字优先）。
- `DocumentLayout::spot_for_offset(offset)`：光标字节偏移对应的字格；落在标记、句读标点或不排的字上时退到前面最近的字，再不行取第一个字。

**印章**（阶段 4）：侧车 `overlays` 只提供参数；引擎以 [`StampSpec`] / [`Item::Stamp`] 落到对应叶。
`BookSpec::place_overlays(&mut DocumentLayout, &[StampSpec], preset)` 按 `visible_in` 过滤预设，
纸面锚点用版框比例算中心，语义锚点取 `DocumentLayout::anchors` 再加 `dx_em` / `dy_em`（缺锚报错），
列格锚点用 `BookSpec::cell_center(col, row)` 取字格中心再加 `dx_em` / `dy_em`（越界报错）。
`guji-svg` 用手写解析器读 `overlays`（引擎零 JSON 依赖），渲染时按 `SvgOptions::stamp_assets`
把印章 SVG 嵌进 `<g data-stamp=…>`（平移、旋转、透明度、`mix-blend-mode`）。
批校本预览盖侧车里全部 `visible_in` 含 `annotated` 的章；现代本 `presets.modern.show.overlays = false`，不盖章。

**桌面端：左文右纸**（阶段 5，`app/`）：`app/src/model.rs` 的 `Workspace` 持有源文本、侧车印章与当前预设，
画面层（`app/src/lib.rs`）只把它的 `DocumentLayout` 画到 NSH Canvas、把事件翻成它的方法：

| 操作 | 落在哪 | 规则 |
| --- | --- | --- |
| 左侧编辑源文本 | 文字流 | 每次改动重新 `parse_with_spans` + `place_spanned` + `place_overlays`；写坏（解析错误、缺语义锚点）时状态栏报行号 / 印章 id，右侧保留上一版 |
| 预设切换 | `presets` | 古籍批校本（judou + marked + 全部批注 + 盖章）/ 现代整理本（normal + revised + 只留脚注 + 不盖章；无框无界行无版心的单页）/ 影刻白文本（none + revised + 不画批注 + 盖 `visible_in` 含 `baiwen` 的章） |
| 翻叶 | — | 上一叶 / 下一叶，夹在已排叶数内；重排后叶数变少会自动收回 |
| 印匣落印 | `overlays` | 印匣选一方印，点纸面即落下：纸面锚点（当前叶、版框比例）、`visible_in` 为当前预设；盖一次就收回印匣 |
| 点选 / 拖拽 | `overlays[].anchor` | 点中印章即选中（朱色虚线框）；按住拖动平移。锚点类型不变：纸面锚点改比例，语义锚点、列格锚点改 `dx_em / dy_em`，落款章仍跟着落款走 |
| 缩放 / 倾角 / 撤印 | `size_em`、`rotation_deg` | 每次 ×1.1 或 ÷1.1、宽高同比，夹在 0.6–6 em；每次 ±2°，夹在 ±30°；撤印删掉选中的章 |
| 导出 SVG | — | 三个预设各排一遍，写 `xinjing-{annotated,modern,baiwen}-leaf-N.svg` 与 `xinjing.overlays.json`（`{"tenglu":1,"overlays":[…]}`，能被 `parse_overlays` 原样读回）到 `~/Documents/Tenglu/`；命令行同路径：`cargo run -p nsh-app-app --example export_sample -- <目录>` |

**左文右纸双向定位**：左侧是 NSH 0.5.1 的 `Editor`（`component_ref::<Editor>()` 拿 `EditorApi`），
`Workspace` 用 `parse_with_spans` + `place_spanned` 排版，持有编辑器光标 `(行, UTF-16 列)`：

| 方向 | 触发 | 规则 |
| --- | --- | --- |
| 右 → 左 | 点纸面 | 印章优先：印匣选着印就落印、点中印章就选中 / 拖拽；否则 `spot_at(当前叶, 点)` 命中字就把光标设到它的 `span.start`，画面层 `set_selections([caret])` + `scroll_to_line` + `focus()` |
| 左 → 右 | `Editor` 的 `onSelectionChange` | 取主选区（最后一个）的 `head` 换成字节偏移，`spot_for_offset` 找字格；不在当前叶就翻过去；纸面在字下面画淡琥珀半透明底框；编辑后按同一光标位置重新定位 |

编辑器的位置是「行（从 0 起）+ 行内 UTF-16 码元数」，引擎是 UTF-8 字节偏移：`model::offset_to_position` /
`model::position_to_offset` 互换（越界夹到行尾 / 文末，落在字中间向前取整）。源文本写坏时右侧保留上一版，
但旧版面的区间对不上新文本，定位暂停（状态栏照常报错）。工具栏下方的定位栏写着「定位：第 N 叶 · 「字」 · 源文本第 L 行」。

Canvas 上的印章素材以 `data:image/svg+xml` URI 交给 `Painter::draw_image`，按中心平移、旋转、`global_alpha`、
`Composite::Multiply` 绘制，与 SVG 写出器的 `<g data-stamp>` 一致。


---

## 阶段 B4：新基准四叶与桌面端多样例

**新基准样例**：《通鑑紀事本末・敘》（[`samples/tongjian-xu.txt`](../samples/tongjian-xu.txt)）与卷一《三家分晉》開篇
（[`samples/tongjian-juan1.txt`](../samples/tongjian-juan1.txt)，自「初，智宣子將以瑤爲後」至「帥韓、魏之甲以攻趙氏」），各恰好两叶；
侧车 `tongjian-{xu,juan1}.tenglu.json` 各配 3 枚列格锚点（`"type":"cell"`）的列宽内小印，`visible_in: ["keben", "annotated"]`。
《卷一》第一叶首列卷首题低两格、第二列朱色 `◎` 二级篇题，第二叶正文 17 列排满、最左列是卷尾题「通鑑紀事本末卷一」。

**刻本预设**（`keben`）= B1 视觉层级 + B2 古籍体例 + B3 书名线 / 专名线与印章，参数见
`crates/svg/examples/support/tongjian_b4.rs`；预览 `samples/preview/tongjian-{xu,juan1}-b4-leaf{1,2}.svg`
由 `cargo run -p guji-svg --example tongjian_b4_svg` 生成、`crates/svg/tests/tongjian_b4.rs` 钉住。

**桌面端**：工具栏一键切换《心經》/《通鑑・敘》/《通鑑・卷一》三份内置样例（`include_str!` 编进应用），
切到《通鑑》自动进「刻本」（白纸、系统楷体、朱丝栏、三段式版心、扁平黑鱼尾、空心朱圈、书名 / 专名线），
仍可切到古籍批校本（同 9 列 × 21 字行款，双边乌丝栏 + 双黑鱼尾）、现代整理本（18 列 × 21 字无框）、影刻白文本对照。
桌面端刻本渲染与 B4 预览逐字节一致（`app/src/model.rs` 单元测试）。导出文件名为 `<样例>-<预设>-leaf-<n>.svg`，
导出每份样例都排全部四个预设（《心經》自阶段 C1 起也多一份 `xinjing-keben-leaf-1.svg`）。

**阶段 C1：《心經》雅墨刻本**（用户反馈旧版粗黑双框、密排不好看，解除「旧预览逐字节不变」的限制）。
同一套刻本美学换一副笔墨，与《通鑑》的深绛朱丝栏各具风骨：

| | 《通鑑》刻本（B4） | 《心經》雅墨刻本（C1） |
| --- | --- | --- |
| 纸 | 纯白 `#ffffff` | 极浅米宣纸 `#faf6ee`（`SvgOptions::kaishu_xuan`） |
| 版框 / 界行 | 深绛单框 + 发丝淡灰界行（`RulingSpec::zhusi_fine`） | **清瘦墨框（0.055em）+ 发丝淡灰界行**（`RulingSpec::wusi_fine`） |
| 行款 | 9 列 × 21 字，列距 1.55em，行距 1.10em | 9 列 × 20 字，列距 1.55em，行距 1.10em，**一叶收全经**（280 字，无孤字） |
| 版心 | 三段式 + 扁平墨黑鱼尾 | 同（中段「心經」、下段小号叶码「一」） |
| 句读 / 字体 | 空心细朱圈 / 楷体链 | 同 |
| 印章 | 列格锚点小印 | 三方章都是列格锚点：`yajiao`（朱文圆「謄錄」，第 1 列第 12 格）、`yinshou`（朱文方「般若心要」，第 1 列第 14 格）、`luokuan`（白文方「心經」，第 18 列落款下第 19 格） |

刻本、古籍批校本、影刻白文本共用这一版式（`app/src/model.rs` 的 `xinjing_book()` / `xinjing_options()`，
与 `crates/svg/examples/support/xinjing_c1.rs` 同参数）；批校本在同一版式上保留校改显痕、朱色侧批 / 眉批、墨色脚注与双行夹注
（留白天头 32mm、地脚 24mm），白文本去掉句读。桌面端《心經》打开即是刻本，四个预设都是宣纸楷体（现代整理本仍用宋体）。
预览 `samples/preview/xinjing-{keben,,baiwen}-leaf-1.svg` 由 `cargo run -p guji-svg --example xinjing_svg` 生成，
`crates/svg/tests/xinjing_c1.rs` 钉住版面体例，桌面端渲染与预览逐字节一致。
