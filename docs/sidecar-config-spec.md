# 侧车配置规范（`*.tenglu.json`）

## 设计原则

侧车配置文件与源文本一一对应，存放版式参数和装饰层数据，保持源文本的纯净性。

- 文件命名：与源文本同名，扩展名为 `.tenglu.json`（例：`xinjing.txt` → `xinjing.tenglu.json`）
- 格式：JSON
- 编码：UTF-8

## 完整结构

```json
{
  "meta": {
    "title": "文档标题",
    "author": "作者",
    "edition": "版本说明",
    "source": "底本来源"
  },
  "layout": {
    "paper": {
      "width": 210.0,
      "height": 297.0,
      "unit": "mm"
    },
    "margins": {
      "top": 30.0,
      "bottom": 25.0,
      "left": 20.0,
      "right": 20.0,
      "inner": 15.0,
      "outer": 15.0,
      "unit": "mm"
    },
    "grid": {
      "columns": 10,
      "chars_per_column": 20,
      "font_size": 12.0,
      "line_spacing": 1.0
    },
    "border": {
      "enabled": true,
      "style": "wusilanfull",
      "width": 0.5,
      "color": "#000000"
    },
    "spine": {
      "enabled": true,
      "fishtail": "single",
      "title": "般若波罗蜜多心经",
      "page_number_format": "arabic"
    }
  },
  "overlays": [
    {
      "type": "seal",
      "id": "yinshou",
      "image_path": "./seals/yinshou.png",
      "anchor": {
        "type": "paper",
        "page": 1,
        "position": {
          "x_ratio": 0.85,
          "y_ratio": 0.15
        }
      },
      "transform": {
        "scale": 1.0,
        "rotate_deg": 0.0,
        "opacity": 0.8
      }
    }
  ],
  "footnotes": {
    "注1": "注释内容"
  }
}
```

## 字段说明

### 1. `meta`（元数据）

| 字段 | 类型 | 必需 | 说明 |
|------|------|------|------|
| `title` | string | 否 | 文档标题，用于版心鱼尾和导出元数据 |
| `author` | string | 否 | 作者或编者 |
| `edition` | string | 否 | 版本说明（如"康熙本"、"整理本"） |
| `source` | string | 否 | 底本来源 |

### 2. `layout`（版式参数）

#### 2.1 `paper`（纸张）

| 字段 | 类型 | 默认值 | 说明 |
|------|------|--------|------|
| `width` | number | 210.0 | 纸张宽度 |
| `height` | number | 297.0 | 纸张高度 |
| `unit` | string | "mm" | 单位：`"mm"`, `"cm"`, `"inch"`, `"pt"` |

#### 2.2 `margins`（留白）

| 字段 | 类型 | 默认值 | 说明 |
|------|------|--------|------|
| `top` | number | 30.0 | 天头（上边距） |
| `bottom` | number | 25.0 | 地脚（下边距） |
| `left` | number | 20.0 | 左侧（单页装订边，双页口边） |
| `right` | number | 20.0 | 右侧（单页口边，双页装订边） |
| `inner` | number | - | 装订边（双页模式，覆盖 left/right） |
| `outer` | number | - | 切口边（双页模式） |
| `unit` | string | "mm" | 单位 |

#### 2.3 `grid`（字格网格）

| 字段 | 类型 | 默认值 | 说明 |
|------|------|--------|------|
| `columns` | integer | 10 | 每版列数 |
| `chars_per_column` | integer | 20 | 每列字数 |
| `font_size` | number | 12.0 | 字号（pt），同时决定字格边长 |
| `line_spacing` | number | 1.0 | 列间距（相对字号的倍数） |

#### 2.4 `border`（乌丝栏/边框）

| 字段 | 类型 | 默认值 | 说明 |
|------|------|--------|------|
| `enabled` | boolean | false | 是否绘制边框 |
| `style` | string | "single" | 边框样式：<br>• `"single"` 单边框<br>• `"double"` 双边框<br>• `"wusilanfull"` 全黑口（四周 + 界行）<br>• `"wusilanvertical"` 竖黑口（仅界行） |
| `width` | number | 0.5 | 线宽（pt） |
| `color` | string | "#000000" | 颜色（十六进制或颜色名） |

#### 2.5 `spine`（版心/鱼尾）

| 字段 | 类型 | 默认值 | 说明 |
|------|------|--------|------|
| `enabled` | boolean | false | 是否绘制版心鱼尾 |
| `fishtail` | string | "none" | 鱼尾样式：<br>• `"none"` 无鱼尾<br>• `"single"` 单鱼尾<br>• `"double"` 双鱼尾<br>• `"elephant"` 象鼻 |
| `title` | string | - | 版心中显示的篇名（书名） |
| `page_number_format` | string | "none" | 页码格式：<br>• `"none"` 无页码<br>• `"arabic"` 阿拉伯数字<br>• `"chinese"` 汉字数字<br>• `"leaf"` 叶码（一、一之二） |

### 3. `overlays`（装饰层/印章）

每个印章对象包含以下字段：

| 字段 | 类型 | 必需 | 说明 |
|------|------|------|------|
| `type` | string | 是 | 类型：当前仅支持 `"seal"`（印章） |
| `id` | string | 是 | 唯一标识符 |
| `image_path` | string | 是 | 图像文件路径（相对配置文件或绝对路径） |
| `anchor` | object | 是 | 锚点配置（见下文） |
| `transform` | object | 否 | 变换参数（见下文） |

#### 3.1 `anchor`（锚点）

印章的定位方式，分为**纸面锚点**和**语义锚点**两种。

##### 纸面锚点（固定位置）

用于引首章、压角章、藏书印、骑缝章等与纸面区域对齐的印章。

```json
{
  "type": "paper",
  "page": 1,
  "position": {
    "x_ratio": 0.85,
    "y_ratio": 0.15
  }
}
```

| 字段 | 类型 | 说明 |
|------|------|------|
| `type` | string | 固定为 `"paper"` |
| `page` | integer | 页码（1-based） |
| `position.x_ratio` | number | 横向位置（0.0=左边界，1.0=右边界） |
| `position.y_ratio` | number | 纵向位置（0.0=上边界，1.0=下边界） |

##### 语义锚点（跟随文本）

用于序言落款印、章首印等跟着某段文字走的印章。正文增删导致落款换页时，印章跟随移动。

```json
{
  "type": "semantic",
  "text_anchor": "菩萨摩诃萨",
  "offset": {
    "x_chars": 1.5,
    "y_chars": -2.0
  }
}
```

| 字段 | 类型 | 说明 |
|------|------|------|
| `type` | string | 固定为 `"semantic"` |
| `text_anchor` | string | 锚定的文本片段（首次出现） |
| `offset.x_chars` | number | 横向偏移（以字格为单位，正值向左） |
| `offset.y_chars` | number | 纵向偏移（以字格为单位，正值向下） |

#### 3.2 `transform`（变换）

| 字段 | 类型 | 默认值 | 说明 |
|------|------|--------|------|
| `scale` | number | 1.0 | 缩放倍数 |
| `rotate_deg` | number | 0.0 | 旋转角度（度，逆时针为正） |
| `opacity` | number | 1.0 | 不透明度（0.0=完全透明，1.0=完全不透明） |

### 4. `footnotes`（脚注内容）

键值对映射，键为源文本中的脚注锚点标识符，值为脚注内容。

```json
{
  "footnotes": {
    "注1": "梵文 Avalokiteśvara，玉篇译为观世音。",
    "注2": "此时已入甚深三昧。"
  }
}
```

## 配置优先级

1. 侧车配置文件中的显式值
2. 应用内用户设置
3. 引擎默认值

## 示例

见 `samples/xinjing.tenglu.json`，展示《心经》的完整版式配置。
