//! 印章覆盖层：把侧车里的印章定义落到 [`DocumentLayout`] 对应叶上。
//!
//! 印章**不进源文本**，只以 [`StampSpec`] 传入（侧车 JSON 的解析在 `guji-svg`，
//! 引擎保持零依赖）。两种锚点：
//!
//! - **纸面锚点**：相对版框宽高的比例位置，正文增删不会让它动。
//! - **语义锚点**：绑定 `{锚:名}` 的落点再偏移，落款挪页时印章跟着走；
//!   引用了不存在的锚点会返回 [`OverlayError::MissingAnchor`]。
//!
//! 坐标约定与版框一致：原点在版框外缘右上角，x 向左增长。纸面锚点与
//! [`Stamp::center`] 都以印章**中心**为准。

use crate::BookSpec;
use crate::display_list::{Color, Item, Point, Stamp, StampBlend};
use crate::layout::DocumentLayout;

/// 印章锚点。
#[derive(Debug, Clone, PartialEq)]
pub enum StampAnchor {
    /// 第 `page` 页（**从 1 起**，与侧车 JSON 一致）、相对版框宽高的比例。
    Page { page: u32, x: f32, y: f32 },
    /// 绑定源文本 `{锚:名}`，偏移单位为正文 em（x 向左为正）。
    Semantic {
        name: String,
        dx_em: f32,
        dy_em: f32,
    },
}

/// 一枚印章的排版参数（侧车 `overlays[]` 对应的引擎形态，不含 JSON）。
#[derive(Debug, Clone, PartialEq)]
pub struct StampSpec {
    pub id: String,
    /// 相对侧车目录的素材路径，由渲染器解析
    pub asset: String,
    /// 宽、高（正文 em）
    pub width_em: f32,
    pub height_em: f32,
    /// 顺时针倾角（度）
    pub rotation_deg: f32,
    pub opacity: f32,
    pub color: Color,
    pub blend: StampBlend,
    pub z: i32,
    pub anchor: StampAnchor,
    /// 在哪些预设里出现；空 = 全部预设
    pub visible_in: Vec<String>,
}

/// 落印失败。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayError {
    /// 语义锚点在源文本里不存在
    MissingAnchor { stamp_id: String, anchor: String },
    /// 纸面锚点的页码超出已排页数
    PageOutOfRange {
        stamp_id: String,
        page: u32,
        pages: usize,
    },
}

impl std::fmt::Display for OverlayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OverlayError::MissingAnchor { stamp_id, anchor } => {
                write!(f, "印章 `{stamp_id}` 引用了不存在的锚点 `{anchor}`")
            }
            OverlayError::PageOutOfRange {
                stamp_id,
                page,
                pages,
            } => write!(
                f,
                "印章 `{stamp_id}` 落在第 {page} 页，但全书只有 {pages} 页"
            ),
        }
    }
}

impl std::error::Error for OverlayError {}

impl BookSpec {
    /// 把印章落到 `layout` 对应叶的显示列表末尾（按 `z` 升序）。
    ///
    /// `preset` 为 `Some("annotated")` 时只放 `visible_in` 含该名（或 `visible_in` 为空）的章；
    /// `None` 时全部落下（测试用）。
    pub fn place_overlays(
        &self,
        layout: &mut DocumentLayout,
        stamps: &[StampSpec],
        preset: Option<&str>,
    ) -> Result<(), OverlayError> {
        let font = self.grid.font_size;
        let (page_w, page_h) = self.page_size();
        let pages = layout.pages.len();

        let mut placed: Vec<(usize, i32, Stamp)> = Vec::new();
        for spec in stamps {
            if let Some(preset) = preset
                && !spec.visible_in.is_empty()
                && !spec.visible_in.iter().any(|p| p == preset)
            {
                continue;
            }
            let (page_idx, center) = match &spec.anchor {
                StampAnchor::Page { page, x, y } => {
                    if *page == 0 || *page as usize > pages {
                        return Err(OverlayError::PageOutOfRange {
                            stamp_id: spec.id.clone(),
                            page: *page,
                            pages,
                        });
                    }
                    let idx = (*page as usize) - 1;
                    (
                        idx,
                        Point {
                            x: *x * page_w,
                            y: *y * page_h,
                        },
                    )
                }
                StampAnchor::Semantic { name, dx_em, dy_em } => {
                    let spot =
                        layout
                            .anchors
                            .iter()
                            .find(|a| a.name == *name)
                            .ok_or_else(|| OverlayError::MissingAnchor {
                                stamp_id: spec.id.clone(),
                                anchor: name.clone(),
                            })?;
                    (
                        spot.page,
                        Point {
                            x: spot.at.x + *dx_em * font,
                            y: spot.at.y + *dy_em * font,
                        },
                    )
                }
            };
            placed.push((
                page_idx,
                spec.z,
                Stamp {
                    id: spec.id.clone(),
                    center,
                    width: spec.width_em * font,
                    height: spec.height_em * font,
                    rotation_deg: spec.rotation_deg,
                    opacity: spec.opacity,
                    color: spec.color,
                    blend: spec.blend,
                    asset: spec.asset.clone(),
                    z: spec.z,
                },
            ));
        }
        placed.sort_by_key(|(page, z, _)| (*page, *z));
        for (page_idx, _, stamp) in placed {
            layout.pages[page_idx].items.push(Item::Stamp(stamp));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutOptions;
    use crate::punct::PunctMode;
    use crate::source::parse;
    use crate::{BanxinSpec, PageSpec};

    fn book() -> BookSpec {
        BookSpec::new(PageSpec::new(4, 4, 10.0).with_column_pitch(12.0))
            .spread(BanxinSpec::new(16.0, "經"))
    }

    fn page_stamp(id: &str, page: u32, x: f32, y: f32) -> StampSpec {
        StampSpec {
            id: id.to_owned(),
            asset: format!("stamps/{id}.svg"),
            width_em: 2.0,
            height_em: 2.0,
            rotation_deg: 0.0,
            opacity: 0.9,
            color: Color::Vermilion,
            blend: StampBlend::Multiply,
            z: 10,
            anchor: StampAnchor::Page { page, x, y },
            visible_in: vec!["annotated".to_owned()],
        }
    }

    fn semantic_stamp(id: &str, name: &str) -> StampSpec {
        StampSpec {
            id: id.to_owned(),
            asset: format!("stamps/{id}.svg"),
            width_em: 1.6,
            height_em: 1.6,
            rotation_deg: -1.5,
            opacity: 0.9,
            color: Color::Vermilion,
            blend: StampBlend::Multiply,
            z: 11,
            anchor: StampAnchor::Semantic {
                name: name.to_owned(),
                dx_em: -1.0,
                dy_em: 1.5,
            },
            visible_in: vec!["annotated".to_owned()],
        }
    }

    #[test]
    fn page_anchor_lands_on_the_right_leaf_at_frame_ratio() {
        let book = book();
        let mut layout = book.place_document(
            &parse("天地玄黃").unwrap(),
            &LayoutOptions::new(PunctMode::None),
        );
        let (w, h) = book.page_size();
        book.place_overlays(
            &mut layout,
            &[page_stamp("yinshou", 1, 0.06, 0.04)],
            Some("annotated"),
        )
        .unwrap();
        let stamps: Vec<_> = layout.pages[0].stamps().collect();
        assert_eq!(stamps.len(), 1);
        assert_eq!(stamps[0].id, "yinshou");
        assert!((stamps[0].center.x - 0.06 * w).abs() < 1e-3);
        assert!((stamps[0].center.y - 0.04 * h).abs() < 1e-3);
        assert!((stamps[0].width - 20.0).abs() < 1e-3);
    }

    #[test]
    fn semantic_anchor_follows_the_named_spot() {
        let book = book();
        let mut layout = book.place_document(
            &parse("天地\n\n> 書{锚:落款}").unwrap(),
            &LayoutOptions::new(PunctMode::None).with_colophon_indent(1),
        );
        let (page, at) = {
            let spot = layout.anchors.iter().find(|a| a.name == "落款").unwrap();
            (spot.page, spot.at)
        };
        book.place_overlays(&mut layout, &[semantic_stamp("luokuan", "落款")], None)
            .unwrap();
        let stamp = layout.pages[page].stamps().next().unwrap();
        assert!((stamp.center.x - (at.x - 10.0)).abs() < 1e-3);
        assert!((stamp.center.y - (at.y + 15.0)).abs() < 1e-3);
    }

    #[test]
    fn missing_semantic_anchor_is_an_error() {
        let book = book();
        let mut layout = book.place_document(
            &parse("天地").unwrap(),
            &LayoutOptions::new(PunctMode::None),
        );
        let err = book
            .place_overlays(&mut layout, &[semantic_stamp("luokuan", "落款")], None)
            .unwrap_err();
        assert_eq!(
            err,
            OverlayError::MissingAnchor {
                stamp_id: "luokuan".to_owned(),
                anchor: "落款".to_owned(),
            }
        );
    }

    #[test]
    fn preset_filter_hides_stamps_not_in_visible_in() {
        let book = book();
        let mut layout = book.place_document(
            &parse("天地").unwrap(),
            &LayoutOptions::new(PunctMode::None),
        );
        let mut stamp = page_stamp("yajiao", 1, 0.9, 0.9);
        stamp.visible_in = vec!["annotated".to_owned(), "baiwen".to_owned()];
        book.place_overlays(&mut layout, &[stamp.clone()], Some("modern"))
            .unwrap();
        assert_eq!(layout.pages[0].stamps().count(), 0);
        book.place_overlays(&mut layout, &[stamp], Some("baiwen"))
            .unwrap();
        assert_eq!(layout.pages[0].stamps().count(), 1);
    }

    #[test]
    fn stamps_sort_by_z_and_stay_on_their_page() {
        let book = book();
        // 两叶：每叶 2 半叶 × 4 列 × 4 行 = 32 格，写满 40 字 → 2 页
        let src = "天".repeat(40);
        let mut layout = book.place_document(
            &parse(&src).unwrap(),
            &LayoutOptions::new(PunctMode::None).run_on(),
        );
        assert!(layout.pages.len() >= 2);
        let mut a = page_stamp("a", 1, 0.1, 0.1);
        a.z = 20;
        let mut b = page_stamp("b", 1, 0.2, 0.2);
        b.z = 5;
        let mut c = page_stamp("c", 2, 0.5, 0.5);
        c.z = 10;
        c.visible_in.clear();
        book.place_overlays(&mut layout, &[a, b, c], None).unwrap();
        let p0: Vec<_> = layout.pages[0].stamps().map(|s| s.id.as_str()).collect();
        let p1: Vec<_> = layout.pages[1].stamps().map(|s| s.id.as_str()).collect();
        assert_eq!(p0, vec!["b", "a"]);
        assert_eq!(p1, vec!["c"]);
    }

    #[test]
    fn page_out_of_range_errors() {
        let book = book();
        let mut layout =
            book.place_document(&parse("天").unwrap(), &LayoutOptions::new(PunctMode::None));
        let err = book
            .place_overlays(&mut layout, &[page_stamp("x", 9, 0.5, 0.5)], None)
            .unwrap_err();
        assert!(matches!(err, OverlayError::PageOutOfRange { page: 9, .. }));
    }
}
