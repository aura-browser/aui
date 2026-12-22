//! AuraUI rendering engine: constraint layout, painting and interaction for
//! validated AuraUI widget trees on top of egui. Independent of any browser
//! engine or scripting runtime via the [`AuiHost`] trait.

pub mod fonts;
pub mod host;
pub mod icons;
pub mod layout;
pub mod motifs;
pub mod page;
pub mod theme;

pub use aura_aui::theme::{RegionStyle, UiStyle};
pub use host::{AuiHost, HostImage, NullHost, RenderImage};
pub use layout::{
    font_family, font_family_for, layout_page, Constraints, ImageInfo, LayoutNode, LayoutTree,
};
pub use motifs::{
    paint_archive_frame, paint_glass_rim, paint_paper_grain, paint_rounded_gradient,
    paint_soft_glow, paint_watermark,
};
pub use page::{
    build_page_cache, draw_page, find_widgets, keyboard_scroll, mask_rounded_corners,
    mask_rounded_corners_solid, paint_linear_gradient, paint_soft_shadow, reveal_widget, PageCache,
    PageState,
};
pub use theme::{ChromeTheme, LayoutTheme};
