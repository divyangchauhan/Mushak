//! Color roles for the settings window and its controls.

use ply_engine::prelude::Color;

/// Which palette the settings window paints with.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    pub fn toggled(self) -> Self {
        match self {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        }
    }
}

/// Accent options the design exposes. Marigold (the app icon's yellow) is the
/// default.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    Vermilion,
    #[default]
    Marigold,
    Blue,
    Green,
}

impl Accent {
    fn rgb(self) -> u32 {
        match self {
            Accent::Vermilion => 0xe5533c,
            Accent::Marigold => 0xf2a73b,
            Accent::Blue => 0x6f9bd1,
            Accent::Green => 0x8bb87a,
        }
    }
}

/// Every colour the window paints with, resolved for one theme + accent.
#[derive(Clone, Copy)]
pub struct Palette {
    /// Window background.
    pub win: Color,
    pub rail: Color,
    pub track: Color,
    /// Raised card / control background.
    pub surface: Color,
    /// Second-level fill: keycap wells, chips, inactive toggle tracks.
    pub s2: Color,
    /// Popover / modal background.
    pub pop: Color,
    pub line: Color,
    pub line_strong: Color,
    pub keycap: Color,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    /// Ink that sits *on* the accent (button labels, toggle knobs).
    pub accent_ink: Color,
    pub danger: Color,
    pub good: Color,
    pub warn: Color,
}

/// `0xRRGGBB` -> opaque Color. Ply's `Color` components are 0.0–255.0, not
/// 0.0–1.0, and its `From<u32>` already uses that convention.
fn rgb(hex: u32) -> Color {
    Color::from(hex)
}

/// `0xRRGGBB` + CSS alpha (0.0–1.0) -> Color. The design writes these as
/// `rgba(...)`; alpha is scaled into Ply's 0–255 range.
fn rgba(hex: u32, a: f32) -> Color {
    let mut c = Color::from(hex);
    c.a = a * 255.0;
    c
}

/// Fully transparent — used where the design leaves a background or border off.
pub const TRANSPARENT: Color = Color::rgba(0.0, 0.0, 0.0, 0.0);

/// Opaque white, for ink on danger fills.
pub const WHITE: Color = Color::rgb(255.0, 255.0, 255.0);

impl Palette {
    pub fn resolve(theme: Theme, accent: Accent) -> Self {
        match theme {
            Theme::Dark => Palette {
                rail: rgb(0x15181d),
                track: rgb(0x545b66),
                win: rgb(0x1a1e24),
                surface: rgb(0x242931),
                s2: rgb(0x363c46),
                pop: rgb(0x252a32),
                line: rgba(0xffffff, 0.10),
                line_strong: rgba(0xffffff, 0.20),
                keycap: rgba(0xffffff, 0.08),
                text: rgb(0xeef1f5),
                muted: rgb(0xb9c2cb),
                faint: rgb(0x9ca5af),
                accent: rgb(accent.rgb()),
                accent_ink: rgb(0x0e1013),
                danger: rgb(0xe5533c),
                good: rgb(0x77c07b),
                warn: rgb(0xe8a33c),
            },
            Theme::Light => Palette {
                rail: rgb(0xefede6),
                track: rgb(0x8d887d),
                win: rgb(0xf8f7f2),
                surface: rgb(0xfffefa),
                s2: rgb(0xeae4d7),
                pop: rgb(0xfffdf9),
                line: rgba(0x3c2d14, 0.13),
                line_strong: rgba(0x3c2d14, 0.23),
                keycap: rgb(0xeee8dc),
                text: rgb(0x221e16),
                muted: rgb(0x5f574a),
                faint: rgb(0x68675d),
                accent: rgb(match accent {
                    Accent::Marigold => 0x945407,
                    Accent::Vermilion => 0xa63824,
                    Accent::Blue => 0x305f96,
                    Accent::Green => 0x426b38,
                }),
                accent_ink: rgb(0xffffff),
                danger: rgb(0xc24327),
                good: rgb(0x4e9a54),
                warn: rgb(0x9c6105),
            },
        }
    }

    /// The design's `color-mix(in srgb, <a> <pct>%, <b>)`, which egui/Ply have
    /// no equivalent for. Mixes in straight sRGB, matching the CSS.
    pub fn mix(a: Color, pct: f32, b: Color) -> Color {
        let t = pct.clamp(0.0, 100.0) / 100.0;
        Color::rgba(
            a.r * t + b.r * (1.0 - t),
            a.g * t + b.g * (1.0 - t),
            a.b * t + b.b * (1.0 - t),
            a.a * t + b.a * (1.0 - t),
        )
    }
}
