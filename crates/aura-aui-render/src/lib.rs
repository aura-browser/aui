//! AuraUI rendering engine: constraint layout, painting and interaction for
//! validated AuraUI widget trees on top of egui. Independent of any browser
//! engine or scripting runtime via the [`AuiHost`] trait.

pub mod fonts;
pub mod host;
pub mod icons;
pub mod layout;
pub mod page;
pub mod theme;

pub use host::{AuiHost, HostImage, NullHost, RenderImage};
pub use layout::{font_family, layout_page, Constraints, ImageInfo, LayoutNode, LayoutTree};
pub use page::{
    build_page_cache, draw_page, keyboard_scroll, mask_rounded_corners, mask_rounded_corners_solid,
    paint_linear_gradient, paint_soft_shadow, PageCache, PageState,
};
pub use theme::{ChromeTheme, LayoutTheme};
