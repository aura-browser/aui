//! Shared color tokens and design-language selectors. The same palettes
//! drive the browser chrome (egui) and are injected into every page as the
//! Lua global `theme`, so AuraUI pages and native chrome feel like one
//! surface in light and dark modes.
//!
//! Two independent axes shape the look:
//! - [`UiStyle`]: **Vintage** (the default archive look: aged paper, ink,
//!   vermilion and brass; inspired by mid-century retro-futurist archives),
//!   **Material** (Google / Android, Material 3) or **Glass** (Apple-like
//!   liquid glass).
//! - [`RegionStyle`]: the regional aesthetic — **Classic** (Aura's original
//!   sage & paper), **Chinese** (新中式: rice paper, cinnabar, jade & gilt),
//!   **Japanese** (和モダン: washi, indigo, sakura & mist) or **British**
//!   (racing green, parchment, brass & oxblood).
//!
//! Region palettes are complete, self-contained colour sets; the style axis
//! then tunes surfaces and accents (Material's tonal elevation vs Glass's
//! luminous airy tint). The renderer combines these tokens with the style's
//! shape/elevation/glass system for the final visual language.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiStyle {
    /// Vintage archive — aged paper, ink-green, vermilion seals and brass
    /// rules with Cormorant / Cinzel typography and engraved motifs.
    Vintage,
    /// Material 3 — Google / Android: tonal surfaces, pill controls, flat depth.
    Material,
    /// Liquid Glass — Apple-like translucent panels, specular rims, soft depth.
    Glass,
}

impl Default for UiStyle {
    fn default() -> Self {
        UiStyle::Vintage
    }
}

impl UiStyle {
    pub const ALL: [UiStyle; 3] = [UiStyle::Vintage, UiStyle::Material, UiStyle::Glass];

    pub fn parse(name: &str) -> Self {
        match name {
            "glass" => UiStyle::Glass,
            "material" => UiStyle::Material,
            _ => UiStyle::Vintage,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            UiStyle::Vintage => "vintage",
            UiStyle::Material => "material",
            UiStyle::Glass => "glass",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UiStyle::Vintage => "Vintage 1999",
            UiStyle::Material => "Material 3",
            UiStyle::Glass => "Liquid Glass",
        }
    }

    pub fn is_vintage(self) -> bool {
        self == UiStyle::Vintage
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionStyle {
    /// Aura's neutral sage-on-paper identity.
    Classic,
    /// 新中式 — rice paper, cinnabar seals, jade and gilded brass.
    Chinese,
    /// 和モダン — washi, indigo, sakura and misty light.
    Japanese,
    /// 英伦 — racing green, parchment, brass and oxblood.
    British,
}

impl Default for RegionStyle {
    fn default() -> Self {
        RegionStyle::Japanese
    }
}

impl RegionStyle {
    pub const ALL: [RegionStyle; 4] = [
        RegionStyle::Classic,
        RegionStyle::Chinese,
        RegionStyle::Japanese,
        RegionStyle::British,
    ];

    pub fn parse(name: &str) -> Self {
        match name {
            "classic" => RegionStyle::Classic,
            "chinese" => RegionStyle::Chinese,
            "british" => RegionStyle::British,
            _ => RegionStyle::Japanese,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            RegionStyle::Classic => "classic",
            RegionStyle::Chinese => "chinese",
            RegionStyle::Japanese => "japanese",
            RegionStyle::British => "british",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RegionStyle::Classic => "Classic",
            RegionStyle::Chinese => "新中式",
            RegionStyle::Japanese => "和風",
            RegionStyle::British => "British",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeTokens {
    pub bg: String,
    pub surface: String,
    pub surface2: String,
    pub text: String,
    pub muted: String,
    pub border: String,
    pub accent: String,
    pub accent_soft: String,
    pub accent_ink: String,
    pub warm: String,
    pub danger: String,
    pub on_accent: String,
    pub sky: String,
}

fn parse_rgb(hex: &str) -> [f32; 3] {
    let h = hex.trim_start_matches('#');
    if h.len() < 6 {
        return [0.5, 0.5, 0.5];
    }
    let channel = |a: usize, b: usize| {
        u8::from_str_radix(&h[a..b], 16)
            .map(|v| v as f32 / 255.0)
            .unwrap_or(0.5)
    };
    [channel(0, 2), channel(2, 4), channel(4, 6)]
}

fn to_hex(rgb: [f32; 3]) -> String {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", c(rgb[0]), c(rgb[1]), c(rgb[2]))
}

/// Linear blend between two `#RRGGBB` colours.
pub fn mix_hex(a: &str, b: &str, t: f32) -> String {
    let t = t.clamp(0.0, 1.0);
    let a = parse_rgb(a);
    let b = parse_rgb(b);
    to_hex([
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ])
}

impl ThemeTokens {
    /// Classic light palette (sage and warm paper).
    pub fn light() -> Self {
        Self::region_base(false, RegionStyle::Classic)
    }

    /// Classic dark palette.
    pub fn dark() -> Self {
        Self::region_base(true, RegionStyle::Classic)
    }

    pub fn for_name(name: &str) -> Self {
        match name {
            "dark" => Self::dark(),
            _ => Self::light(),
        }
    }

    /// Palette for a light/dark mode, design language and regional aesthetic.
    pub fn for_style(theme: &str, style: UiStyle, region: RegionStyle) -> Self {
        let dark = theme == "dark";
        if style == UiStyle::Vintage {
            return Self::vintage(dark);
        }
        let base = Self::region_base(dark, region);
        match style {
            UiStyle::Vintage => Self::vintage(dark),
            UiStyle::Material => base.material_tuned(dark),
            UiStyle::Glass => base.glass_tuned(dark),
        }
    }

    /// The default Asian-inspired archive palette: aged ivory paper, ink
    /// green, vermilion wax-seal red, antique brass and a breath of verdigris.
    pub fn vintage(dark: bool) -> Self {
        if !dark {
            ThemeTokens {
                bg: "#EFE4CC".into(),
                surface: "#F7EFDC".into(),
                surface2: "#E4D5B7".into(),
                text: "#20261F".into(),
                muted: "#6E6049".into(),
                border: "#B9A37D".into(),
                accent: "#A43A28".into(),
                accent_soft: "#EBD2BF".into(),
                accent_ink: "#6B1F16".into(),
                warm: "#AD8647".into(),
                danger: "#A62C21".into(),
                on_accent: "#FBF4E4".into(),
                sky: "#C7D6CE".into(),
            }
        } else {
            ThemeTokens {
                bg: "#111917".into(),
                surface: "#172320".into(),
                surface2: "#1E2D28".into(),
                text: "#EFE4CC".into(),
                muted: "#AC9D80".into(),
                border: "#3B473E".into(),
                accent: "#D15E43".into(),
                accent_soft: "#36241F".into(),
                accent_ink: "#F2C6A6".into(),
                warm: "#CBA35E".into(),
                danger: "#E06A4F".into(),
                on_accent: "#1B0E0A".into(),
                sky: "#25413C".into(),
            }
        }
    }

    fn region_base(dark: bool, region: RegionStyle) -> Self {
        if !dark {
            match region {
                RegionStyle::Classic => ThemeTokens {
                    bg: "#FAF8F3".into(),
                    surface: "#FFFFFF".into(),
                    surface2: "#F3F1EA".into(),
                    text: "#1C2A24".into(),
                    muted: "#66766E".into(),
                    border: "#E3DFD3".into(),
                    accent: "#2F6F5B".into(),
                    accent_soft: "#E2F0E8".into(),
                    accent_ink: "#1D4B3C".into(),
                    warm: "#E7A47A".into(),
                    danger: "#BE4E38".into(),
                    on_accent: "#FFFFFF".into(),
                    sky: "#DCEAF0".into(),
                },
                RegionStyle::Chinese => ThemeTokens {
                    bg: "#F5EEE0".into(),
                    surface: "#FDF9F0".into(),
                    surface2: "#EBE0CC".into(),
                    text: "#2B231D".into(),
                    muted: "#7E6F5F".into(),
                    border: "#DCCBB1".into(),
                    accent: "#B23B2A".into(),
                    accent_soft: "#F3DDD5".into(),
                    accent_ink: "#7C2418".into(),
                    warm: "#B98B45".into(),
                    danger: "#9E2B20".into(),
                    on_accent: "#FFF9F1".into(),
                    sky: "#D8E4DC".into(),
                },
                RegionStyle::Japanese => ThemeTokens {
                    bg: "#FDF6F8".into(),
                    surface: "#FFFDFD".into(),
                    surface2: "#F9ECF1".into(),
                    text: "#372730".into(),
                    muted: "#7E6574".into(),
                    border: "#EDD8E0".into(),
                    accent: "#B95677".into(),
                    accent_soft: "#FBE4EC".into(),
                    accent_ink: "#832848".into(),
                    warm: "#E7A3A8".into(),
                    danger: "#B8475D".into(),
                    on_accent: "#FFF9FB".into(),
                    sky: "#EEE7F6".into(),
                },
                RegionStyle::British => ThemeTokens {
                    bg: "#F1EADC".into(),
                    surface: "#FBF7EE".into(),
                    surface2: "#E9DFCB".into(),
                    text: "#23271F".into(),
                    muted: "#6D6A5B".into(),
                    border: "#D3C5AA".into(),
                    accent: "#1F4A3A".into(),
                    accent_soft: "#DCE8DF".into(),
                    accent_ink: "#17382C".into(),
                    warm: "#A5823F".into(),
                    danger: "#8C2F35".into(),
                    on_accent: "#FCF8EE".into(),
                    sky: "#D9E1E8".into(),
                },
            }
        } else {
            match region {
                RegionStyle::Classic => ThemeTokens {
                    bg: "#101713".into(),
                    surface: "#17211C".into(),
                    surface2: "#1E2B24".into(),
                    text: "#ECF3EE".into(),
                    muted: "#93A79C".into(),
                    border: "#2A3A32".into(),
                    accent: "#7FC9AB".into(),
                    accent_soft: "#1D3329".into(),
                    accent_ink: "#D8F3E6".into(),
                    warm: "#E9B68C".into(),
                    danger: "#F08A72".into(),
                    on_accent: "#0D1F17".into(),
                    sky: "#22404B".into(),
                },
                RegionStyle::Chinese => ThemeTokens {
                    bg: "#14110E".into(),
                    surface: "#1E1915".into(),
                    surface2: "#2A221C".into(),
                    text: "#F3E9DC".into(),
                    muted: "#B2A18E".into(),
                    border: "#403329".into(),
                    accent: "#E06A50".into(),
                    accent_soft: "#3B211A".into(),
                    accent_ink: "#FFD9C8".into(),
                    warm: "#D6B06B".into(),
                    danger: "#F07E68".into(),
                    on_accent: "#2A0F09".into(),
                    sky: "#25362F".into(),
                },
                RegionStyle::Japanese => ThemeTokens {
                    bg: "#19141B".into(),
                    surface: "#221B25".into(),
                    surface2: "#2C2430".into(),
                    text: "#F7EEF3".into(),
                    muted: "#B7A3B1".into(),
                    border: "#443647".into(),
                    accent: "#F0A6BE".into(),
                    accent_soft: "#3A2633".into(),
                    accent_ink: "#FFDDE8".into(),
                    warm: "#E6B6BE".into(),
                    danger: "#EF8FA2".into(),
                    on_accent: "#2E1220".into(),
                    sky: "#342F49".into(),
                },
                RegionStyle::British => ThemeTokens {
                    bg: "#111513".into(),
                    surface: "#1A201D".into(),
                    surface2: "#252D28".into(),
                    text: "#EFE8DA".into(),
                    muted: "#A6A08F".into(),
                    border: "#3A433B".into(),
                    accent: "#82B8A0".into(),
                    accent_soft: "#1E3229".into(),
                    accent_ink: "#DDF0E5".into(),
                    warm: "#CDA85D".into(),
                    danger: "#D77E82".into(),
                    on_accent: "#0E1F18".into(),
                    sky: "#253540".into(),
                },
            }
        }
    }

    /// Material 3 tuning: subtly accent-tinted tonal surfaces and crisper
    /// outlines. Dark surfaces get the characteristic elevated tonal tint.
    fn material_tuned(&self, dark: bool) -> Self {
        let white = "#FFFFFF";
        if !dark {
            ThemeTokens {
                bg: mix_hex(&self.bg, &self.accent, 0.028),
                surface: mix_hex(&self.surface, &self.accent, 0.008),
                surface2: mix_hex(&self.surface2, &self.accent, 0.05),
                text: self.text.clone(),
                muted: self.muted.clone(),
                border: mix_hex(&self.border, &self.accent, 0.07),
                accent: self.accent.clone(),
                accent_soft: mix_hex(&self.accent_soft, &self.accent, 0.04),
                accent_ink: self.accent_ink.clone(),
                warm: self.warm.clone(),
                danger: self.danger.clone(),
                on_accent: self.on_accent.clone(),
                sky: mix_hex(&self.sky, &self.accent, 0.08),
            }
        } else {
            ThemeTokens {
                bg: mix_hex(&self.bg, &self.accent, 0.045),
                surface: mix_hex(&self.surface, &self.accent, 0.11),
                surface2: mix_hex(&self.surface2, &self.accent, 0.16),
                text: self.text.clone(),
                muted: self.muted.clone(),
                border: mix_hex(&self.border, &self.accent, 0.13),
                accent: mix_hex(&self.accent, white, 0.04),
                accent_soft: mix_hex(&self.accent_soft, &self.accent, 0.12),
                accent_ink: self.accent_ink.clone(),
                warm: self.warm.clone(),
                danger: self.danger.clone(),
                on_accent: self.on_accent.clone(),
                sky: mix_hex(&self.sky, &self.accent, 0.10),
            }
        }
    }

    /// Liquid Glass tuning: brighter, airier light surfaces with luminous
    /// accents; richer jewel-toned dark surfaces.
    fn glass_tuned(&self, dark: bool) -> Self {
        let white = "#FFFFFF";
        if !dark {
            ThemeTokens {
                bg: mix_hex(&self.bg, &self.accent_soft, 0.30),
                surface: mix_hex(&self.surface, &self.accent_soft, 0.22),
                surface2: mix_hex(&self.surface2, &self.accent_soft, 0.40),
                text: self.text.clone(),
                muted: self.muted.clone(),
                border: mix_hex(&self.border, white, 0.42),
                accent: self.accent.clone(),
                accent_soft: mix_hex(&self.accent_soft, white, 0.16),
                accent_ink: self.accent_ink.clone(),
                warm: mix_hex(&self.warm, white, 0.10),
                danger: self.danger.clone(),
                on_accent: self.on_accent.clone(),
                sky: mix_hex(&self.sky, &self.accent, 0.06),
            }
        } else {
            ThemeTokens {
                bg: mix_hex(&self.bg, &self.accent, 0.07),
                surface: mix_hex(&self.surface, &self.accent, 0.085),
                surface2: mix_hex(&self.surface2, &self.accent, 0.13),
                text: self.text.clone(),
                muted: self.muted.clone(),
                border: mix_hex(&self.border, white, 0.16),
                accent: mix_hex(&self.accent, white, 0.08),
                accent_soft: mix_hex(&self.accent_soft, &self.accent, 0.12),
                accent_ink: mix_hex(&self.accent_ink, white, 0.05),
                warm: mix_hex(&self.warm, white, 0.06),
                danger: self.danger.clone(),
                on_accent: self.on_accent.clone(),
                sky: mix_hex(&self.sky, &self.accent, 0.08),
            }
        }
    }

    /// `(Lua key, hex value)` pairs; the Lua keys are camelCase.
    pub fn pairs(&self) -> [(&'static str, &str); 13] {
        [
            ("bg", &self.bg),
            ("surface", &self.surface),
            ("surface2", &self.surface2),
            ("text", &self.text),
            ("muted", &self.muted),
            ("border", &self.border),
            ("accent", &self.accent),
            ("accentSoft", &self.accent_soft),
            ("accentInk", &self.accent_ink),
            ("warm", &self.warm),
            ("danger", &self.danger),
            ("onAccent", &self.on_accent),
            ("sky", &self.sky),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_palettes_are_distinct_and_well_formed() {
        for dark in ["light", "dark"] {
            let mut seen = Vec::new();
            for region in RegionStyle::ALL {
                for style in UiStyle::ALL {
                    let t = ThemeTokens::for_style(dark, style, region);
                    for (_, hex) in t.pairs() {
                        assert_eq!(hex.len(), 7, "bad hex {hex}");
                        assert!(hex.starts_with('#'), "bad hex {hex}");
                        assert!(hex[1..].chars().all(|c| c.is_ascii_hexdigit()));
                    }
                    if style != UiStyle::Vintage {
                        seen.push((t.bg, t.accent, t.text));
                    }
                }
            }
            // Each of the eight Material/Glass × region combinations on a
            // given mode must produce a distinct palette.
            for i in 0..seen.len() {
                for j in (i + 1)..seen.len() {
                    assert_ne!(seen[i], seen[j], "palettes {i} and {j} collided");
                }
            }
            // Vintage has a dedicated archive palette, independent of region,
            // and it must not collide with any regional palette.
            let vintage = ThemeTokens::for_style(dark, UiStyle::Vintage, RegionStyle::Japanese);
            assert_eq!(
                (
                    vintage.bg.clone(),
                    vintage.accent.clone(),
                    vintage.text.clone()
                ),
                (
                    ThemeTokens::for_style(dark, UiStyle::Vintage, RegionStyle::Classic).bg,
                    ThemeTokens::vintage(dark == "dark").accent,
                    ThemeTokens::vintage(dark == "dark").text,
                )
            );
            assert!(!seen.contains(&(
                vintage.bg.clone(),
                vintage.accent.clone(),
                vintage.text.clone()
            )));
        }
    }

    #[test]
    fn style_names_round_trip() {
        for style in UiStyle::ALL {
            assert_eq!(UiStyle::parse(style.as_str()), style);
        }
        for region in RegionStyle::ALL {
            assert_eq!(RegionStyle::parse(region.as_str()), region);
        }
        assert_eq!(UiStyle::parse("nonsense"), UiStyle::Vintage);
        assert_eq!(RegionStyle::parse("nonsense"), RegionStyle::Japanese);
        assert_eq!(UiStyle::default(), UiStyle::Vintage);
        assert_eq!(RegionStyle::default(), RegionStyle::Japanese);
        assert!(UiStyle::Vintage.is_vintage());
        assert!(!UiStyle::Material.is_vintage());
    }
}
