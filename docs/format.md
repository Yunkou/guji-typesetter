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
| 空行 | 分段。段内换行不算数，直接接上 | |
| `> 落款` | 落款行（单独一行）。不算正文，是印章语义锚点的常见落脚处 | `> 歲在丙午冬月，謄錄樣本敬書。` |
| `% 注释` | 行首 `%`：整行忽略 | |
| `{{小字}}` | 双行夹注 | `菩薩{{即觀世音菩薩}}` |
| `[原>改]` | 校改：保留底本原字与校改字。`[>度]` 是增补，`[衍>]` 是删除 | `心無[挂>罣]礙` |
| `{侧:批语}` | 侧批，锚在紧邻其前的 1 个正文字 | `色即是空{侧4:…}` |
| `{侧N:批语}` | 同上，锚在紧邻其前的 N 个正文字（N ≥ 1） | |
| `{眉:批语}` / `{眉N:批语}` | 眉批（天头） | |
| `{脚:释文}` / `{脚N:释文}` | 脚注（地脚），按出现顺序自动编号 | |
| `{锚:名}` | 不占位的命名锚点，供侧车里的语义锚点引用 | `敬書{锚:落款}` |
| `\x` | 转义：`\{ \} \[ \] \> \\` 当字面字符 | |

补充规则：

- 标签名接受繁体别名：`側`、`腳`、`錨`。冒号接受 `:` 与 `：`。
- 批注标记写在被批文字**之后、后随标点之前**（`…苦厄{眉5:…}。`），这样锚定文字是连续的。
- **锚点字数 N** 数的是紧邻其前的**正文字**，按**校改后**的文字计，跳过标点、夹注与其他批注。
- 标记不嵌套（夹注里不能再放批注，批语里不能再放夹注）。夹注/批语里要写 `}` 就转义。
- 孤立的 `}` `]`、未闭合的标记、未知标签、缺 `:` 或 `>`、空内容都是**解析错误**，报错带段落起始行号，不会悄悄吞掉。

### 校改的两种呈现

校改本身不含样式，呈现由侧车的预设决定：

- `revision: "revised"`（净本）：只用改后的字。
- `revision: "marked"`（校改本）：原字旁加朱点，改字小字写在旁边。
- 取底本原字（`Original`）用于对照与导出校勘记。

### 解析 API

`guji_engine::parse(&str) -> Result<Document, ParseError>`（`crates/engine/src/source.rs`）。
`Document::body_text(RevisionView)` 取只含正文的纯文本，供当前的网格排版使用；
夹注折行、批注避让等排版语义由后续阶段接入。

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
"grid":    { "columns": 9, "chars_per_column": 18, "font_size_mm": 7.5, "column_pitch_em": 1.35 }
```

`columns` 是**每半叶**的列数。`column_pitch_em` 是列距（含界行）占字号的倍数，当前引擎固定为 1，阶段 1 接入。

### `ruling`（乌丝栏）

- `frame`：版框。`style` 为 `double`（四周双边）/ `single` / `none`，另有外框粗、内框粗、间距、颜色。
- `column_lines`：界行。`kind: "wusi"`（乌丝栏，墨线）。朱丝栏将来用 `"zhusi"` 加颜色。

### `banxin`（版心）

`elements` 自上而下排布：`fishtail`（`style` 黑/白，`position` upper/lower，`direction` 方向）、`book_title`（竖排书名）、`leaf_number`（叶码，`numerals: "hanzi"`）。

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

### 与引擎的关系

引擎只产出 `DisplayList`。阶段 4 会给它加 `Item::Stamp`；侧车只提供参数，不承载排版结果。
