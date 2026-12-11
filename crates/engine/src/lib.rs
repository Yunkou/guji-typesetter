//! 誊录（Tenglu）排版引擎。
//!
//! 引擎只产出显示列表，不依赖任何渲染器。

pub mod book;
pub mod display_list;
pub mod grid;
pub mod layout;
pub mod notes;
pub mod overlays;
pub mod punct;
pub mod source;

pub use book::{
    BanxinSpec, BookSpec, FishtailStyle, FrameStyle, LeafLayout, RulingKind, RulingSpec,
    hanzi_numeral,
};
pub use display_list::{
    Color, DisplayList, Glyph, Item, Mark, Point, Polygon, Rect, Stamp, StampBlend, Stroke,
};
pub use grid::{PageSpec, VerticalGrid};
pub use layout::{AnchorSpot, DocumentLayout, GlyphSpot, LayoutOptions, NoteSpot, RevisionMode};
pub use notes::{NoteOptions, NoteStyle};
pub use overlays::{OverlayError, StampAnchor, StampSpec};
pub use punct::{Class, JudouStyle, PunctMode, PunctShape};
pub use source::{
    Block, BlockSpans, Document, DocumentSpans, Inline, InlineSpans, NoteKind, ParseError,
    RevisionView, Span, parse, parse_with_spans,
};
