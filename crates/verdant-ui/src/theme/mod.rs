//! Colours and design tokens for the `calm_day` theme.
//!
//! Widgets and scene builders must not use raw hex values. They ask [`Theme`] for a
//! semantic colour, which keeps one palette in one place and makes a future theme switch a
//! data change rather than a refactor.

use std::time::Duration;

mod color;
mod palette;

pub use color::Rgba;
pub use palette::CalmDay;

/// The three kinds of time a block can occupy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    /// Deep work.
    Focus,
    /// Admin, email and small tasks.
    Shallow,
    /// Breaks, lunch and walks.
    Rest,
}

impl Lane {
    /// Stable order used by the garden beds and the legend.
    pub const ALL: [Self; 3] = [Self::Focus, Self::Shallow, Self::Rest];

    /// Index of the lane's bed in the garden, `0..3`.
    pub const fn index(self) -> usize {
        match self {
            Self::Focus => 0,
            Self::Shallow => 1,
            Self::Rest => 2,
        }
    }

    /// Human-readable label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Focus => "Focus",
            Self::Shallow => "Shallow",
            Self::Rest => "Rest",
        }
    }
}

/// Spacing scale, in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Spacing {
    /// 2 px.
    pub xxs: f32,
    /// 4 px.
    pub xs: f32,
    /// 8 px.
    pub sm: f32,
    /// 12 px.
    pub md: f32,
    /// 16 px.
    pub lg: f32,
    /// 24 px.
    pub xl: f32,
    /// 32 px.
    pub xxl: f32,
    /// 48 px.
    pub xxxl: f32,
}

impl Default for Spacing {
    fn default() -> Self {
        Self {
            xxs: 2.0,
            xs: 4.0,
            sm: 8.0,
            md: 12.0,
            lg: 16.0,
            xl: 24.0,
            xxl: 32.0,
            xxxl: 48.0,
        }
    }
}

/// Corner radii, in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Radius {
    /// 6 px.
    pub sm: f32,
    /// 10 px.
    pub md: f32,
    /// 16 px.
    pub lg: f32,
    /// Fully rounded.
    pub pill: f32,
}

impl Default for Radius {
    fn default() -> Self {
        Self {
            sm: 6.0,
            md: 10.0,
            lg: 16.0,
            pill: 999.0,
        }
    }
}

/// Motion durations.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    /// 90 ms.
    pub instant: Duration,
    /// 150 ms.
    pub fast: Duration,
    /// 240 ms.
    pub normal: Duration,
    /// 400 ms.
    pub slow: Duration,
    /// 800 ms, used only for plant growth.
    pub bloom: Duration,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            instant: Duration::from_millis(90),
            fast: Duration::from_millis(150),
            normal: Duration::from_millis(240),
            slow: Duration::from_millis(400),
            bloom: Duration::from_millis(800),
        }
    }
}

/// Type scale. Fonts are embedded by the binary in a later slice; the sizes are shared
/// now so widgets do not invent their own.
#[derive(Clone, Copy, Debug)]
pub struct Typography {
    /// 30 px display.
    pub display: f32,
    /// 20 px section title.
    pub title: f32,
    /// 15 px body.
    pub body: f32,
    /// 12 px caption.
    pub caption: f32,
    /// 13 px numerals.
    pub axis: f32,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            display: 30.0,
            title: 20.0,
            body: 15.0,
            caption: 12.0,
            axis: 13.0,
        }
    }
}

/// The complete design system for one theme.
#[derive(Clone, Debug)]
pub struct Theme {
    /// Palette.
    pub palette: CalmDay,
    /// Spacing scale.
    pub spacing: Spacing,
    /// Corner radii.
    pub radius: Radius,
    /// Motion durations.
    pub motion: Motion,
    /// Type scale.
    pub typography: Typography,
}

impl Default for Theme {
    fn default() -> Self {
        Self::calm_day()
    }
}

impl Theme {
    /// Builds the `calm_day` theme.
    pub fn calm_day() -> Self {
        Self {
            palette: CalmDay::new(),
            spacing: Spacing::default(),
            radius: Radius::default(),
            motion: Motion::default(),
            typography: Typography::default(),
        }
    }

    /// Primary text colour.
    pub fn text(&self) -> Rgba {
        self.palette.ink
    }

    /// Secondary text colour.
    pub fn muted(&self) -> Rgba {
        self.palette.ink_muted
    }

    /// Card and plot surface.
    pub fn surface(&self) -> Rgba {
        self.palette.surface
    }

    /// Hairline border.
    pub fn border(&self) -> Rgba {
        self.palette.border
    }

    /// Colour associated with a lane.
    pub fn lane_color(&self, lane: Lane) -> Rgba {
        match lane {
            Lane::Focus => self.palette.forest,
            Lane::Shallow => self.palette.sand,
            Lane::Rest => self.palette.water,
        }
    }
}

/// WCAG 2.1 relative luminance of an opaque colour.
///
/// Alpha is ignored: callers pass the opaque background they are compositing onto.
pub fn luminance(color: Rgba) -> f32 {
    fn channel(value: u8) -> f32 {
        let value = f32::from(value) / 255.0;

        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }

    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

/// WCAG 2.1 contrast ratio between two opaque colours, from `1.0` to `21.0`.
pub fn contrast_ratio(foreground: Rgba, background: Rgba) -> f32 {
    let foreground = luminance(foreground);
    let background = luminance(background);
    let (lighter, darker) = if foreground >= background {
        (foreground, background)
    } else {
        (background, foreground)
    };

    (lighter + 0.05) / (darker + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_text_meets_aaa_on_both_surfaces() {
        let palette = CalmDay::new();

        assert!(contrast_ratio(palette.ink, palette.paper) >= 7.0);
        assert!(contrast_ratio(palette.ink, palette.surface) >= 7.0);
    }

    #[test]
    fn muted_text_meets_aa_on_both_surfaces() {
        let palette = CalmDay::new();

        assert!(
            contrast_ratio(palette.ink_muted, palette.paper) >= 4.5,
            "muted text on paper: {:.2}",
            contrast_ratio(palette.ink_muted, palette.paper)
        );
        assert!(
            contrast_ratio(palette.ink_muted, palette.surface) >= 4.5,
            "muted text on surface: {:.2}",
            contrast_ratio(palette.ink_muted, palette.surface)
        );
    }

    #[test]
    fn lane_colors_are_distinct() {
        let theme = Theme::calm_day();
        let colors = Lane::ALL.map(|lane| theme.lane_color(lane));

        assert_ne!(colors[0], colors[1]);
        assert_ne!(colors[1], colors[2]);
        assert_ne!(colors[0], colors[2]);
    }

    #[test]
    fn spacing_and_radius_are_ordered() {
        let theme = Theme::calm_day();
        let space = theme.spacing;
        let radius = theme.radius;

        assert!(space.xxs < space.xs);
        assert!(space.xs < space.sm);
        assert!(space.sm < space.md);
        assert!(space.md < space.lg);
        assert!(space.lg < space.xl);
        assert!(space.xl < space.xxl);
        assert!(space.xxl < space.xxxl);
        assert!(radius.sm < radius.md);
        assert!(radius.md < radius.lg);
        assert!(radius.lg < radius.pill);
    }
}
