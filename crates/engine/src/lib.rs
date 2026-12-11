//! 誊录（Tenglu）排版引擎。
//!
//! 引擎只产出显示列表，不依赖任何渲染器。

pub mod display_list;
pub mod grid;
pub mod punct;

pub use display_list::{DisplayList, Glyph, Item, Mark, Point, Rect, Stroke};
pub use grid::{PageSpec, VerticalGrid};
pub use punct::{Class, PunctMode};
