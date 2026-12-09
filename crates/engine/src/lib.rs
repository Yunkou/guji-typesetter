//! 古籍竖排布局引擎。
//!
//! 引擎只产出 [`DisplayList`]：已经定位好的字形与路径，坐标单位是版心内的
//! 排版点（pt）。它不认识任何渲染器，NSH Canvas 与 SVG/PDF 写出器各自消费
//! 同一份列表。

pub mod display_list;
pub mod grid;

pub use display_list::{DisplayList, Glyph, Item, Point, Rect, Stroke};
pub use grid::{PageSpec, VerticalGrid};
