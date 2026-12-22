//! Color themes for the native shell and for AuraUI pages. Both are derived
//! from the same `ThemeTokens` so built-in pages, websites and chrome share
//! a palette in light and dark mode.

use aura_aui::widget::Color as AuiColor;
use aura_aui::ThemeTokens;
use egui::Color32;

pub fn c32(c: AuiColor) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

pub fn hex(s: &str) -> Color32 {
    AuiColor::parse_hex(s)
        .map(c32)
        .unwrap_or(Color32::from_rgb(128, 128, 128))
}

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

/// Parsed colors used by the AuraUI layout/paint engine.
#[derive(Clone, Debug)]
pub struct LayoutTheme {
    pub bg: Color32,
    pub surface: Color32,
    pub surface2: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub accent_ink: Color32,
    pub warm: Color32,
    pub danger: Color32,
    pub on_accent: Color32,
    pub sky: Color32,
    pub code_bg: Color32,
    pub code_fg: Color32,
}

impl LayoutTheme {
    pub fn new(t: &ThemeTokens, dark: bool) -> Self {
        let _ = dark;
        LayoutTheme {
            bg: hex(&t.bg),
            surface: hex(&t.surface),
            surface2: hex(&t.surface2),
            text: hex(&t.text),
            muted: hex(&t.muted),
            border: hex(&t.border),
            accent: hex(&t.accent),
            accent_soft: hex(&t.accent_soft),
            accent_ink: hex(&t.accent_ink),
            warm: hex(&t.warm),
            danger: hex(&t.danger),
            on_accent: hex(&t.on_accent),
            sky: hex(&t.sky),
            code_bg: if dark {
                Color32::from_rgb(8, 13, 11)
            } else {
                Color32::from_rgb(21, 35, 29)
            },
            code_fg: Color32::from_rgb(0xDC, 0xEF, 0xE4),
        }
    }
}

/// Full shell palette (canvas, sidebar, cards, overlays).
#[derive(Clone, Debug)]
pub struct ChromeTheme {
    pub dark: bool,
    pub layout: LayoutTheme,
    pub canvas: Color32,
    pub sidebar_top: Color32,
    pub sidebar_bottom: Color32,
    pub tab_active: Color32,
    pub tab_hover: Color32,
    pub glass: Color32,
    pub shadow: Color32,
    pub bg: Color32,
    pub surface: Color32,
    pub surface2: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub accent_ink: Color32,
    pub warm: Color32,
    pub danger: Color32,
    pub on_accent: Color32,
    pub sky: Color32,
}

impl ChromeTheme {
    pub fn new(tokens: &ThemeTokens, dark: bool) -> Self {
        let layout = LayoutTheme::new(tokens, dark);
        let (canvas, sidebar_top, sidebar_bottom, tab_active, tab_hover, glass) = if dark {
            (
                Color32::from_rgb(0x0B, 0x11, 0x0E),
                Color32::from_rgb(0x17, 0x21, 0x1B),
                Color32::from_rgb(0x10, 0x18, 0x13),
                Color32::from_rgb(0x23, 0x32, 0x2A),
                Color32::from_rgba_unmultiplied(255, 255, 255, 12),
                Color32::from_rgba_unmultiplied(0x17, 0x21, 0x1C, 235),
            )
        } else {
            (
                Color32::from_rgb(0xE9, 0xE6, 0xDD),
                Color32::from_rgb(0xF2, 0xF0, 0xE8),
                Color32::from_rgb(0xE7, 0xEB, 0xE2),
                Color32::from_rgb(0xFB, 0xFA, 0xF6),
                Color32::from_rgba_unmultiplied(255, 255, 255, 120),
                Color32::from_rgba_unmultiplied(0xFC, 0xFB, 0xF7, 240),
            )
        };
        ChromeTheme {
            dark,
            canvas,
            sidebar_top,
            sidebar_bottom,
            tab_active,
            tab_hover,
            glass,
            shadow: if dark {
                Color32::from_rgba_unmultiplied(0, 0, 0, 90)
            } else {
                Color32::from_rgba_unmultiplied(40, 52, 44, 38)
            },
            bg: layout.bg,
            surface: layout.surface,
            surface2: layout.surface2,
            text: layout.text,
            muted: layout.muted,
            border: layout.border,
            accent: layout.accent,
            accent_soft: layout.accent_soft,
            accent_ink: layout.accent_ink,
            warm: layout.warm,
            danger: layout.danger,
            on_accent: layout.on_accent,
            sky: layout.sky,
            layout,
        }
    }
}
