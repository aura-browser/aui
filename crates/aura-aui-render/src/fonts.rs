//! Bundled typography: Plus Jakarta Sans (five static weights) for UI and
//! body text, Instrument Serif for editorial display headings, Liberation
//! Serif for the British regional aesthetic, and the default Hack monospace
//! for code. A system CJK font is added as a fallback when available so
//! Chinese/Japanese/Korean text renders out of the box.

use egui::{self, FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

pub const SANS_400: &str = "aui-400";
pub const SANS_500: &str = "aui-500";
pub const SANS_600: &str = "aui-600";
pub const SANS_700: &str = "aui-700";
pub const SANS_800: &str = "aui-800";
pub const SERIF: &str = "aui-serif";
pub const SERIF_ITALIC: &str = "aui-serif-italic";
/// Liberation Serif — classical, academic serif used by the British region.
pub const SERIF_BRITISH: &str = "aui-serif-british";
pub const SERIF_BRITISH_BOLD: &str = "aui-serif-british-bold";
pub const SERIF_BRITISH_ITALIC: &str = "aui-serif-british-italic";
/// Cormorant Garamond — high-contrast display serif for the Vintage archive style.
pub const SERIF_VINTAGE: &str = "aui-vintage-serif";
pub const SERIF_VINTAGE_BOLD: &str = "aui-vintage-serif-bold";
pub const SERIF_VINTAGE_ITALIC: &str = "aui-vintage-serif-italic";
/// Cinzel — inscriptional capitals for archive labels, badges and buttons.
pub const CAPS: &str = "aui-caps";
pub const CAPS_BOLD: &str = "aui-caps-bold";
pub const MONO: &str = "aui-mono";

const FALLBACK_PATHS: &[&str] = &[
    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    "/System/Library/Fonts/PingFang.ttc",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "C:\\Windows\\Fonts\\msyh.ttc",
    "C:\\Windows\\Fonts\\simhei.ttf",
];

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let weights: [(&str, &'static [u8]); 5] = [
        (
            SANS_400,
            include_bytes!("../../../assets/fonts/PlusJakartaSans-Regular.ttf"),
        ),
        (
            SANS_500,
            include_bytes!("../../../assets/fonts/PlusJakartaSans-Medium.ttf"),
        ),
        (
            SANS_600,
            include_bytes!("../../../assets/fonts/PlusJakartaSans-SemiBold.ttf"),
        ),
        (
            SANS_700,
            include_bytes!("../../../assets/fonts/PlusJakartaSans-Bold.ttf"),
        ),
        (
            SANS_800,
            include_bytes!("../../../assets/fonts/PlusJakartaSans-ExtraBold.ttf"),
        ),
    ];
    for (name, bytes) in weights {
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
    }
    fonts.font_data.insert(
        SERIF.to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/InstrumentSerif-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        SERIF_ITALIC.to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/InstrumentSerif-Italic.ttf"
        ))),
    );
    fonts.font_data.insert(
        SERIF_VINTAGE.to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/CormorantGaramond-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        SERIF_VINTAGE_BOLD.to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/CormorantGaramond-Bold.ttf"
        ))),
    );
    fonts.font_data.insert(
        SERIF_VINTAGE_ITALIC.to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/CormorantGaramond-MediumItalic.ttf"
        ))),
    );
    fonts.font_data.insert(
        CAPS.to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/Cinzel-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        CAPS_BOLD.to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/Cinzel-Bold.ttf"
        ))),
    );
    fonts.font_data.insert(
        SERIF_BRITISH.to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/LiberationSerif-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        SERIF_BRITISH_BOLD.to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/LiberationSerif-Bold.ttf"
        ))),
    );
    fonts.font_data.insert(
        SERIF_BRITISH_ITALIC.to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/LiberationSerif-Italic.ttf"
        ))),
    );

    // Optional system CJK fallback.
    let mut cjk: Vec<String> = Vec::new();
    if let Ok(bytes) = std::env::var("AURA_CJK_FONT")
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .ok_or(())
    {
        let mut fd = FontData::from_owned(bytes);
        fd.index = 0;
        fonts.font_data.insert("aui-cjk".into(), Arc::new(fd));
        cjk.push("aui-cjk".into());
    } else {
        for path in FALLBACK_PATHS {
            if let Ok(bytes) = std::fs::read(path) {
                let mut fd = FontData::from_owned(bytes);
                fd.index = 0;
                fonts.font_data.insert("aui-cjk".into(), Arc::new(fd));
                cjk.push("aui-cjk".into());
                break;
            }
        }
    }

    let mut fallbacks: Vec<String> = cjk;
    fallbacks.push("NotoEmoji-Regular".into());
    fallbacks.push("emoji-icon-font".into());

    let chain = |primary: &[&str]| -> Vec<String> {
        let mut v: Vec<String> = primary.iter().map(|s| s.to_string()).collect();
        v.extend(fallbacks.iter().cloned());
        v
    };

    for name in [SANS_400, SANS_500, SANS_600, SANS_700, SANS_800] {
        fonts
            .families
            .insert(FontFamily::Name(name.into()), chain(&[name]));
    }
    fonts
        .families
        .insert(FontFamily::Name(SERIF.into()), chain(&[SERIF]));
    fonts.families.insert(
        FontFamily::Name(SERIF_ITALIC.into()),
        chain(&[SERIF_ITALIC]),
    );
    for name in [SERIF_BRITISH, SERIF_BRITISH_BOLD, SERIF_BRITISH_ITALIC] {
        fonts
            .families
            .insert(FontFamily::Name(name.into()), chain(&[name]));
    }
    for name in [
        SERIF_VINTAGE,
        SERIF_VINTAGE_BOLD,
        SERIF_VINTAGE_ITALIC,
        CAPS,
        CAPS_BOLD,
    ] {
        fonts
            .families
            .insert(FontFamily::Name(name.into()), chain(&[name]));
    }
    // Monospace: Hack is shipped with egui's default fonts.
    let mut mono = chain(&["Hack"]);
    // Ensure the default monospace stack's other members stay reachable.
    mono.extend(
        fonts
            .families
            .get(&FontFamily::Monospace)
            .cloned()
            .unwrap_or_default(),
    );
    mono.retain(|n| n != SANS_400 || true);
    fonts.families.insert(FontFamily::Name(MONO.into()), mono);
    fonts
        .families
        .insert(FontFamily::Proportional, chain(&[SANS_400]));

    ctx.set_fonts(fonts);
}
