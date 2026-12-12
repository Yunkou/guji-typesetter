//! 侧车 `*.tenglu.json` 的轻量读取：只解析印章 `overlays`，不引入 JSON 库。
//!
//! 引擎保持零依赖；版式其它字段仍由调用方按 `docs/format.md` 手写进 `BookSpec`
//!（与阶段 0–3 一致）。未知字段忽略，向前兼容。

use guji_engine::{Color, StampAnchor, StampBlend, StampSpec};

/// 侧车解析错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidecarError(pub String);

impl std::fmt::Display for SidecarError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for SidecarError {}

/// 从侧车 JSON 文本抽出印章列表（`kind == "stamp"`；其它 kind 跳过）。
pub fn parse_overlays(json: &str) -> Result<Vec<StampSpec>, SidecarError> {
    let value = parse_value(json.trim_start())?;
    let root = value
        .as_object()
        .ok_or_else(|| SidecarError("侧车根必须是对象".into()))?;
    let Some(overlays) = root.get("overlays") else {
        return Ok(Vec::new());
    };
    let arr = overlays
        .as_array()
        .ok_or_else(|| SidecarError("`overlays` 必须是数组".into()))?;
    let mut out = Vec::new();
    for (i, item) in arr.iter().enumerate() {
        let obj = item
            .as_object()
            .ok_or_else(|| SidecarError(format!("overlays[{i}] 必须是对象")))?;
        let kind = obj.get("kind").and_then(Json::as_str).unwrap_or("");
        if kind != "stamp" {
            continue;
        }
        out.push(stamp_from_object(obj, i)?);
    }
    Ok(out)
}

fn stamp_from_object(obj: &Map, index: usize) -> Result<StampSpec, SidecarError> {
    let err = |msg: String| SidecarError(format!("overlays[{index}]: {msg}"));
    let id = obj
        .get("id")
        .and_then(Json::as_str)
        .ok_or_else(|| err("缺 id".into()))?
        .to_owned();
    let asset = obj
        .get("asset")
        .and_then(Json::as_str)
        .ok_or_else(|| err("缺 asset".into()))?
        .to_owned();
    let size = obj
        .get("size_em")
        .and_then(Json::as_object)
        .ok_or_else(|| err("缺 size_em".into()))?;
    let width_em = size
        .get("width")
        .and_then(Json::as_f32)
        .ok_or_else(|| err("size_em.width".into()))?;
    let height_em = size
        .get("height")
        .and_then(Json::as_f32)
        .ok_or_else(|| err("size_em.height".into()))?;
    let rotation_deg = obj
        .get("rotation_deg")
        .and_then(Json::as_f32)
        .unwrap_or(0.0);
    let opacity = obj.get("opacity").and_then(Json::as_f32).unwrap_or(1.0);
    let blend = match obj
        .get("blend")
        .and_then(Json::as_str)
        .unwrap_or("multiply")
    {
        "normal" => StampBlend::Normal,
        _ => StampBlend::Multiply,
    };
    let z = obj
        .get("z")
        .and_then(Json::as_f32)
        .map(|v| v as i32)
        .unwrap_or(0);
    let visible_in = obj
        .get("visible_in")
        .and_then(Json::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Json::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let anchor_obj = obj
        .get("anchor")
        .and_then(Json::as_object)
        .ok_or_else(|| err("缺 anchor".into()))?;
    let anchor = match anchor_obj.get("type").and_then(Json::as_str).unwrap_or("") {
        "page" => {
            let page = anchor_obj
                .get("page")
                .and_then(Json::as_f32)
                .ok_or_else(|| err("anchor.page".into()))? as u32;
            let x = anchor_obj
                .get("x")
                .and_then(Json::as_f32)
                .ok_or_else(|| err("anchor.x".into()))?;
            let y = anchor_obj
                .get("y")
                .and_then(Json::as_f32)
                .ok_or_else(|| err("anchor.y".into()))?;
            StampAnchor::Page { page, x, y }
        }
        "semantic" => {
            let name = anchor_obj
                .get("anchor")
                .and_then(Json::as_str)
                .ok_or_else(|| err("anchor.anchor".into()))?
                .to_owned();
            let dx_em = anchor_obj
                .get("dx_em")
                .and_then(Json::as_f32)
                .unwrap_or(0.0);
            let dy_em = anchor_obj
                .get("dy_em")
                .and_then(Json::as_f32)
                .unwrap_or(0.0);
            StampAnchor::Semantic { name, dx_em, dy_em }
        }
        "cell" => {
            let int = |key: &str| {
                anchor_obj
                    .get(key)
                    .and_then(Json::as_f32)
                    .filter(|v| *v >= 1.0 && v.fract() == 0.0)
                    .map(|v| v as u32)
                    .ok_or_else(|| err(format!("anchor.{key} 应是从 1 起的整数")))
            };
            let em = |key: &str| anchor_obj.get(key).and_then(Json::as_f32).unwrap_or(0.0);
            StampAnchor::Cell {
                page: int("page")?,
                col: int("col")?,
                row: int("row")?,
                dx_em: em("dx_em"),
                dy_em: em("dy_em"),
            }
        }
        other => {
            return Err(err(format!("未知 anchor.type `{other}`")));
        }
    };
    Ok(StampSpec {
        id,
        asset,
        width_em,
        height_em,
        rotation_deg,
        opacity,
        color: Color::Vermilion,
        blend,
        z,
        anchor,
        visible_in,
    })
}

// —— 极小 JSON 子集解析（object / array / string / number / bool / null）——

type Map = std::collections::BTreeMap<String, Json>;

#[derive(Debug, Clone)]
#[allow(dead_code)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Map),
}

impl Json {
    fn as_object(&self) -> Option<&Map> {
        match self {
            Json::Object(m) => Some(m),
            _ => None,
        }
    }
    fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(a) => Some(a),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }
    fn as_f32(&self) -> Option<f32> {
        match self {
            Json::Number(n) => Some(*n as f32),
            _ => None,
        }
    }
}

fn parse_value(input: &str) -> Result<Json, SidecarError> {
    let mut i = 0;
    let v = parse_value_at(input.as_bytes(), &mut i)?;
    Ok(v)
}

fn skip_ws(bytes: &[u8], i: &mut usize) {
    while *i < bytes.len() && matches!(bytes[*i], b' ' | b'\t' | b'\n' | b'\r') {
        *i += 1;
    }
}

fn parse_value_at(bytes: &[u8], i: &mut usize) -> Result<Json, SidecarError> {
    skip_ws(bytes, i);
    if *i >= bytes.len() {
        return Err(SidecarError("意外结尾".into()));
    }
    match bytes[*i] {
        b'n' => {
            expect(bytes, i, b"null")?;
            Ok(Json::Null)
        }
        b't' => {
            expect(bytes, i, b"true")?;
            Ok(Json::Bool(true))
        }
        b'f' => {
            expect(bytes, i, b"false")?;
            Ok(Json::Bool(false))
        }
        b'"' => Ok(Json::String(parse_string(bytes, i)?)),
        b'[' => parse_array(bytes, i),
        b'{' => parse_object(bytes, i),
        b'-' | b'0'..=b'9' => parse_number(bytes, i),
        c => Err(SidecarError(format!("意外字符 `{}`", c as char))),
    }
}

fn expect(bytes: &[u8], i: &mut usize, lit: &[u8]) -> Result<(), SidecarError> {
    if bytes[*i..].starts_with(lit) {
        *i += lit.len();
        Ok(())
    } else {
        Err(SidecarError(format!(
            "期望 `{}`",
            String::from_utf8_lossy(lit)
        )))
    }
}

fn parse_string(bytes: &[u8], i: &mut usize) -> Result<String, SidecarError> {
    *i += 1; // opening quote
    let mut out = String::new();
    while *i < bytes.len() {
        match bytes[*i] {
            b'"' => {
                *i += 1;
                return Ok(out);
            }
            b'\\' => {
                *i += 1;
                if *i >= bytes.len() {
                    return Err(SidecarError("字符串转义不完整".into()));
                }
                match bytes[*i] {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        *i += 1;
                        if *i + 4 > bytes.len() {
                            return Err(SidecarError("\\u 转义不完整".into()));
                        }
                        let hex = std::str::from_utf8(&bytes[*i..*i + 4])
                            .map_err(|_| SidecarError("\\u 非 UTF-8".into()))?;
                        let cp = u32::from_str_radix(hex, 16)
                            .map_err(|_| SidecarError("\\u 非十六进制".into()))?;
                        out.push(
                            char::from_u32(cp).ok_or_else(|| SidecarError("非法码点".into()))?,
                        );
                        *i += 3; // loop +1
                    }
                    c => {
                        return Err(SidecarError(format!("未知转义 `\\{}`", c as char)));
                    }
                }
                *i += 1;
            }
            _ => {
                let ch = next_utf8(bytes, i)?;
                out.push(ch);
            }
        }
    }
    Err(SidecarError("字符串未闭合".into()))
}

fn next_utf8(bytes: &[u8], i: &mut usize) -> Result<char, SidecarError> {
    let rest = &bytes[*i..];
    let ch = std::str::from_utf8(rest)
        .ok()
        .and_then(|s| s.chars().next())
        .ok_or_else(|| SidecarError("非法 UTF-8".into()))?;
    *i += ch.len_utf8();
    Ok(ch)
}

fn parse_array(bytes: &[u8], i: &mut usize) -> Result<Json, SidecarError> {
    *i += 1;
    let mut items = Vec::new();
    loop {
        skip_ws(bytes, i);
        if *i < bytes.len() && bytes[*i] == b']' {
            *i += 1;
            return Ok(Json::Array(items));
        }
        if !items.is_empty() {
            skip_ws(bytes, i);
            expect(bytes, i, b",")?;
        }
        items.push(parse_value_at(bytes, i)?);
    }
}

fn parse_object(bytes: &[u8], i: &mut usize) -> Result<Json, SidecarError> {
    *i += 1;
    let mut map = Map::new();
    loop {
        skip_ws(bytes, i);
        if *i < bytes.len() && bytes[*i] == b'}' {
            *i += 1;
            return Ok(Json::Object(map));
        }
        if !map.is_empty() {
            skip_ws(bytes, i);
            expect(bytes, i, b",")?;
            skip_ws(bytes, i);
        }
        if *i >= bytes.len() || bytes[*i] != b'"' {
            return Err(SidecarError("对象键必须是字符串".into()));
        }
        let key = parse_string(bytes, i)?;
        skip_ws(bytes, i);
        expect(bytes, i, b":")?;
        let value = parse_value_at(bytes, i)?;
        map.insert(key, value);
    }
}

fn parse_number(bytes: &[u8], i: &mut usize) -> Result<Json, SidecarError> {
    let start = *i;
    if bytes[*i] == b'-' {
        *i += 1;
    }
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    if *i < bytes.len() && bytes[*i] == b'.' {
        *i += 1;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
    }
    if *i < bytes.len() && matches!(bytes[*i], b'e' | b'E') {
        *i += 1;
        if *i < bytes.len() && matches!(bytes[*i], b'+' | b'-') {
            *i += 1;
        }
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
    }
    let s =
        std::str::from_utf8(&bytes[start..*i]).map_err(|_| SidecarError("数字非 UTF-8".into()))?;
    let n: f64 = s
        .parse()
        .map_err(|_| SidecarError(format!("非法数字 `{s}`")))?;
    Ok(Json::Number(n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use guji_engine::StampAnchor;

    #[test]
    fn parses_tongjian_cell_anchored_seals() {
        let json = include_str!("../../../samples/tongjian-xu.tenglu.json");
        let stamps = parse_overlays(json).unwrap();
        let ids: Vec<&str> = stamps.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["luling", "chengzhai", "yang-wanli-yin"]);
        assert_eq!(
            stamps[1].anchor,
            StampAnchor::Cell {
                page: 1,
                col: 1,
                row: 13,
                dx_em: 0.0,
                dy_em: 0.0
            }
        );
        for s in &stamps {
            assert!(
                s.width_em <= 0.92 && s.height_em <= 0.92,
                "{} 在列宽以内",
                s.id
            );
        }
    }

    #[test]
    fn cell_anchor_needs_positive_integers() {
        let json = r#"{"overlays":[{"id":"x","kind":"stamp","asset":"a.svg","size_em":{"width":0.9,"height":0.9},"anchor":{"type":"cell","page":1,"col":0,"row":2}}]}"#;
        assert!(parse_overlays(json).unwrap_err().0.contains("anchor.col"));
    }

    #[test]
    fn parses_xinjing_overlays() {
        let json = include_str!("../../../samples/xinjing.tenglu.json");
        let stamps = parse_overlays(json).unwrap();
        assert_eq!(stamps.len(), 3);
        // C1：三方章都是列宽内的列格对齐小印
        let cell = |s: &guji_engine::StampSpec| match s.anchor {
            StampAnchor::Cell {
                page,
                col,
                row,
                dx_em,
                dy_em,
            } => (page, col, row, dx_em, dy_em),
            ref other => panic!("{} 应是列格锚点：{other:?}", s.id),
        };
        assert_eq!(stamps[0].id, "yinshou");
        assert_eq!(cell(&stamps[0]), (1, 1, 14, 0.0, 0.0));
        assert_eq!(stamps[1].id, "yajiao");
        assert_eq!(cell(&stamps[1]), (1, 1, 12, 0.0, 0.0));
        assert!(stamps[1].visible_in.contains(&"baiwen".to_owned()));
        assert_eq!(stamps[2].id, "luokuan");
        assert_eq!(cell(&stamps[2]), (1, 18, 19, 0.0, 0.0));
        for s in &stamps {
            assert!(
                s.width_em <= 1.0 && s.height_em <= 1.0,
                "{} 不超一个字宽",
                s.id
            );
            assert!(s.visible_in.contains(&"keben".to_owned()), "{}", s.id);
        }
        assert!((stamps[2].width_em - 0.88).abs() < 1e-6);
    }

    #[test]
    fn missing_overlays_is_empty() {
        assert!(parse_overlays(r#"{"tenglu":1}"#).unwrap().is_empty());
    }
}

/// Optional page / grid / margins from a sidecar. Absent fields stay `None`
/// so the caller can keep its current defaults.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageLayout {
    pub columns: Option<u32>,
    pub chars_per_column: Option<u32>,
    pub font_size_mm: Option<f32>,
    pub column_pitch_em: Option<f32>,
    pub row_pitch_em: Option<f32>,
    /// `(top, bottom, left, right)` in millimetres.
    pub margins_mm: Option<(f32, f32, f32, f32)>,
    /// `page.leaf.layout`: `"folded"` or `"single"`.
    pub leaf_layout: Option<String>,
    /// `ruling.column_lines.kind`: `"wusi"` / `"zhusi"` / `"none"`.
    pub ruling_kind: Option<String>,
    /// `ruling.frame.style`: `"double"` / `"double_sides"` / `"single"` / `"none"`.
    pub frame_style: Option<String>,
    /// `banxin.enabled`. `None` means the sidecar did not say.
    pub banxin_enabled: Option<bool>,
}

/// Read optional layout fields from a sidecar. Missing `page` / `ruling` /
/// `banxin` is fine — every field stays `None`. Unknown keys are ignored.
pub fn parse_page_layout(json: &str) -> Result<PageLayout, SidecarError> {
    let mut out = PageLayout::default();
    let Ok(root) = parse_value(json) else {
        // Overlays-only callers may pass broken JSON elsewhere; layout is best-effort.
        return Ok(out);
    };
    let Some(obj) = root.as_object() else {
        return Ok(out);
    };

    if let Some(page) = obj.get("page").and_then(Json::as_object) {
        if let Some(grid) = page.get("grid").and_then(Json::as_object) {
            out.columns = grid.get("columns").and_then(Json::as_u32);
            out.chars_per_column = grid.get("chars_per_column").and_then(Json::as_u32);
            out.font_size_mm = grid.get("font_size_mm").and_then(Json::as_f32);
            out.column_pitch_em = grid.get("column_pitch_em").and_then(Json::as_f32);
            out.row_pitch_em = grid.get("row_pitch_em").and_then(Json::as_f32);
        }
        if let Some(m) = page.get("margins_mm").and_then(Json::as_object) {
            let top = m.get("top").and_then(Json::as_f32);
            let bottom = m.get("bottom").and_then(Json::as_f32);
            let left = m.get("left").and_then(Json::as_f32);
            let right = m.get("right").and_then(Json::as_f32);
            if let (Some(t), Some(b), Some(l), Some(r)) = (top, bottom, left, right) {
                out.margins_mm = Some((t, b, l, r));
            }
        }
        if let Some(leaf) = page.get("leaf").and_then(Json::as_object) {
            out.leaf_layout = leaf.get("layout").and_then(Json::as_str).map(str::to_owned);
        }
    }

    if let Some(ruling) = obj.get("ruling").and_then(Json::as_object) {
        if let Some(frame) = ruling.get("frame").and_then(Json::as_object) {
            out.frame_style = frame.get("style").and_then(Json::as_str).map(str::to_owned);
        }
        if let Some(lines) = ruling.get("column_lines").and_then(Json::as_object) {
            out.ruling_kind = lines.get("kind").and_then(Json::as_str).map(str::to_owned);
        }
    }

    if let Some(banxin) = obj.get("banxin").and_then(Json::as_object) {
        out.banxin_enabled = banxin.get("enabled").and_then(Json::as_bool);
    }

    Ok(out)
}

impl Json {
    fn as_u32(&self) -> Option<u32> {
        match self {
            Json::Number(n) if *n >= 0.0 && n.fract() == 0.0 && *n <= u32::MAX as f64 => {
                Some(*n as u32)
            }
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

#[cfg(test)]
mod page_layout_tests {
    use super::*;

    #[test]
    fn parse_page_layout_reads_xinjing_grid() {
        let json = include_str!("../../../samples/xinjing.tenglu.json");
        let page = parse_page_layout(json).unwrap();
        assert_eq!(page.columns, Some(9));
        assert_eq!(page.chars_per_column, Some(20));
        assert_eq!(page.column_pitch_em, Some(1.55));
        assert!((page.row_pitch_em.unwrap() - 1.1).abs() < 1e-6);
        assert_eq!(page.margins_mm, Some((32.0, 24.0, 14.0, 14.0)));
        assert_eq!(page.leaf_layout.as_deref(), Some("folded"));
        assert_eq!(page.ruling_kind.as_deref(), Some("wusi"));
        assert_eq!(page.frame_style.as_deref(), Some("single"));
        assert_eq!(page.banxin_enabled, Some(true));
    }

    #[test]
    fn parse_page_layout_is_empty_when_page_absent() {
        let json = include_str!("../../../samples/tongjian-juan1.tenglu.json");
        let page = parse_page_layout(json).unwrap();
        assert_eq!(page, PageLayout::default());
    }
}
