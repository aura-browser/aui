//! Color themes for the native shell and for AuraUI pages. Both are derived
//! from the same `ThemeTokens` so built-in pages, websites and chrome share
//! a palette in light and dark mode, while [`UiStyle`] (Vintage / Material /
//! Glass) and [`RegionStyle`] (Classic / Chinese / Japanese / British) drive
//! the shape, depth, materials and ornament system.

use aura_aui::theme::{RegionStyle, UiStyle};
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

/// Replace the alpha channel while keeping the *unmultiplied* RGB color.
/// `Color32` stores premultiplied RGBA, so we must unpremultiply first —
/// otherwise translucent colors passed through here get darker.
pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Blend two colors (including alpha) in unpremultiplied space.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let a = a.to_srgba_unmultiplied();
    let b = b.to_srgba_unmultiplied();
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a[0], b[0]),
        lerp(a[1], b[1]),
        lerp(a[2], b[2]),
        lerp(a[3], b[3]),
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
    pub style: UiStyle,
    pub region: RegionStyle,
    pub dark: bool,
}

impl LayoutTheme {
    pub fn new(t: &ThemeTokens, dark: bool) -> Self {
        Self::new_styled(t, dark, UiStyle::Material, RegionStyle::Classic)
    }

    pub fn new_styled(t: &ThemeTokens, dark: bool, style: UiStyle, region: RegionStyle) -> Self {
        let (code_bg, code_fg) = match (dark, style) {
            (_, UiStyle::Vintage) => (
                Color32::from_rgb(0x14, 0x1E, 0x1B),
                Color32::from_rgb(0xEC, 0xDF, 0xC4),
            ),
            (true, UiStyle::Material) => (
                Color32::from_rgb(11, 17, 15),
                Color32::from_rgb(0xDC, 0xEF, 0xE4),
            ),
            (true, UiStyle::Glass) => (
                Color32::from_rgb(8, 12, 18),
                Color32::from_rgb(0xDC, 0xEF, 0xE4),
            ),
            (false, UiStyle::Material) => (
                Color32::from_rgb(27, 33, 31),
                Color32::from_rgb(0xDC, 0xEF, 0xE4),
            ),
            (false, UiStyle::Glass) => (
                Color32::from_rgb(25, 30, 42),
                Color32::from_rgb(0xDC, 0xEF, 0xE4),
            ),
        };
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
            code_bg,
            code_fg,
            style,
            region,
            dark,
        }
    }
}

/// Full shell palette (canvas, sidebar, cards, overlays) plus the style and
/// region selectors and derived material colors.
#[derive(Clone, Debug)]
pub struct ChromeTheme {
    pub dark: bool,
    pub style: UiStyle,
    pub region: RegionStyle,
    pub layout: LayoutTheme,
    pub canvas: Color32,
    pub canvas_top: Color32,
    pub canvas_bottom: Color32,
    pub sidebar_top: Color32,
    pub sidebar_bottom: Color32,
    pub tab_active: Color32,
    pub tab_hover: Color32,
    /// Translucent (Glass) or tonal (Material) fill for floating chrome.
    pub glass: Color32,
    pub shadow: Color32,
    /// Specular rim color for glass edges and Material tonal outlines.
    pub highlight: Color32,
    /// Ambient colour fields used by the canvas painter and ornaments.
    pub glow_a: Color32,
    pub glow_b: Color32,
    pub glow_c: Color32,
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
        Self::new_styled(tokens, dark, UiStyle::Material, RegionStyle::Classic)
    }

    pub fn new_styled(
        tokens: &ThemeTokens,
        dark: bool,
        style: UiStyle,
        region: RegionStyle,
    ) -> Self {
        let layout = LayoutTheme::new_styled(tokens, dark, style, region);
        let white = Color32::from_rgb(255, 255, 255);
        let (
            canvas,
            canvas_top,
            canvas_bottom,
            sidebar_top,
            sidebar_bottom,
            tab_active,
            tab_hover,
            glass,
            shadow,
            highlight,
        ) = match style {
            UiStyle::Vintage => {
                if !dark {
                    // Aged archive desk: a deep ink-green canvas holding
                    // parchment pages, brass rules and a vermilion seal.
                    let canvas = Color32::from_rgb(0x16, 0x23, 0x1F);
                    let canvas_top = mix(canvas, layout.sky, 0.24);
                    let canvas_bottom = mix(canvas, Color32::from_rgb(0x0B, 0x13, 0x11), 0.45);
                    let sb_top = mix(layout.surface, layout.surface2, 0.55);
                    let sb_bottom = mix(layout.surface2, layout.border, 0.18);
                    let tab_active = layout.accent_soft;
                    let tab_hover = Color32::from_rgba_unmultiplied(0x8C, 0x55, 0x2F, 16);
                    let glass = layout.surface;
                    (
                        canvas,
                        canvas_top,
                        canvas_bottom,
                        sb_top,
                        sb_bottom,
                        tab_active,
                        tab_hover,
                        glass,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 104),
                        Color32::from_rgb(0xD8, 0xC3, 0x94),
                    )
                } else {
                    let canvas = Color32::from_rgb(0x08, 0x10, 0x0F);
                    let canvas_top = mix(canvas, layout.sky, 0.30);
                    let canvas_bottom = Color32::from_rgb(0x05, 0x0A, 0x09);
                    let sb_top = layout.surface;
                    let sb_bottom = mix(layout.bg, layout.surface2, 0.35);
                    let tab_active = mix(layout.surface2, layout.sky, 0.28);
                    let tab_hover = Color32::from_rgba_unmultiplied(255, 255, 255, 16);
                    let glass = layout.surface;
                    (
                        canvas,
                        canvas_top,
                        canvas_bottom,
                        sb_top,
                        sb_bottom,
                        tab_active,
                        tab_hover,
                        glass,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 140),
                        Color32::from_rgb(0xCE, 0xB4, 0x7E),
                    )
                }
            }
            UiStyle::Material => {
                let canvas = layout.bg;
                let canvas_top = mix(layout.bg, layout.surface, if dark { 0.12 } else { 0.35 });
                let canvas_bottom = mix(layout.bg, layout.surface2, if dark { 0.18 } else { 0.25 });
                let sb_top = if dark {
                    mix(layout.surface, layout.accent, 0.045)
                } else {
                    mix(layout.surface, layout.accent, 0.035)
                };
                let sb_bottom = if dark {
                    mix(layout.surface2, layout.accent, 0.04)
                } else {
                    mix(layout.surface2, layout.accent, 0.03)
                };
                let tab_active = layout.accent_soft;
                let tab_hover = if dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 22)
                } else {
                    Color32::from_rgba_unmultiplied(
                        layout.accent.r(),
                        layout.accent.g(),
                        layout.accent.b(),
                        18,
                    )
                };
                (
                    canvas,
                    canvas_top,
                    canvas_bottom,
                    sb_top,
                    sb_bottom,
                    tab_active,
                    tab_hover,
                    layout.surface,
                    Color32::from_rgba_unmultiplied(0, 0, 0, if dark { 72 } else { 18 }),
                    mix(layout.border, white, if dark { 0.10 } else { 0.25 }),
                )
            }
            UiStyle::Glass => {
                let canvas = layout.bg;
                let canvas_top = mix(layout.bg, layout.sky, if dark { 0.45 } else { 0.58 });
                let canvas_bottom = mix(
                    layout.bg,
                    layout.accent_soft,
                    if dark { 0.50 } else { 0.62 },
                );
                let sb_top = with_alpha(
                    mix(
                        layout.surface,
                        layout.accent_soft,
                        if dark { 0.42 } else { 0.62 },
                    ),
                    if dark { 190 } else { 168 },
                );
                let sb_bottom = with_alpha(
                    mix(
                        layout.surface,
                        mix(layout.accent_soft, layout.sky, 0.45),
                        if dark { 0.42 } else { 0.52 },
                    ),
                    if dark { 176 } else { 148 },
                );
                let tab_active = with_alpha(
                    mix(
                        layout.surface,
                        layout.accent_soft,
                        if dark { 0.55 } else { 0.60 },
                    ),
                    if dark { 234 } else { 234 },
                );
                let tab_hover =
                    Color32::from_rgba_unmultiplied(255, 255, 255, if dark { 30 } else { 96 });
                let glass = with_alpha(
                    mix(
                        layout.surface,
                        layout.accent_soft,
                        if dark { 0.28 } else { 0.38 },
                    ),
                    if dark { 192 } else { 196 },
                );
                (
                    canvas,
                    canvas_top,
                    canvas_bottom,
                    sb_top,
                    sb_bottom,
                    tab_active,
                    tab_hover,
                    glass,
                    Color32::from_rgba_unmultiplied(0, 0, 0, if dark { 120 } else { 44 }),
                    Color32::from_rgba_unmultiplied(255, 255, 255, if dark { 70 } else { 150 }),
                )
            }
        };
        ChromeTheme {
            dark,
            style,
            region,
            canvas,
            canvas_top,
            canvas_bottom,
            sidebar_top,
            sidebar_bottom,
            tab_active,
            tab_hover,
            glass,
            shadow,
            highlight,
            glow_a: if style == UiStyle::Vintage {
                layout.warm
            } else {
                layout.accent
            },
            glow_b: if style == UiStyle::Glass {
                mix(layout.warm, layout.danger, 0.12)
            } else if style == UiStyle::Vintage {
                layout.danger
            } else {
                layout.warm
            },
            glow_c: if style == UiStyle::Glass {
                mix(layout.sky, layout.accent, 0.55)
            } else if style == UiStyle::Vintage {
                mix(layout.sky, Color32::from_rgb(0x3C, 0x6C, 0x66), 0.55)
            } else {
                layout.sky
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

    pub fn is_glass(&self) -> bool {
        self.style == UiStyle::Glass
    }

    pub fn is_material(&self) -> bool {
        self.style == UiStyle::Material
    }

    pub fn is_vintage(&self) -> bool {
        self.style == UiStyle::Vintage
    }

    /// Rounded-corner radius for cards and large panels, combining the
    /// widget's base radius with the design language and regional cut.
    pub fn card_radius(&self, base: f32) -> f32 {
        if self.style == UiStyle::Vintage {
            // Crisp archival cards: gentle corners rather than pills.
            return (base * 0.22 + 2.0).clamp(2.0, 10.0);
        }
        let style_delta = match self.style {
            UiStyle::Vintage => 0.0,
            UiStyle::Material => 3.0,
            UiStyle::Glass => 8.0,
        };
        let region_delta = match self.region {
            RegionStyle::Classic => 0.0,
            RegionStyle::Chinese => -2.0,
            RegionStyle::Japanese => 1.0,
            RegionStyle::British => -3.0,
        };
        (base + style_delta + region_delta).clamp(4.0, 34.0)
    }

    /// Arbitrary alpha applied to an already translucent chrome fill.
    pub fn tint(&self, color: Color32, alpha: u8) -> Color32 {
        with_alpha(color, alpha)
    }
}
