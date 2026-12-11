//! 批注（阶段 3）：侧批、眉批、脚注。
//!
//! - **侧批**（`{侧:…}`）：朱色小字（默认 0.45em），竖排在锚字所在列**右侧界行**上（与校改旁注同一条列缝），
//!   从首个锚字的顶边起排。同一列缝里已有校改旁注、增补符号或别的侧批时向下避让；
//!   锚字以下放不下就把起点上提；整列都放不下时填满本列缝后顺延到下一列的右界行，不丢字。
//! - **眉批**（`{眉:…}`）：朱色小字（默认 0.5em），排在天头（版框上缘之上）。分短列右起左行，
//!   每列至多 [`MAX_PER_COLUMN`] 字、按天头可用高度自适应，各列等分、顶端齐平；
//!   首列对齐首个锚字所在列，遇同半叶前一条眉批则向左让开，超出半叶左缘则向右收回。
//!   上下留呼吸：离版框 [`INNER_GAP`]em，离纸边 `max(0.5em, 天头高 × 15%)`。
//! - **脚注**（`{脚:…}`）：墨色小字（默认 0.6em，侧车 `annotations.foot`），排在地脚，规则与眉批相同、上下镜像。
//!
//! 天头、地脚的高度（`head_room` / `foot_room`，以正文字号计）由调用方按纸张留白给出，
//! 引擎据此保证批注不压版框、不出纸边。坐标仍是版框外缘右上角为原点，眉批的 y 为负、脚注的 y 大于页高。

use crate::grid::judou_mark;
use crate::punct::vertical_form;
use crate::{Color, Glyph, Item, Point, Rect};
use std::collections::BTreeMap;

const EPS: f32 = 1e-4;
/// 眉批 / 脚注每个短列至多几字
pub const MAX_PER_COLUMN: usize = 5;
/// 眉批 / 脚注短列的列距（批注字号的倍数）
pub const LINE_PITCH: f32 = 1.3;
/// 眉批 / 脚注离版框的留白（正文 em）
pub const INNER_GAP: f32 = 0.4;
/// 侧批之间、侧批与校改旁注之间的最小间隙（em）
const SIDE_GAP: f32 = 0.1;

/// 一类批注的呈现：是否画、字号（正文 em 的倍数）、语义色。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteStyle {
    pub show: bool,
    pub size: f32,
    pub color: Color,
}

/// 批注选项。默认全部不画（与阶段 2 的输出一致）；批校本用 [`NoteOptions::all`]。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteOptions {
    pub side: NoteStyle,
    pub head: NoteStyle,
    pub foot: NoteStyle,
    /// 天头高（版框上缘到纸边，正文 em）
    pub head_room: f32,
    /// 地脚高（版框下缘到纸边，正文 em）
    pub foot_room: f32,
}

impl Default for NoteOptions {
    fn default() -> Self {
        Self::hidden()
    }
}

impl NoteOptions {
    /// 什么批注都不画。
    pub fn hidden() -> Self {
        Self {
            side: NoteStyle {
                show: false,
                size: 0.45,
                color: Color::Vermilion,
            },
            head: NoteStyle {
                show: false,
                size: 0.5,
                color: Color::Vermilion,
            },
            foot: NoteStyle {
                show: false,
                size: 0.6,
                color: Color::Ink,
            },
            head_room: 4.0,
            foot_room: 3.0,
        }
    }

    /// 侧批、眉批、脚注都画。
    pub fn all() -> Self {
        Self::hidden().show(true, true, true)
    }

    /// 分别开关侧批、眉批、脚注。
    pub fn show(mut self, side: bool, head: bool, foot: bool) -> Self {
        self.side.show = side;
        self.head.show = head;
        self.foot.show = foot;
        self
    }

    /// 天头、地脚高（正文 em），通常取 `margins_mm.top / font_size_mm` 与 `margins_mm.bottom / font_size_mm`。
    pub fn with_rooms(mut self, head: f32, foot: f32) -> Self {
        self.head_room = head.max(0.0);
        self.foot_room = foot.max(0.0);
        self
    }
}

/// 批注里的一个小字与其句读（`Some(true)` 读、`Some(false)` 句）。
pub(crate) type NoteChar = (char, Option<bool>);

/// 排出来的一个批注小字：`at` 是列号（侧批）或页号（眉批 / 脚注），`rect` 是字格，
/// `note` / `ch` 是第几条批注的第几个字。引擎据此给批注字记源文本位置。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NoteTrace {
    pub at: usize,
    pub rect: Rect,
    pub note: usize,
    pub ch: usize,
}

fn cell(origin: Point, size: f32) -> Rect {
    Rect {
        x: origin.x,
        y: origin.y,
        width: size,
        height: size,
    }
}

fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

// ———————————————————————— 侧批 ————————————————————————

/// 在 `[lo, hi]` 是否与已占区间相交（留 `SIDE_GAP` 缝）。
fn free(occ: &[(f32, f32)], lo: f32, hi: f32) -> bool {
    occ.iter()
        .all(|&(a, b)| hi + SIDE_GAP <= a + EPS || lo >= b + SIDE_GAP - EPS)
}

/// 在一条列缝里给长 `len` 的侧批找起点：先从 `start` 往下找，找不到再往上提。
pub(crate) fn fit(occ: &[(f32, f32)], len: f32, start: f32, cap: f32) -> Option<f32> {
    let mut down: Vec<f32> = std::iter::once(start)
        .chain(
            occ.iter()
                .map(|&(_, b)| b + SIDE_GAP)
                .filter(|&y| y > start),
        )
        .collect();
    down.sort_by(f32::total_cmp);
    if let Some(y) = down
        .into_iter()
        .find(|&y| y + len <= cap + EPS && free(occ, y, y + len))
    {
        return Some(y);
    }
    let mut up: Vec<f32> = std::iter::once(cap - len)
        .chain(occ.iter().map(|&(a, _)| a - SIDE_GAP - len))
        .filter(|&y| y >= -EPS && y <= start + EPS)
        .collect();
    up.sort_by(|a, b| b.total_cmp(a));
    up.into_iter().find(|&y| free(occ, y, y + len))
}

/// 一条侧批：首个锚字的列号与列内 y（em）。
pub(crate) struct SideNote {
    pub col: usize,
    pub y: f32,
    pub chars: Vec<NoteChar>,
}

/// 排侧批，产出 `(列号, 列内 em 坐标的 Item)`。`occupied` 是各列右界行上已占的纵向区间（em），会被更新。
/// `gap` 是右界行中线相对字格右缘的位置（em，负数在右），`cap` 是每列格数。
pub(crate) fn place_side(
    notes: &[SideNote],
    occupied: &mut BTreeMap<usize, Vec<(f32, f32)>>,
    style: &NoteStyle,
    gap: f32,
    cap: f32,
    trace: &mut Vec<NoteTrace>,
) -> Vec<(usize, Item)> {
    let s = style.size;
    let mut out = Vec::new();
    for (index, note) in notes.iter().enumerate() {
        let (mut col, mut y) = (note.col, note.y);
        let mut rest = &note.chars[..];
        // 极端情况下每列都被占满，也要有出口
        let mut guard = 0;
        while !rest.is_empty() && guard < 10_000 {
            guard += 1;
            let occ = occupied.entry(col).or_default();
            let len = rest.len() as f32 * s;
            let (start, n) = match fit(occ, len, y, cap) {
                Some(start) => (start, rest.len()),
                None => {
                    // 本列缝放不下整条：从 y 起填满能放的一段，余下顺延到下一列
                    let end = occ
                        .iter()
                        .filter(|&&(a, _)| a >= y - EPS)
                        .map(|&(a, _)| a - SIDE_GAP)
                        .fold(cap, f32::min);
                    let n = (((end - y) / s) + EPS).floor().max(0.0) as usize;
                    if n == 0 || !free(occ, y, y + n as f32 * s) {
                        col += 1;
                        y = 0.0;
                        continue;
                    }
                    (y, n.min(rest.len()))
                }
            };
            let done = note.chars.len() - rest.len();
            for (k, c) in rest[..n].iter().enumerate() {
                let origin = pt(gap - s / 2.0, start + k as f32 * s);
                trace.push(NoteTrace {
                    at: col,
                    rect: cell(origin, s),
                    note: index,
                    ch: done + k,
                });
                let mut items = Vec::new();
                push_glyph(&mut items, c, origin, s, style.color);
                out.extend(items.into_iter().map(|i| (col, i)));
            }
            occ.push((start, start + n as f32 * s));
            rest = &rest[n..];
            col += 1;
            y = 0.0;
        }
    }
    out
}

fn push_glyph(out: &mut Vec<Item>, c: &NoteChar, origin: Point, size: f32, color: Color) {
    out.push(Item::Glyph(Glyph {
        ch: c.0,
        origin,
        size,
        color,
    }));
    if let Some(filled) = c.1 {
        out.push(Item::Mark(judou_mark(origin, size, filled)));
    }
}

// ———————————————————————— 眉批 / 脚注 ————————————————————————

/// 一条天头 / 地脚批注（版框坐标）。
pub(crate) struct MarginNote {
    pub page: usize,
    /// 首个锚字所在列的中线 x
    pub center: f32,
    /// 所在半叶的 x 范围（右缘, 左缘）
    pub bounds: (f32, f32),
    pub chars: Vec<NoteChar>,
}

fn width_of(columns: usize, pitch: f32, s: f32) -> f32 {
    columns.saturating_sub(1) as f32 * pitch + s
}

/// 结束类标点（含竖排替代形）：不放在短列列首。
fn is_closing(ch: char) -> bool {
    "。，、；：！？）》」』】〉”’〕"
        .chars()
        .any(|k| k == ch || vertical_form(k) == ch)
}

/// 分短列：各列字数尽量均分、每列不超过 `per`。结束类标点不落列首：
/// 上一列还有余地（不超过 `room`）就挂在列末，否则连同前一个字推到新列。
pub(crate) fn split(chars: &[NoteChar], per: usize, room: usize) -> Vec<Vec<NoteChar>> {
    let per = per.max(1);
    let even = chars
        .len()
        .div_ceil(chars.len().div_ceil(per).max(1))
        .max(1);
    let mut columns: Vec<Vec<NoteChar>> = Vec::new();
    for &c in chars {
        match columns.last_mut() {
            Some(last) if last.len() < even => last.push(c),
            Some(last) if is_closing(c.0) && last.len() < room => last.push(c),
            // 挂不下：把上一个字连同标点推到新列（推出）
            Some(last) if is_closing(c.0) && last.len() > 1 => {
                let prev = last.pop().unwrap_or(c);
                columns.push(vec![prev, c]);
            }
            _ => columns.push(vec![c]),
        }
    }
    columns
}

/// 排眉批或脚注。`area` 是可排的纵向范围（已扣除呼吸留白，版框坐标），`font` 是正文字号。
pub(crate) fn place_margin(
    notes: &[MarginNote],
    area: (f32, f32),
    style: &NoteStyle,
    font: f32,
    trace: &mut Vec<NoteTrace>,
) -> Vec<(usize, Item)> {
    let s = style.size * font;
    let pitch = LINE_PITCH * s;
    let room = ((area.1 - area.0 + EPS) / s).floor().max(1.0) as usize;
    let cap = room.min(MAX_PER_COLUMN);
    // 所有短列的顶端齐平：把容量那一段在可用区里居中
    let top = area.0 + ((area.1 - area.0) - cap as f32 * s).max(0.0) / 2.0;
    // 每页每半叶已用到的最左 x
    let mut used: BTreeMap<(usize, i64), f32> = BTreeMap::new();
    let mut out = Vec::new();
    for (index, note) in notes.iter().enumerate() {
        let n = note.chars.len();
        if n == 0 {
            continue;
        }
        let (lo, hi) = note.bounds;
        let mut columns = split(&note.chars, cap, room);
        if columns.len() > 1 && width_of(columns.len(), pitch, s) > hi - lo {
            columns = split(&note.chars, room, room);
        }
        let width = width_of(columns.len(), pitch, s);
        let tallest = columns.iter().map(Vec::len).max().unwrap_or(0);
        let top = if tallest > cap { area.0 } else { top };
        let key = (note.page, (lo * 16.0).round() as i64);
        let mut right = note.center - s / 2.0;
        if let Some(&edge) = used.get(&key) {
            right = right.max(edge + (pitch - s).max(0.3 * s));
        }
        right = right.min(hi - width).max(lo);
        let mut ch = 0;
        for (j, column) in columns.iter().enumerate() {
            for (i, c) in column.iter().enumerate() {
                let origin = pt(right + j as f32 * pitch, top + i as f32 * s);
                trace.push(NoteTrace {
                    at: note.page,
                    rect: cell(origin, s),
                    note: index,
                    ch,
                });
                ch += 1;
                let mut items = Vec::new();
                push_glyph(&mut items, c, origin, s, style.color);
                out.extend(items.into_iter().map(|it| (note.page, it)));
            }
        }
        used.insert(key, right + width);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<NoteChar> {
        s.chars().map(|c| (c, None)).collect()
    }

    fn text(columns: &[Vec<NoteChar>]) -> Vec<String> {
        columns
            .iter()
            .map(|c| c.iter().map(|x| x.0).collect())
            .collect()
    }

    #[test]
    fn hidden_is_the_default_and_all_turns_every_kind_on() {
        let d = NoteOptions::default();
        assert!(!d.side.show && !d.head.show && !d.foot.show);
        let a = NoteOptions::all();
        assert!(a.side.show && a.head.show && a.foot.show);
        assert_eq!(a.side.color, Color::Vermilion);
        assert_eq!(a.head.color, Color::Vermilion);
        assert_eq!(a.foot.color, Color::Ink);
        let only_foot = a.show(false, false, true);
        assert!(!only_foot.side.show && !only_foot.head.show && only_foot.foot.show);
        assert_eq!(a.with_rooms(-1.0, 2.0).head_room, 0.0);
    }

    #[test]
    fn split_balances_short_columns() {
        assert_eq!(
            text(&split(&chars("一二三四五六七八"), 5, 6)),
            ["一二三四", "五六七八"]
        );
        assert_eq!(text(&split(&chars("一二三四五"), 5, 6)), ["一二三四五"]);
        assert_eq!(
            text(&split(&chars("一二三四五六七"), 3, 3)),
            ["一二三", "四五六", "七"]
        );
    }

    #[test]
    fn split_never_starts_a_column_with_closing_punct() {
        // 有余地：挂在上一列末
        assert_eq!(
            text(&split(&chars("一二三四五六︒"), 3, 4)),
            ["一二三", "四五六︒"]
        );
        // 没余地：连同前一字推到新列
        assert_eq!(
            text(&split(&chars("一二三四五六︒"), 3, 3)),
            ["一二三", "四五", "六︒"]
        );
    }

    #[test]
    fn fit_prefers_the_anchor_then_moves_down_then_up() {
        assert_eq!(fit(&[], 1.0, 2.0, 8.0), Some(2.0));
        // 起点被占：下移到占用区之后（留缝）
        let y = fit(&[(1.5, 2.5)], 1.0, 2.0, 8.0).unwrap();
        assert!((y - 2.6).abs() < 1e-4);
        // 下面放不下：上提到列底刚好放下
        let y = fit(&[], 2.0, 7.0, 8.0).unwrap();
        assert!((y - 6.0).abs() < 1e-4);
        // 整列都放不下
        assert_eq!(fit(&[], 9.0, 0.0, 8.0), None);
    }

    #[test]
    fn side_notes_flow_to_the_next_gutter_when_too_long() {
        let style = NoteOptions::all().side;
        let mut occ = BTreeMap::new();
        let notes = [SideNote {
            col: 0,
            y: 0.0,
            chars: chars("一二三四五六七八九十甲乙"),
        }];
        let out = place_side(&notes, &mut occ, &style, -0.1, 4.0, &mut Vec::new());
        let glyphs: Vec<(usize, &Glyph)> = out
            .iter()
            .filter_map(|(c, i)| match i {
                Item::Glyph(g) => Some((*c, g)),
                _ => None,
            })
            .collect();
        assert_eq!(glyphs.len(), 12, "不丢字");
        // 4em / 0.45em = 8 字一列
        assert_eq!(glyphs.iter().filter(|(c, _)| *c == 0).count(), 8);
        assert!(
            glyphs
                .iter()
                .all(|(_, g)| g.origin.y + g.size <= 4.0 + 1e-4)
        );
    }

    #[test]
    fn margin_notes_keep_inside_their_area_and_half() {
        let style = NoteOptions::all().head;
        let notes = [
            MarginNote {
                page: 0,
                center: 95.0,
                bounds: (0.0, 100.0),
                chars: chars("一二三四五六七八九十"),
            },
            MarginNote {
                page: 0,
                center: 95.0,
                bounds: (0.0, 100.0),
                chars: chars("甲乙"),
            },
        ];
        let out = place_margin(&notes, (-30.0, -4.0), &style, 10.0, &mut Vec::new());
        for (_, item) in &out {
            if let Item::Glyph(g) = item {
                assert!(g.origin.y >= -30.0 - 1e-4 && g.origin.y + g.size <= -4.0 + 1e-4);
                assert!(g.origin.x >= -1e-4 && g.origin.x + g.size <= 100.0 + 1e-4);
            }
        }
        assert_eq!(out.len(), 12);
    }
}
