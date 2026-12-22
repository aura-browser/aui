//! The AuraUI widget tree: a plain, validated data model shared between the
//! Lua runtime, the browser engine and the egui renderer.
//!
//! Lua pages never hand pixels or Rust closures to the browser. They build
//! nodes through `__aui_node(tag, props, children)`; the runtime validates
//! every tag, property name, type and range, registers function properties as
//! sandboxed callbacks, and produces the `WidgetNode` tree below.

use std::collections::BTreeMap;
use std::fmt;

/// Hard limits for a single rendered tree. These bound memory and the cost
/// of layout/paint regardless of what a page script does.
pub const MAX_NODES: u32 = 5_000;
pub const MAX_DEPTH: usize = 48;
pub const MAX_TEXT_BYTES: usize = 700_000;
pub const MAX_CHILDREN_PER_NODE: usize = 2_000;

/// Supported icon names (drawn as strokes by the renderer; no icon font, no
/// image downloads, no external assets).
pub const ICONS: &[&str] = &[
    "arrow-left",
    "arrow-right",
    "arrow-up-right",
    "reload",
    "x",
    "plus",
    "minus",
    "search",
    "home",
    "star",
    "star-filled",
    "bookmark",
    "clock",
    "settings",
    "sidebar",
    "globe",
    "lock",
    "info",
    "alert",
    "check",
    "chevron-left",
    "chevron-right",
    "chevron-down",
    "chevron-up",
    "book",
    "leaf",
    "sparkles",
    "sun",
    "moon",
    "trash",
    "copy",
    "external",
    "folder",
    "compass",
    "layers",
    "edit",
    "more",
    "shield",
    "code",
    "terminal",
    "image",
    "play",
    "pause",
    "rotate",
    "eye-off",
    "keyboard",
];

pub fn is_icon(name: &str) -> bool {
    ICONS.contains(&name)
}

/// RGBA color, 8 bits per channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color { r, g, b, a: 255 }
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color { r, g, b, a }
    }
    pub fn with_alpha(mut self, a: u8) -> Self {
        self.a = a;
        self
    }
    /// Parse `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA` (case-insensitive).
    pub fn parse_hex(s: &str) -> Option<Self> {
        let h = s.strip_prefix('#')?;
        if !h.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let bytes = h.as_bytes();
        let byte = |i: usize| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok();
        match h.len() {
            3 => {
                let x = |i: usize| {
                    let v = u8::from_str_radix(&h[i..i + 1], 16).ok()?;
                    Some(v * 17)
                };
                Some(Color::rgb(x(0)?, x(1)?, x(2)?))
            }
            4 => {
                let x = |i: usize| {
                    let v = u8::from_str_radix(&h[i..i + 1], 16).ok()?;
                    Some(v * 17)
                };
                Some(Color::rgba(x(0)?, x(1)?, x(2)?, x(3)?))
            }
            6 => Some(Color::rgb(byte(0)?, byte(1)?, byte(2)?)),
            8 => Some(Color::rgba(byte(0)?, byte(1)?, byte(2)?, byte(3)?)),
            _ => {
                let _ = bytes;
                None
            }
        }
    }
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// Width/height specification: automatic (content/intrinsic), fill the
/// available space, or an explicit pixel/point size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Auto,
    Fill,
    Px(f32),
}

/// Identifier for a callback registered by the latest successful render.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CallbackRef(pub u64);

/// Argument passed from a native interaction (click, typing, toggle) to a
/// host callback. Defined here so the renderer and the logic runtime share
/// the contract without depending on each other.
#[derive(Clone, Debug)]
pub enum CallbackArg {
    None,
    Bool(bool),
    Str(String),
}

/// A validated property value. Enums are stored as interned `&'static str`
/// from the schema, weights as numbers, shadows as `none|soft|strong`.
#[derive(Clone, Debug, PartialEq)]
pub enum PropValue {
    Str(String),
    Num(f64),
    Bool(bool),
    Color(Color),
    Length(Length),
    Callback(CallbackRef),
    Colors(Vec<Color>),
}

impl PropValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            PropValue::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_num(&self) -> Option<f64> {
        match self {
            PropValue::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            PropValue::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_color(&self) -> Option<Color> {
        match self {
            PropValue::Color(c) => Some(*c),
            _ => None,
        }
    }
    pub fn as_length(&self) -> Option<Length> {
        match self {
            PropValue::Length(l) => Some(*l),
            _ => None,
        }
    }
    pub fn as_callback(&self) -> Option<CallbackRef> {
        match self {
            PropValue::Callback(c) => Some(*c),
            _ => None,
        }
    }
}

/// One validated widget node.
#[derive(Clone, Debug)]
pub struct WidgetNode {
    /// Stable-ish identity derived from the path, tag and optional `key`.
    pub id: u64,
    pub tag: String,
    pub key: Option<String>,
    pub props: BTreeMap<String, PropValue>,
    pub children: Vec<WidgetNode>,
}

impl WidgetNode {
    pub fn prop(&self, name: &str) -> Option<&PropValue> {
        self.props.get(name)
    }
    pub fn str_prop(&self, name: &str) -> Option<&str> {
        self.prop(name).and_then(PropValue::as_str)
    }
    pub fn num_prop(&self, name: &str) -> Option<f64> {
        self.prop(name).and_then(PropValue::as_num)
    }
    pub fn bool_prop(&self, name: &str, default: bool) -> bool {
        self.prop(name)
            .and_then(PropValue::as_bool)
            .unwrap_or(default)
    }
    pub fn color_prop(&self, name: &str) -> Option<Color> {
        self.prop(name).and_then(PropValue::as_color)
    }
    pub fn length_prop(&self, name: &str) -> Length {
        self.prop(name)
            .and_then(PropValue::as_length)
            .unwrap_or(Length::Auto)
    }
    pub fn callback(&self, name: &str) -> Option<CallbackRef> {
        self.prop(name).and_then(PropValue::as_callback)
    }
    pub fn colors_prop(&self, name: &str) -> Option<&[Color]> {
        match self.prop(name) {
            Some(PropValue::Colors(c)) => Some(c),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Property schema
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub enum PropKind {
    Str(usize),
    Num(f64, f64),
    Int(i64, i64),
    Bool,
    Color,
    Length,
    Callback,
    Enum(&'static [&'static str]),
    Weight,
    Shadow,
    Gradient,
    IconName,
}

const ALIGN_START_CENTER: &[&str] = &["start", "center"];
const ALIGN_COLUMN: &[&str] = &["start", "center", "end", "stretch"];
const JUSTIFY: &[&str] = &[
    "start",
    "center",
    "end",
    "spaceBetween",
    "spaceAround",
    "spaceEvenly",
];
const STACK_ALIGN: &[&str] = &[
    "topStart",
    "topCenter",
    "topEnd",
    "centerStart",
    "center",
    "centerEnd",
    "bottomStart",
    "bottomCenter",
    "bottomEnd",
];
const VARIANTS: &[&str] = &["primary", "secondary", "outline", "ghost", "soft", "danger"];
const SIZES: &[&str] = &["sm", "md", "lg"];
const TEXT_ALIGN: &[&str] = &["start", "center", "end"];
const FAMILIES: &[&str] = &["sans", "serif", "mono"];
const FITS: &[&str] = &["cover", "contain", "fill"];
const TARGETS: &[&str] = &["self", "new"];

/// Look up `(kind, required)` for a property of a known widget. `key` is
/// accepted on every widget.
pub fn prop_def(tag: &str, prop: &str) -> Option<(PropKind, bool)> {
    use PropKind::*;
    if prop == "key" {
        return Some((Str(128), false));
    }
    Some(match (tag, prop) {
        ("Page", "title") => (Str(300), false),
        ("Page", "background") => (Color, false),
        ("Page", "gradient") => (Gradient, false),
        ("Page", "padding") => (Num(0.0, 400.0), false),
        ("Page", "gap") => (Num(0.0, 200.0), false),
        ("Page", "maxWidth") => (Num(240.0, 3000.0), false),
        ("Page", "scroll") => (Bool, false),
        ("Page", "align") => (Enum(ALIGN_START_CENTER), false),

        ("Column", "gap") => (Num(0.0, 400.0), false),
        ("Column", "padding") => (Num(0.0, 400.0), false),
        ("Column", "width") | ("Column", "height") => (Length, false),
        ("Column", "align") => (Enum(ALIGN_COLUMN), false),
        ("Column", "justify") => (Enum(JUSTIFY), false),

        ("Row", "gap") => (Num(0.0, 400.0), false),
        ("Row", "padding") => (Num(0.0, 400.0), false),
        ("Row", "width") | ("Row", "height") => (Length, false),
        ("Row", "align") => (Enum(ALIGN_COLUMN), false),
        ("Row", "justify") => (Enum(JUSTIFY), false),

        ("Stack", "width") | ("Stack", "height") => (Length, false),
        ("Stack", "padding") => (Num(0.0, 400.0), false),
        ("Stack", "align") => (Enum(STACK_ALIGN), false),
        ("Stack", "clip") => (Bool, false),

        ("Positioned", "left")
        | ("Positioned", "top")
        | ("Positioned", "right")
        | ("Positioned", "bottom") => (Num(-100_000.0, 100_000.0), false),
        ("Positioned", "width") | ("Positioned", "height") => (Length, false),

        ("Center", "width") | ("Center", "height") => (Length, false),

        ("SizedBox", "width") | ("SizedBox", "height") => (Length, false),

        ("Expanded", "flex") => (Num(0.0, 1000.0), false),
        ("Spacer", "flex") => (Num(0.0, 1000.0), false),

        ("Card", "padding") => (Num(0.0, 400.0), false),
        ("Card", "gap") => (Num(0.0, 400.0), false),
        ("Card", "width") | ("Card", "height") => (Length, false),
        ("Card", "background") => (Color, false),
        ("Card", "gradient") => (Gradient, false),
        ("Card", "border") => (Color, false),
        ("Card", "borderWidth") => (Num(0.0, 32.0), false),
        ("Card", "radius") => (Num(0.0, 400.0), false),
        ("Card", "shadow") => (Shadow, false),
        ("Card", "align") => (Enum(ALIGN_COLUMN), false),
        ("Card", "justify") => (Enum(JUSTIFY), false),
        ("Card", "clip") => (Bool, false),

        ("Scroll", "gap") => (Num(0.0, 400.0), false),
        ("Scroll", "padding") => (Num(0.0, 400.0), false),
        ("Scroll", "width") | ("Scroll", "height") => (Length, false),

        ("Wrap", "gap") => (Num(0.0, 400.0), false),
        ("Wrap", "runGap") => (Num(0.0, 400.0), false),
        ("Wrap", "width") | ("Wrap", "height") => (Length, false),
        ("Wrap", "align") => (Enum(ALIGN_START_CENTER), false),

        ("Text", "text") => (Str(500_000), true),
        ("Text", "size") => (Num(4.0, 400.0), false),
        ("Text", "weight") => (Weight, false),
        ("Text", "color") => (Color, false),
        ("Text", "align") => (Enum(TEXT_ALIGN), false),
        ("Text", "lineHeight") => (Num(0.8, 3.0), false),
        ("Text", "maxLines") => (Int(1, 500), false),
        ("Text", "italic") => (Bool, false),
        ("Text", "family") => (Enum(FAMILIES), false),
        ("Text", "letterSpacing") => (Num(-5.0, 40.0), false),

        ("Code", "text") => (Str(500_000), true),
        ("Code", "size") => (Num(8.0, 48.0), false),
        ("Code", "background") => (Color, false),
        ("Code", "color") => (Color, false),
        ("Code", "radius") => (Num(0.0, 100.0), false),
        ("Code", "padding") => (Num(0.0, 100.0), false),

        ("Icon", "name") => (IconName, true),
        ("Icon", "size") => (Num(8.0, 400.0), false),
        ("Icon", "color") => (Color, false),

        ("Image", "src") => (Str(4096), true),
        ("Image", "width") | ("Image", "height") => (Length, false),
        ("Image", "fit") => (Enum(FITS), false),
        ("Image", "radius") => (Num(0.0, 400.0), false),
        ("Image", "alt") => (Str(300), false),

        ("Button", "label") => (Str(300), false),
        ("Button", "icon") => (IconName, false),
        ("Button", "variant") => (Enum(VARIANTS), false),
        ("Button", "size") => (Enum(SIZES), false),
        ("Button", "width") => (Length, false),
        ("Button", "disabled") => (Bool, false),
        ("Button", "onTap") => (Callback, false),

        ("IconButton", "icon") => (IconName, true),
        ("IconButton", "variant") => (Enum(VARIANTS), false),
        ("IconButton", "size") => (Enum(SIZES), false),
        ("IconButton", "tooltip") => (Str(200), false),
        ("IconButton", "disabled") => (Bool, false),
        ("IconButton", "selected") => (Bool, false),
        ("IconButton", "onTap") => (Callback, false),

        ("Link", "text") => (Str(500), true),
        ("Link", "href") => (Str(4096), true),
        ("Link", "target") => (Enum(TARGETS), false),
        ("Link", "size") => (Num(10.0, 60.0), false),
        ("Link", "weight") => (Weight, false),
        ("Link", "color") => (Color, false),

        ("TextField", "value") => (Str(20_000), false),
        ("TextField", "placeholder") => (Str(300), false),
        ("TextField", "onChange") => (Callback, false),
        ("TextField", "onSubmit") => (Callback, false),
        ("TextField", "width") => (Length, false),
        ("TextField", "icon") => (IconName, false),
        ("TextField", "secure") => (Bool, false),
        ("TextField", "disabled") => (Bool, false),
        ("TextField", "size") => (Num(11.0, 36.0), false),
        ("TextField", "autofocus") => (Bool, false),

        ("Checkbox", "checked") => (Bool, false),
        ("Checkbox", "label") => (Str(300), false),
        ("Checkbox", "onChange") => (Callback, false),
        ("Checkbox", "disabled") => (Bool, false),

        ("Switch", "checked") => (Bool, false),
        ("Switch", "label") => (Str(300), false),
        ("Switch", "onChange") => (Callback, false),
        ("Switch", "disabled") => (Bool, false),

        ("Divider", "color") => (Color, false),
        ("Divider", "thickness") => (Num(0.5, 8.0), false),

        ("Spinner", "size") => (Num(8.0, 120.0), false),
        ("Spinner", "color") => (Color, false),

        ("ProgressBar", "value") => (Num(0.0, 1.0), false),
        ("ProgressBar", "color") => (Color, false),
        ("ProgressBar", "height") => (Num(2.0, 32.0), false),
        ("ProgressBar", "width") => (Length, false),

        ("Badge", "text") => (Str(200), true),
        ("Badge", "background") => (Color, false),
        ("Badge", "color") => (Color, false),
        ("Badge", "size") => (Num(9.0, 28.0), false),

        ("Chip", "text") => (Str(300), true),
        ("Chip", "icon") => (IconName, false),
        ("Chip", "active") => (Bool, false),
        ("Chip", "disabled") => (Bool, false),
        ("Chip", "onTap") => (Callback, false),

        _ => return None,
    })
}

/// Names of required properties for a widget, for missing-property errors.
pub fn required_props(tag: &str) -> &'static [&'static str] {
    match tag {
        "Text" => &["text"],
        "Code" => &["text"],
        "Icon" => &["name"],
        "Image" => &["src"],
        "IconButton" => &["icon"],
        "Link" => &["text", "href"],
        "Badge" => &["text"],
        "Chip" => &["text"],
        _ => &[],
    }
}

/// Is `tag` a meaningful container for children?
pub fn is_layout_container(tag: &str) -> bool {
    matches!(
        tag,
        "Page"
            | "Column"
            | "Row"
            | "Stack"
            | "Card"
            | "Scroll"
            | "Wrap"
            | "Center"
            | "SizedBox"
            | "Expanded"
            | "Positioned"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colors() {
        assert_eq!(Color::parse_hex("#fff"), Some(Color::rgb(255, 255, 255)));
        assert_eq!(
            Color::parse_hex("#2f6f5b"),
            Some(Color::rgb(0x2f, 0x6f, 0x5b))
        );
        assert_eq!(
            Color::parse_hex("#11223344"),
            Some(Color::rgba(0x11, 0x22, 0x33, 0x44))
        );
        assert_eq!(Color::parse_hex("red"), None);
        assert_eq!(Color::parse_hex("#12345"), None);
        assert_eq!(Color::rgb(1, 2, 3).to_hex(), "#010203");
    }

    #[test]
    fn schema_covers_icons_and_unknown_props() {
        assert!(is_icon("leaf"));
        assert!(!is_icon("definitely-not-an-icon"));
        assert!(prop_def("Text", "size").is_some());
        assert!(prop_def("Text", "colour").is_none());
        assert_eq!(prop_def("Text", "text").unwrap().1, true);
    }
}
