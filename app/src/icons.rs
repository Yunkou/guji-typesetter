//! 誊录界面图标：`assets/icons/*.svg` 单色线稿，经 `tint_color` 随主题/状态上色。

use nsh_core::element::ImageAsset;
use nsh_core::prelude::*;

pub const LOGO: ImageAsset = asset!("icon/icon.png");

pub const UNDO: ImageAsset = asset!("icons/undo.svg");
pub const REDO: ImageAsset = asset!("icons/redo.svg");
pub const FIND: ImageAsset = asset!("icons/find.svg");
pub const HEADING: ImageAsset = asset!("icons/heading.svg");
pub const SUBHEADING: ImageAsset = asset!("icons/subheading.svg");
pub const COLOPHON: ImageAsset = asset!("icons/colophon.svg");
pub const JIAZHU: ImageAsset = asset!("icons/jiazhu.svg");
pub const REVISION: ImageAsset = asset!("icons/revision.svg");
pub const ADDITION: ImageAsset = asset!("icons/addition.svg");
pub const DELETION: ImageAsset = asset!("icons/deletion.svg");
pub const SIDE_NOTE: ImageAsset = asset!("icons/side_note.svg");
pub const HEAD_NOTE: ImageAsset = asset!("icons/head_note.svg");
pub const FOOT_NOTE: ImageAsset = asset!("icons/foot_note.svg");
pub const PROPER_NAME: ImageAsset = asset!("icons/proper_name.svg");
pub const BOOK_TITLE: ImageAsset = asset!("icons/book_title.svg");
pub const COMMENT: ImageAsset = asset!("icons/comment.svg");

pub const SEAL_TRAY: ImageAsset = asset!("icons/seal_tray.svg");
pub const EXPORT: ImageAsset = asset!("icons/export.svg");
pub const EXPORT_PDF: ImageAsset = asset!("icons/export_pdf.svg");
pub const SOURCE_MODE: ImageAsset = asset!("icons/source_mode.svg");
pub const RICH_MODE: ImageAsset = asset!("icons/rich_mode.svg");
pub const COLLAPSE: ImageAsset = asset!("icons/collapse.svg");
pub const EXPAND: ImageAsset = asset!("icons/expand.svg");
pub const LEAF_PREV: ImageAsset = asset!("icons/leaf_prev.svg");
pub const LEAF_NEXT: ImageAsset = asset!("icons/leaf_next.svg");
pub const DONE: ImageAsset = asset!("icons/done.svg");
pub const DESELECT: ImageAsset = asset!("icons/deselect.svg");
pub const PICK_SEAL: ImageAsset = asset!("icons/pick_seal.svg");
pub const ZOOM_IN: ImageAsset = asset!("icons/zoom_in.svg");
pub const ZOOM_OUT: ImageAsset = asset!("icons/zoom_out.svg");
pub const ROTATE_LEFT: ImageAsset = asset!("icons/rotate_left.svg");
pub const ROTATE_RIGHT: ImageAsset = asset!("icons/rotate_right.svg");
pub const REMOVE_SEAL: ImageAsset = asset!("icons/remove_seal.svg");
pub const PRESET_BLOCK: ImageAsset = asset!("icons/preset_block.svg");
pub const PRESET_ANNOTATE: ImageAsset = asset!("icons/preset_annotate.svg");
pub const PRESET_MODERN: ImageAsset = asset!("icons/preset_modern.svg");
pub const PRESET_PLAIN: ImageAsset = asset!("icons/preset_plain.svg");
pub const SAMPLE: ImageAsset = asset!("icons/sample.svg");
pub const FILE_NEW: ImageAsset = asset!("icons/file_new.svg");
pub const FILE_OPEN: ImageAsset = asset!("icons/file_open.svg");
pub const FILE_SAVE: ImageAsset = asset!("icons/file_save.svg");
pub const FILE_SAVE_AS: ImageAsset = asset!("icons/file_save_as.svg");
pub const HELP: ImageAsset = asset!("icons/help.svg");

/// 线宽统一的小图标；`tint` 决定墨色 / 朱色 / 淡墨。
pub fn ui_icon(src: ImageAsset, size: f32, tint: AdaptiveColor) -> impl IntoElement {
    image(src)
        .w(px(size))
        .h(px(size))
        .tint_color(tint)
        .flex_shrink_0()
}
