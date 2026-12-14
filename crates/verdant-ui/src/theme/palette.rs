//! `calm_day` palette, copied from `DESIGN.md` §14.
//!
//! The product ships with one compiled-in theme. No widget or scene builder may use a raw
//! colour: everything goes through this struct, which keeps a future theme switch a data
//! change rather than a refactor.

use crate::theme::Rgba;

/// The single palette shipped with v0.1.
#[derive(Clone, Debug)]
pub struct CalmDay {
    /// Application background.
    pub paper: Rgba,
    /// Plot surface.
    pub surface: Rgba,
    /// Plot surface for today.
    pub surface_today: Rgba,
    /// Hairline borders.
    pub border: Rgba,
    /// Strong borders, focus rings.
    pub border_strong: Rgba,
    /// Primary text.
    pub ink: Rgba,
    /// Secondary text.
    pub ink_muted: Rgba,
    /// Secondary green.
    pub moss: Rgba,
    /// Light green for foliage highlights.
    pub moss_light: Rgba,
    /// Focus lane, tree canopy.
    pub forest: Rgba,
    /// Focus lane highlight.
    pub forest_light: Rgba,
    /// Shallow lane, flowers.
    pub sand: Rgba,
    /// Rest lane, water.
    pub water: Rgba,
    /// Warm accent, keystone.
    pub clay: Rgba,
    /// Sun, flower centres.
    pub sun: Rgba,
    /// Evening sky.
    pub dusk: Rgba,
    /// Ground base.
    pub ground: Rgba,
    /// Ground shading.
    pub ground_dark: Rgba,
    /// Tree trunks.
    pub trunk: Rgba,
    /// Sky gradient, top.
    pub sky_day_top: Rgba,
    /// Sky gradient, bottom.
    pub sky_day_bottom: Rgba,
    /// Dusk gradient, top.
    pub sky_dusk_top: Rgba,
    /// Dusk gradient, bottom.
    pub sky_dusk_bottom: Rgba,
    /// Cloudy gradient, top.
    pub sky_cloudy_top: Rgba,
    /// Cloudy gradient, bottom.
    pub sky_cloudy_bottom: Rgba,
    /// Clouds.
    pub cloud: Rgba,
}

impl Default for CalmDay {
    fn default() -> Self {
        Self::new()
    }
}

impl CalmDay {
    /// Builds the `calm_day` palette.
    pub fn new() -> Self {
        Self {
            paper: Rgba::rgb(0xF7F4EC),
            surface: Rgba::rgb(0xFFFDF7),
            surface_today: Rgba::rgb(0xFFFCF0),
            border: Rgba::rgb(0xE3DDCC),
            border_strong: Rgba::rgb(0xC9C2AE),
            ink: Rgba::rgb(0x2C2F2A),
            ink_muted: Rgba::rgb(0x6B7066),
            moss: Rgba::rgb(0x7C8F6B),
            moss_light: Rgba::rgb(0x9BAE87),
            forest: Rgba::rgb(0x3F5240),
            forest_light: Rgba::rgb(0x5A7057),
            sand: Rgba::rgb(0xC2A17B),
            water: Rgba::rgb(0x8FB3B0),
            clay: Rgba::rgb(0xB07A5A),
            sun: Rgba::rgb(0xE8C98A),
            dusk: Rgba::rgb(0x5B5F73),
            ground: Rgba::rgb(0xE7E2D2),
            ground_dark: Rgba::rgb(0xDAD4C1),
            trunk: Rgba::rgb(0x7A6752),
            sky_day_top: Rgba::rgb(0xDCE7E0),
            sky_day_bottom: Rgba::rgb(0xF4F0E4),
            sky_dusk_top: Rgba::rgb(0xD8C3B0),
            sky_dusk_bottom: Rgba::rgb(0xEFE0CB),
            sky_cloudy_top: Rgba::rgb(0xD9DED8),
            sky_cloudy_bottom: Rgba::rgb(0xECEAE1),
            cloud: Rgba::rgb(0xFBF9F2).with_alpha(205),
        }
    }
}
