//! Shared metadata about the AuraUI widget vocabulary.
//!
//! The code generator uses the primary-property table to implement
//! positional arguments (`Button("Save", onTap: ...)` → `label = "Save"`).
//! The runtime re-validates every property against its full schema.

/// `(widget, primary positional property)`.
pub const WIDGETS: &[(&str, Option<&str>)] = &[
    ("Page", Some("title")),
    ("Column", None),
    ("Row", None),
    ("Stack", None),
    ("Positioned", None),
    ("Center", None),
    ("SizedBox", None),
    ("Expanded", None),
    ("Spacer", None),
    ("Card", None),
    ("Scroll", None),
    ("Wrap", None),
    ("Text", Some("text")),
    ("Code", Some("text")),
    ("Icon", Some("name")),
    ("Image", Some("src")),
    ("Button", Some("label")),
    ("IconButton", Some("icon")),
    ("Link", Some("text")),
    ("TextField", None),
    ("Checkbox", Some("label")),
    ("Switch", None),
    ("Divider", None),
    ("Spinner", None),
    ("ProgressBar", None),
    ("Badge", Some("text")),
    ("Chip", Some("text")),
];

pub fn is_known_widget(tag: &str) -> bool {
    WIDGETS.iter().any(|(name, _)| *name == tag)
}

/// `None` when the widget is unknown; `Some(None)` when it has no positional
/// property; `Some(Some(prop))` otherwise.
pub fn primary_prop(tag: &str) -> Option<Option<&'static str>> {
    WIDGETS
        .iter()
        .find(|(name, _)| *name == tag)
        .map(|(_, p)| *p)
}

/// Widgets that never accept children.
pub fn is_leaf(tag: &str) -> bool {
    matches!(
        tag,
        "Text"
            | "Code"
            | "Icon"
            | "Image"
            | "Button"
            | "IconButton"
            | "Link"
            | "TextField"
            | "Checkbox"
            | "Switch"
            | "Divider"
            | "Spacer"
            | "Spinner"
            | "ProgressBar"
            | "Badge"
            | "Chip"
    )
}
