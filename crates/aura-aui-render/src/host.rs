//! Decoupling contract between the AuraUI renderer and its host.
//!
//! The renderer never talks to a browser engine directly. A host (the Aura
//! browser shell, a test harness, another embedder) implements [`AuiHost`]
//! to provide images, receive widget callbacks and resolve link clicks.

use crate::layout::ImageInfo;
use aura_aui::widget::CallbackArg;
use std::sync::Arc;

/// Decoded RGBA8 pixels owned by the host.
#[derive(Debug)]
pub struct RenderImage {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes in row-major RGBA order.
    pub rgba: Arc<[u8]>,
}

/// State of an image referenced by an `Image` widget.
#[derive(Clone, Debug)]
pub enum HostImage {
    Loading,
    Loaded(Arc<RenderImage>),
    Failed(String),
}

/// Services the renderer requires from its embedder.
pub trait AuiHost {
    /// Resolve an `Image.src` to a stable cache key and (when already
    /// available) its natural dimensions. Called during layout.
    fn lookup_image(&mut self, src: &str) -> ImageInfo;

    /// Look up decoded pixels by the key returned from `lookup_image`.
    /// Called while painting.
    fn image_state(&mut self, key: &str) -> HostImage;

    /// Invoke the callback bound to `(widget id, property name)` on the
    /// latest rendered page. Returns false when no such callback exists.
    fn invoke_callback(
        &mut self,
        widget_id: u64,
        prop: &str,
        args: &[CallbackArg],
        gesture: bool,
    ) -> bool;

    /// The user clicked a `Link` widget. Returns true when the host handled
    /// the navigation request.
    fn activate_link(&mut self, href: &str, new_tab: bool) -> bool;
}

/// A do-nothing host, useful for layout-only tests and previews.
pub struct NullHost;

impl AuiHost for NullHost {
    fn lookup_image(&mut self, _src: &str) -> ImageInfo {
        ImageInfo {
            key: String::new(),
            width: None,
            height: None,
        }
    }
    fn image_state(&mut self, _key: &str) -> HostImage {
        HostImage::Failed("no image host".into())
    }
    fn invoke_callback(
        &mut self,
        _widget_id: u64,
        _prop: &str,
        _args: &[CallbackArg],
        _gesture: bool,
    ) -> bool {
        false
    }
    fn activate_link(&mut self, _href: &str, _new_tab: bool) -> bool {
        false
    }
}
