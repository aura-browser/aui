//! Shared color tokens. The same palettes drive the browser chrome (egui)
//! and are injected into every page as the Lua global `theme`, so AuraUI
//! pages and native chrome feel like one surface in light and dark modes.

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

impl ThemeTokens {
    pub fn light() -> Self {
        ThemeTokens {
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
        }
    }

    pub fn dark() -> Self {
        ThemeTokens {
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
        }
    }

    pub fn for_name(name: &str) -> Self {
        match name {
            "dark" => Self::dark(),
            _ => Self::light(),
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
