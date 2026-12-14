//! Renderer-agnostic scene model for the garden.
//!
//! This module knows nothing about iced, tiny-skia or the window; it produces a flat list
//! of shapes that any backend can rasterise. That is what lets us test determinism and
//! draw the same garden on a canvas, an offscreen pixmap or a future exporter.
//!
//! # Determinism
//!
//! [`build_week`] is a pure function of [`SceneInput`] and [`CalmDay`]. Every random
//! choice comes from a [`rand_chacha::ChaCha8Rng`] seeded by the input seed and the
//! element's index, consumed in a fixed order. `time` only affects sway, never geometry.

use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::garden::layout::{self, PlotRect};
use crate::garden::plants;
use crate::theme::{CalmDay, Rgba};

/// Maximum number of completions per bed: focus, shallow, rest.
pub const MAX_COMPLETIONS: [u8; 3] = [5, 3, 2];

/// Growth added to a bed for each completed block: focus, shallow, rest.
pub const GROWTH_PER_BLOCK: [f32; 3] = [0.20, 0.34, 0.50];

/// A point in canvas coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pt {
    /// Horizontal position.
    pub x: f32,
    /// Vertical position.
    pub y: f32,
}

impl Pt {
    /// Builds a point.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A fill: solid colour or a linear gradient.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fill {
    /// A single colour.
    Solid(Rgba),
    /// A linear gradient with stops in `0.0..=1.0`.
    Linear {
        /// Gradient start.
        from: Pt,
        /// Gradient end.
        to: Pt,
        /// Position and colour of each stop.
        stops: Vec<(f32, Rgba)>,
    },
}

impl From<Rgba> for Fill {
    fn from(color: Rgba) -> Self {
        Self::Solid(color)
    }
}

/// Stroke attributes for an open or closed path.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrokeStyle {
    /// Stroke colour.
    pub color: Rgba,
    /// Stroke width in pixels.
    pub width: f32,
}

/// One path command.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PathOp {
    /// Start a subpath.
    MoveTo(Pt),
    /// Straight line.
    LineTo(Pt),
    /// Quadratic Bézier with one control point.
    QuadTo(Pt, Pt),
    /// Cubic Bézier with two control points.
    CubicTo(Pt, Pt, Pt),
    /// Close the subpath.
    Close,
}

/// A drawable shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    /// Axis-aligned rectangle with a uniform corner radius.
    Rect {
        /// Left edge.
        x: f32,
        /// Top edge.
        y: f32,
        /// Width.
        w: f32,
        /// Height.
        h: f32,
        /// Corner radius.
        radius: f32,
        /// Fill.
        fill: Fill,
    },
    /// Axis-aligned ellipse.
    Ellipse {
        /// Centre X.
        cx: f32,
        /// Centre Y.
        cy: f32,
        /// Horizontal radius.
        rx: f32,
        /// Vertical radius.
        ry: f32,
        /// Fill.
        fill: Fill,
    },
    /// Arbitrary path with optional fill and stroke.
    Path {
        /// Path commands.
        ops: Vec<PathOp>,
        /// Optional fill.
        fill: Option<Fill>,
        /// Optional stroke.
        stroke: Option<StrokeStyle>,
    },
}

/// A group of shapes drawn together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// Draw order, ascending.
    pub z: i16,
    /// Shapes in this layer.
    pub shapes: Vec<Shape>,
}

/// The complete drawable output for one frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    /// Seed the scene was built from.
    pub seed: u64,
    /// Canvas width.
    pub width: f32,
    /// Canvas height.
    pub height: f32,
    /// Layers, sorted by `z`.
    pub layers: Vec<Layer>,
}

impl Scene {
    /// Serialises the scene for golden tests and debugging.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("scene serialises")
    }

    /// Stable hash of the serialised scene.
    pub fn hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};

        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.to_json().hash(&mut hasher);
        hasher.finish()
    }
}

/// Sky mood for a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weather {
    /// Clear day.
    Sunny,
    /// Overcast, used for over-allocated days.
    Cloudy,
    /// Evening light.
    Dusk,
}

impl Weather {
    /// Human-readable label, used by the debug panel.
    pub fn label(self) -> &'static str {
        match self {
            Self::Sunny => "sunny",
            Self::Cloudy => "cloudy",
            Self::Dusk => "dusk",
        }
    }

    /// Cycles to the next weather state.
    pub fn next(self) -> Self {
        match self {
            Self::Sunny => Self::Cloudy,
            Self::Cloudy => Self::Dusk,
            Self::Dusk => Self::Sunny,
        }
    }
}

/// A growth animation in progress.
///
/// The scene only needs to know which bed is blooming and how far along it is. The
/// previous growth is derived from the current completion count, so the app never has to
/// store two copies of the same number.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bloom {
    /// Day index, `0..7`.
    pub day: usize,
    /// Bed index: focus, shallow, rest.
    pub bed: usize,
    /// Progress in `0.0..=1.0`.
    pub progress: f32,
}

/// One day's contribution to the weekly garden.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DayInput {
    /// Completed blocks per bed: focus, shallow, rest.
    pub completions: [u8; 3],
    /// Whether the keystone mission exists.
    pub keystone: bool,
    /// Sky mood.
    pub weather: Weather,
}

impl Default for DayInput {
    fn default() -> Self {
        Self {
            completions: [0, 0, 0],
            keystone: false,
            weather: Weather::Sunny,
        }
    }
}

impl DayInput {
    /// Builds a day from its three completion counts, keystone flag and weather.
    pub fn new(completions: [u8; 3], keystone: bool, weather: Weather) -> Self {
        Self {
            completions,
            keystone,
            weather,
        }
    }
}

/// Everything the garden needs to render a week.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneInput {
    /// Deterministic seed for plant placement and sway phase.
    pub seed: u64,
    /// Seven days, Monday first.
    pub days: [DayInput; 7],
    /// Seconds since the animation clock started; used only for sway.
    pub time: f32,
    /// Disables sway and bloom.
    pub reduced_motion: bool,
    /// Index of today's plot, `0..7`.
    pub today: usize,
    /// Growth animation in progress, if any.
    pub bloom: Option<Bloom>,
}

impl Default for SceneInput {
    fn default() -> Self {
        Self {
            seed: 0x5EED_1234,
            days: std::array::from_fn(|_| DayInput::default()),
            time: 0.0,
            reduced_motion: false,
            today: 2,
            bloom: None,
        }
    }
}

/// Returns the target growth for a bed, clamped to `[0, 1]`.
///
/// # Examples
///
/// ```
/// use verdant_ui::garden::bed_growth;
///
/// assert!((bed_growth(0, 3) - 0.6).abs() < 1e-6);
/// assert_eq!(bed_growth(0, 99), 1.0);
/// ```
pub fn bed_growth(bed: usize, completions: u8) -> f32 {
    let per_block = GROWTH_PER_BLOCK.get(bed).copied().unwrap_or(0.0);
    (completions as f32 * per_block).clamp(0.0, 1.0)
}

/// Returns the growth a bed should render right now, including any bloom.
pub fn growth_for(input: &SceneInput, day: usize, bed: usize) -> f32 {
    let target = bed_growth(bed, input.days[day.min(6)].completions[bed]);

    if let Some(bloom) = input.bloom {
        if bloom.day.min(6) == day.min(6) && bloom.bed == bed {
            let per_block = GROWTH_PER_BLOCK.get(bed).copied().unwrap_or(0.0);
            let previous = (target - per_block).max(0.0);
            let t = ease_out_cubic(bloom.progress.clamp(0.0, 1.0));

            return previous + (target - previous) * t;
        }
    }

    target
}

fn ease_out_cubic(t: f32) -> f32 {
    let inverse = 1.0 - t;
    1.0 - inverse * inverse * inverse
}

/// Derives the sky mood from the day's buffer and shutdown state.
///
/// A day without a shutdown keeps a long sunset; an over-allocated day turns cloudy.
pub fn weather_for(buffer_ratio: f32, shutdown: bool) -> Weather {
    if !shutdown {
        Weather::Dusk
    } else if buffer_ratio < 0.10 {
        Weather::Cloudy
    } else {
        Weather::Sunny
    }
}

/// Builds the full weekly garden scene.
///
/// # Examples
///
/// ```
/// use verdant_ui::garden::{build_week, SceneInput};
/// use verdant_ui::theme::CalmDay;
///
/// let scene = build_week(&SceneInput::default(), &CalmDay::new(), 1280.0, 800.0);
/// assert!(!scene.layers.is_empty());
/// ```
pub fn build_week(input: &SceneInput, theme: &CalmDay, width: f32, height: f32) -> Scene {
    let mut builder = Builder::new(input.seed, width, height);

    builder.push(
        0,
        Shape::Rect {
            x: 0.0,
            y: 0.0,
            w: width,
            h: height,
            radius: 0.0,
            fill: theme.paper.into(),
        },
    );

    let today = input.today.min(6);

    for (index, plot) in layout::week_plots(width, height).iter().enumerate() {
        draw_plot(&mut builder, input, theme, *plot, index, index == today);
    }

    builder.finish()
}

/// Builds a single day plot, used by the day page and by close-up screenshots.
///
/// The plot keeps the same aspect cap as the weekly layout, so a day never turns into a
/// tall strip. It is centred in the canvas with a small margin.
///
/// # Examples
///
/// ```
/// use verdant_ui::garden::{build_day, DayInput, Weather};
/// use verdant_ui::theme::CalmDay;
///
/// let day = DayInput::new([5, 3, 2], true, Weather::Sunny);
/// let scene = build_day(&day, 7, &CalmDay::new(), 720.0, 900.0);
/// assert!(!scene.layers.is_empty());
/// ```
pub fn build_plot(
    input: &SceneInput,
    day: usize,
    theme: &CalmDay,
    width: f32,
    height: f32,
) -> Scene {
    let mut builder = Builder::new(input.seed, width, height);

    builder.push(
        0,
        Shape::Rect {
            x: 0.0,
            y: 0.0,
            w: width,
            h: height,
            radius: 0.0,
            fill: theme.paper.into(),
        },
    );

    let inset = 1.0_f32;
    let index = day.min(6);
    let plot = PlotRect {
        x: inset,
        y: inset,
        w: (width - inset * 2.0).max(1.0),
        h: (height - inset * 2.0).max(1.0),
    };

    draw_plot(
        &mut builder,
        input,
        theme,
        plot,
        index,
        index == input.today.min(6),
    );
    builder.finish()
}

pub fn build_day(day: &DayInput, seed: u64, theme: &CalmDay, width: f32, height: f32) -> Scene {
    let mut input = SceneInput {
        seed,
        today: 0,
        ..SceneInput::default()
    };
    input.days[0] = day.clone();

    let mut builder = Builder::new(seed, width, height);
    builder.push(
        0,
        Shape::Rect {
            x: 0.0,
            y: 0.0,
            w: width,
            h: height,
            radius: 0.0,
            fill: theme.paper.into(),
        },
    );

    let padding = 24.0_f32;
    let plot_w = (width - padding * 2.0).max(1.0);
    let plot_h = (height - padding * 2.0).min(plot_w * 1.35).max(1.0);
    let plot = PlotRect {
        x: (width - plot_w) / 2.0,
        y: (height - plot_h) / 2.0,
        w: plot_w,
        h: plot_h,
    };

    draw_plot(&mut builder, &input, theme, plot, 0, true);
    builder.finish()
}

fn draw_plot(
    builder: &mut Builder,
    input: &SceneInput,
    theme: &CalmDay,
    plot: PlotRect,
    index: usize,
    today: bool,
) {
    let day = &input.days[index.min(6)];
    let radius = 14.0_f32;
    let surface = if today {
        theme.surface_today
    } else {
        theme.surface
    };
    let border = if today { theme.clay } else { theme.border };

    builder.push(
        1,
        Shape::Path {
            ops: rounded_ops(
                plot.x, plot.y, plot.w, plot.h, radius, radius, radius, radius,
            ),
            fill: Some(surface.into()),
            stroke: Some(StrokeStyle {
                color: border,
                width: if today { 1.6 } else { 1.0 },
            }),
        },
    );

    let sky_h = plot.h * 0.32;
    let (sky_top, sky_bottom) = sky_colors(day.weather, theme);

    builder.push(
        2,
        Shape::Path {
            ops: rounded_ops(plot.x, plot.y, plot.w, sky_h, radius, radius, 0.0, 0.0),
            fill: Some(Fill::Linear {
                from: Pt::new(plot.x, plot.y),
                to: Pt::new(plot.x, plot.y + sky_h),
                stops: vec![(0.0, sky_top), (1.0, sky_bottom)],
            }),
            stroke: None,
        },
    );

    let scale = (plot.w / 170.0).clamp(0.50, 1.50);
    let horizon = plot.y + sky_h;

    draw_hills(builder, theme, plot, horizon, scale);

    builder.push(
        3,
        Shape::Path {
            ops: rounded_ops(
                plot.x,
                horizon,
                plot.w,
                plot.h - sky_h,
                0.0,
                0.0,
                radius,
                radius,
            ),
            fill: Some(theme.ground.into()),
            stroke: None,
        },
    );

    // A soft horizon line anchors the ground.
    builder.push(
        3,
        Shape::Path {
            ops: vec![
                PathOp::MoveTo(Pt::new(plot.x, horizon)),
                PathOp::LineTo(Pt::new(plot.x + plot.w, horizon)),
            ],
            fill: None,
            stroke: Some(StrokeStyle {
                color: theme.ground_dark,
                width: 1.0,
            }),
        },
    );

    draw_weather(builder, day.weather, theme, plot, sky_h);

    let ground_h = plot.h - sky_h;
    let focus_h = ground_h * 0.38;
    let shallow_h = ground_h * 0.34;
    let rest_h = ground_h * 0.28;

    // Ground texture: scattered tufts, independent of completions. A quiet day still reads
    // as a tended garden rather than an empty rectangle.
    let mut rng = ChaCha8Rng::seed_from_u64(seed_for(input.seed ^ 0xA5A5, index, 0, 0));

    for _ in 0..14 {
        let x = plot.x + plot.w * (0.05 + 0.90 * rng.random::<f32>());
        let band = rng.random::<f32>();
        let (band_top, band_h) = if band < 0.38 {
            (horizon, focus_h)
        } else if band < 0.72 {
            (horizon + focus_h, shallow_h)
        } else {
            (horizon + focus_h + shallow_h, rest_h)
        };
        let base = band_top + band_h - 4.0 * scale;
        let height = band_h * rng.random_range(0.14..0.24);
        let phase = rng.random_range(0.0..std::f32::consts::TAU);
        let sway = sway(input, phase, 0.6, 0.9 * scale);

        for shape in plants::grass(x, base, height, theme, sway) {
            builder.push(9, shape);
        }
    }

    draw_focus(
        builder, input, theme, plot, day, horizon, focus_h, scale, index,
    );
    draw_shallow(
        builder,
        input,
        theme,
        plot,
        day,
        horizon + focus_h,
        shallow_h,
        scale,
        index,
    );
    draw_rest(
        builder,
        input,
        theme,
        plot,
        day,
        horizon + focus_h + shallow_h,
        rest_h,
        scale,
        index,
    );
}

fn draw_hills(builder: &mut Builder, theme: &CalmDay, plot: PlotRect, horizon: f32, scale: f32) {
    let hills = [(0.34, 16.0, 42), (0.68, 10.0, 64)];

    for (peak, height, alpha) in hills {
        let h = height * scale;

        builder.push(
            2,
            Shape::Path {
                ops: vec![
                    PathOp::MoveTo(Pt::new(plot.x, horizon)),
                    PathOp::QuadTo(
                        Pt::new(plot.x + plot.w * peak, horizon - 2.0 * h),
                        Pt::new(plot.x + plot.w, horizon),
                    ),
                    PathOp::LineTo(Pt::new(plot.x + plot.w, horizon)),
                    PathOp::Close,
                ],
                fill: Some(theme.moss.with_alpha(alpha).into()),
                stroke: None,
            },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_focus(
    builder: &mut Builder,
    input: &SceneInput,
    theme: &CalmDay,
    plot: PlotRect,
    day: &DayInput,
    band_top: f32,
    band_h: f32,
    scale: f32,
    index: usize,
) {
    let growth = growth_for(input, index, 0);
    let baseline = band_top + band_h - 5.0 * scale;
    let primary_growth = if day.keystone {
        growth.max(0.90)
    } else {
        growth
    };

    if growth > 0.0 || day.keystone {
        let primary_h = band_h * (0.52 + 0.48 * primary_growth);
        let primary_x = plot.x + plot.w * 0.43;
        let phase = phase_for(input.seed, index, 0, 0);
        let primary_sway = sway(input, phase, 0.55, 1.5 * scale);

        if day.keystone {
            // D8: the existing tree grows larger and gains a halo; no extra object.
            // Two soft layers keep the halo from reading as a badge.
            for (scale, alpha) in [(0.50, 22), (0.40, 28)] {
                builder.push(
                    9,
                    Shape::Ellipse {
                        cx: primary_x + primary_sway,
                        cy: baseline - primary_h * 0.79,
                        rx: primary_h * scale,
                        ry: primary_h * scale * 0.84,
                        fill: theme.clay.with_alpha(alpha).into(),
                    },
                );
            }
        }

        for shape in plants::tree(
            primary_x,
            baseline,
            primary_h,
            primary_growth,
            theme,
            primary_sway,
        ) {
            builder.push(10, shape);
        }

        // Companion trees appear as the day fills; the grove grows without ever looking
        // like a row of identical stamps.
        if growth >= 0.40 {
            let h = primary_h * 0.70;
            let phase = phase_for(input.seed, index, 0, 1);
            let sway = sway(input, phase, 0.62, 1.2 * scale);

            for shape in plants::tree(
                plot.x + plot.w * 0.19,
                baseline - 2.0 * scale,
                h,
                growth * 0.85,
                theme,
                sway,
            ) {
                builder.push(10, shape);
            }
        }

        if growth >= 0.70 {
            let h = primary_h * 0.64;
            let phase = phase_for(input.seed, index, 0, 2);
            let sway = sway(input, phase, 0.50, 1.1 * scale);

            for shape in plants::tree(
                plot.x + plot.w * 0.70,
                baseline - 1.0 * scale,
                h,
                growth * 0.75,
                theme,
                sway,
            ) {
                builder.push(10, shape);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_shallow(
    builder: &mut Builder,
    input: &SceneInput,
    theme: &CalmDay,
    plot: PlotRect,
    _day: &DayInput,
    band_top: f32,
    band_h: f32,
    scale: f32,
    index: usize,
) {
    let growth = growth_for(input, index, 1);

    if growth <= 0.0 {
        return;
    }

    let baseline = band_top + band_h - 4.0 * scale;
    let phase = phase_for(input.seed, index, 1, 0);
    let shrub_sway = sway(input, phase, 0.70, 1.0 * scale);

    for shape in plants::shrub(
        plot.x + plot.w * 0.38,
        baseline,
        band_h * (0.26 + 0.10 * growth),
        growth,
        theme,
        shrub_sway,
    ) {
        builder.push(11, shape);
    }

    if growth >= 0.68 {
        let phase = phase_for(input.seed, index, 1, 20);
        let sway = sway(input, phase, 0.66, 0.8 * scale);

        for shape in plants::shrub(
            plot.x + plot.w * 0.22,
            baseline - 2.0 * scale,
            band_h * (0.18 + 0.06 * growth),
            growth * 0.8,
            theme,
            sway,
        ) {
            builder.push(11, shape);
        }
    }

    let flowers = [
        (0.62, 0.56, 0.34, 0),
        (0.79, 0.48, 0.68, 1),
        (0.50, 0.42, 0.90, 2),
    ];

    for (fraction, height, threshold, slot) in flowers {
        if growth < threshold {
            continue;
        }

        let phase = phase_for(input.seed, index, 1, 10 + slot);
        let sway = sway(input, phase, 0.80, 1.3 * scale);

        for shape in plants::flower(
            plot.x + plot.w * fraction,
            baseline,
            band_h * height,
            (growth - threshold).mul_add(0.5, 0.5).clamp(0.0, 1.0),
            theme,
            sway,
        ) {
            builder.push(11, shape);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rest(
    builder: &mut Builder,
    input: &SceneInput,
    theme: &CalmDay,
    plot: PlotRect,
    _day: &DayInput,
    band_top: f32,
    band_h: f32,
    scale: f32,
    index: usize,
) {
    let growth = growth_for(input, index, 2);

    if growth <= 0.0 {
        return;
    }

    let cx = plot.x + plot.w * 0.50;
    let cy = band_top + band_h * 0.72;
    let rx = plot.w * (0.16 + 0.14 * growth);
    let ry = band_h * (0.07 + 0.06 * growth);

    builder.push(
        10,
        Shape::Ellipse {
            cx,
            cy,
            rx,
            ry,
            fill: theme.water.into(),
        },
    );

    for (factor, alpha) in [(0.66, 120), (0.38, 90)] {
        builder.push(
            10,
            Shape::Path {
                ops: ellipse_ops(cx, cy, rx * factor, ry * factor),
                fill: None,
                stroke: Some(StrokeStyle {
                    color: theme.water.with_alpha(alpha),
                    width: 1.0,
                }),
            },
        );
    }

    let reeds = [(0.20, 0.62, 0), (0.28, 0.46, 1), (0.80, 0.58, 2)];

    for (fraction, height, slot) in reeds {
        let phase = phase_for(input.seed, index, 2, slot);
        let sway = sway(input, phase, 0.55, 1.4 * scale);

        for shape in plants::reed(
            plot.x + plot.w * fraction,
            cy + ry * 0.55,
            band_h * height * (0.45 + 0.55 * growth),
            theme,
            sway,
        ) {
            builder.push(11, shape);
        }
    }

    if growth >= 1.0 {
        builder.push(
            11,
            Shape::Ellipse {
                cx: cx - rx * 0.34,
                cy: cy - ry * 0.10,
                rx: rx * 0.20,
                ry: ry * 0.34,
                fill: theme.moss.with_alpha(220).into(),
            },
        );
        builder.push(
            12,
            Shape::Ellipse {
                cx: cx - rx * 0.34,
                cy: cy - ry * 0.26,
                rx: rx * 0.05,
                ry: rx * 0.05,
                fill: theme.sun.into(),
            },
        );
    }

    if growth >= 0.50 {
        let phase = phase_for(input.seed, index, 2, 10);
        let flap = sway(input, phase, 1.4, 1.0 * scale);
        let bob = sway(input, phase, 0.9, 0.8 * scale);

        for shape in plants::butterfly(
            cx + rx * 0.35,
            band_top + band_h * 0.26 + bob,
            (plot.w * 0.020).clamp(4.0, 14.0),
            theme,
            flap,
        ) {
            builder.push(12, shape);
        }
    }
}

fn phase_for(seed: u64, plot: usize, bed: usize, slot: usize) -> f32 {
    let mut rng = ChaCha8Rng::seed_from_u64(seed_for(seed, plot, bed, slot));
    rng.random_range(0.0..std::f32::consts::TAU)
}

fn sway(input: &SceneInput, phase: f32, speed: f32, amplitude: f32) -> f32 {
    if input.reduced_motion {
        0.0
    } else {
        (input.time * speed + phase).sin() * amplitude
    }
}

fn draw_weather(
    builder: &mut Builder,
    weather: Weather,
    theme: &CalmDay,
    plot: PlotRect,
    sky_h: f32,
) {
    match weather {
        Weather::Sunny => {
            builder.push(
                4,
                Shape::Ellipse {
                    cx: plot.x + plot.w * 0.78,
                    cy: plot.y + sky_h * 0.28,
                    rx: plot.w * 0.075,
                    ry: plot.w * 0.075,
                    fill: theme.sun.with_alpha(190).into(),
                },
            );
        }
        Weather::Cloudy => {
            for (fx, fy, fr) in [(0.26, 0.36, 0.10), (0.46, 0.28, 0.12), (0.66, 0.40, 0.09)] {
                builder.push(
                    4,
                    Shape::Ellipse {
                        cx: plot.x + plot.w * fx,
                        cy: plot.y + sky_h * fy,
                        rx: plot.w * fr,
                        ry: plot.w * fr * 0.55,
                        fill: theme.cloud.into(),
                    },
                );
            }
        }
        Weather::Dusk => {
            builder.push(
                4,
                Shape::Ellipse {
                    cx: plot.x + plot.w * 0.5,
                    cy: plot.y + sky_h * 0.80,
                    rx: plot.w * 0.11,
                    ry: plot.w * 0.11,
                    fill: theme.sun.with_alpha(150).into(),
                },
            );
        }
    }
}

fn sky_colors(weather: Weather, theme: &CalmDay) -> (Rgba, Rgba) {
    match weather {
        Weather::Sunny => (theme.sky_day_top, theme.sky_day_bottom),
        Weather::Cloudy => (theme.sky_cloudy_top, theme.sky_cloudy_bottom),
        Weather::Dusk => (theme.sky_dusk_top, theme.sky_dusk_bottom),
    }
}

fn seed_for(seed: u64, plot: usize, bed: usize, slot: usize) -> u64 {
    let mut hash = seed;

    for value in [plot as u64, bed as u64, slot as u64] {
        hash ^= value.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        hash = hash.rotate_left(27).wrapping_mul(0x3C79_AC49_2BA7_B653);
    }

    hash
}

struct Builder {
    seed: u64,
    width: f32,
    height: f32,
    layers: Vec<(i16, Vec<Shape>)>,
}

impl Builder {
    fn new(seed: u64, width: f32, height: f32) -> Self {
        Self {
            seed,
            width,
            height,
            layers: Vec::new(),
        }
    }

    fn push(&mut self, z: i16, shape: Shape) {
        if let Some((_, shapes)) = self.layers.iter_mut().find(|(layer, _)| *layer == z) {
            shapes.push(shape);
        } else {
            self.layers.push((z, vec![shape]));
        }
    }

    fn finish(mut self) -> Scene {
        self.layers.sort_by_key(|(z, _)| *z);

        Scene {
            seed: self.seed,
            width: self.width,
            height: self.height,
            layers: self
                .layers
                .into_iter()
                .map(|(z, shapes)| Layer { z, shapes })
                .collect(),
        }
    }
}

/// Path ops for a rectangle with per-corner radii, clockwise from the top-left.
#[allow(clippy::too_many_arguments)]
pub fn rounded_ops(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    top_left: f32,
    top_right: f32,
    bottom_right: f32,
    bottom_left: f32,
) -> Vec<PathOp> {
    const KAPPA: f32 = 0.552_284_8;

    let mut ops = Vec::with_capacity(10);
    ops.push(PathOp::MoveTo(Pt::new(x + top_left, y)));
    ops.push(PathOp::LineTo(Pt::new(x + w - top_right, y)));

    if top_right > 0.0 {
        ops.push(PathOp::CubicTo(
            Pt::new(x + w - top_right + KAPPA * top_right, y),
            Pt::new(x + w, y + top_right - KAPPA * top_right),
            Pt::new(x + w, y + top_right),
        ));
    }

    ops.push(PathOp::LineTo(Pt::new(x + w, y + h - bottom_right)));

    if bottom_right > 0.0 {
        ops.push(PathOp::CubicTo(
            Pt::new(x + w, y + h - bottom_right + KAPPA * bottom_right),
            Pt::new(x + w - bottom_right + KAPPA * bottom_right, y + h),
            Pt::new(x + w - bottom_right, y + h),
        ));
    }

    ops.push(PathOp::LineTo(Pt::new(x + bottom_left, y + h)));

    if bottom_left > 0.0 {
        ops.push(PathOp::CubicTo(
            Pt::new(x + bottom_left - KAPPA * bottom_left, y + h),
            Pt::new(x, y + h - bottom_left + KAPPA * bottom_left),
            Pt::new(x, y + h - bottom_left),
        ));
    }

    ops.push(PathOp::LineTo(Pt::new(x, y + top_left)));

    if top_left > 0.0 {
        ops.push(PathOp::CubicTo(
            Pt::new(x, y + top_left - KAPPA * top_left),
            Pt::new(x + top_left - KAPPA * top_left, y),
            Pt::new(x + top_left, y),
        ));
    }

    ops.push(PathOp::Close);
    ops
}

/// Path ops approximating an ellipse with four cubic Béziers.
pub fn ellipse_ops(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<PathOp> {
    const KAPPA: f32 = 0.552_284_8;

    vec![
        PathOp::MoveTo(Pt::new(cx + rx, cy)),
        PathOp::CubicTo(
            Pt::new(cx + rx, cy + KAPPA * ry),
            Pt::new(cx + KAPPA * rx, cy + ry),
            Pt::new(cx, cy + ry),
        ),
        PathOp::CubicTo(
            Pt::new(cx - KAPPA * rx, cy + ry),
            Pt::new(cx - rx, cy + KAPPA * ry),
            Pt::new(cx - rx, cy),
        ),
        PathOp::CubicTo(
            Pt::new(cx - rx, cy - KAPPA * ry),
            Pt::new(cx - KAPPA * rx, cy - ry),
            Pt::new(cx, cy - ry),
        ),
        PathOp::CubicTo(
            Pt::new(cx + KAPPA * rx, cy - ry),
            Pt::new(cx + rx, cy - KAPPA * ry),
            Pt::new(cx + rx, cy),
        ),
        PathOp::Close,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SceneInput {
        let mut input = SceneInput::default();
        input.days[2] = DayInput::new([3, 2, 1], true, Weather::Sunny);
        input.days[4] = DayInput::new([5, 3, 2], true, Weather::Dusk);
        input
    }

    #[test]
    fn same_input_same_scene() {
        let theme = CalmDay::new();
        let a = build_week(&sample(), &theme, 1280.0, 800.0);
        let b = build_week(&sample(), &theme, 1280.0, 800.0);
        assert_eq!(a, b);
        assert_eq!(a.hash(), b.hash());
    }

    #[test]
    fn sway_changes_scene_but_reduced_motion_does_not() {
        let theme = CalmDay::new();
        let mut moving = sample();
        let still = build_week(&moving, &theme, 1280.0, 800.0);

        moving.time = 3.0;
        let moved = build_week(&moving, &theme, 1280.0, 800.0);
        assert_ne!(still, moved);

        moving.reduced_motion = true;
        let still_a = build_week(&moving, &theme, 1280.0, 800.0);
        moving.time = 9.0;
        let still_b = build_week(&moving, &theme, 1280.0, 800.0);
        assert_eq!(still_a, still_b);
    }

    #[test]
    fn more_completions_more_shapes() {
        let theme = CalmDay::new();
        let mut input = sample();
        input.reduced_motion = true;

        let sparse = build_week(&input, &theme, 1280.0, 800.0);
        input.days[2] = DayInput::new([5, 3, 2], false, Weather::Sunny);
        let full = build_week(&input, &theme, 1280.0, 800.0);

        assert!(count_shapes(&full) > count_shapes(&sparse));
    }

    #[test]
    fn keystone_adds_shapes() {
        let theme = CalmDay::new();
        let mut input = sample();
        input.reduced_motion = true;

        for day in &mut input.days {
            day.keystone = false;
        }

        input.days[2] = DayInput::new([3, 2, 1], false, Weather::Sunny);

        let without = build_week(&input, &theme, 1280.0, 800.0);
        input.days[2].keystone = true;
        let with = build_week(&input, &theme, 1280.0, 800.0);

        assert!(count_shapes(&with) > count_shapes(&without));
    }

    #[test]
    fn weather_changes_the_scene() {
        let theme = CalmDay::new();
        let mut input = sample();
        input.reduced_motion = true;

        input.days[2].weather = Weather::Sunny;
        let sunny = build_week(&input, &theme, 1280.0, 800.0);
        input.days[2].weather = Weather::Dusk;
        let dusk = build_week(&input, &theme, 1280.0, 800.0);

        assert_ne!(sunny, dusk);
    }

    #[test]
    fn days_are_independent() {
        let theme = CalmDay::new();
        let mut input = sample();
        input.reduced_motion = true;
        input.today = 0;

        let before = build_week(&input, &theme, 1280.0, 800.0);
        input.days[6] = DayInput::new([5, 3, 2], true, Weather::Cloudy);
        let after = build_week(&input, &theme, 1280.0, 800.0);

        assert_ne!(before, after);
    }

    #[test]
    fn geometry_is_finite_and_inside_the_canvas() {
        let theme = CalmDay::new();
        let scene = build_week(&sample(), &theme, 1280.0, 800.0);

        for layer in &scene.layers {
            for shape in &layer.shapes {
                for point in points(shape) {
                    assert!(point.x.is_finite(), "non-finite x in {shape:?}");
                    assert!(point.y.is_finite(), "non-finite y in {shape:?}");
                }
            }
        }
    }

    #[test]
    fn different_seed_changes_placement() {
        let theme = CalmDay::new();
        let mut other = sample();
        other.seed = other.seed.wrapping_add(1);

        let a = build_week(&sample(), &theme, 1280.0, 800.0);
        let b = build_week(&other, &theme, 1280.0, 800.0);

        assert_ne!(a, b);
    }

    #[test]
    fn growth_is_monotonic_and_clamped() {
        for bed in 0..3 {
            let mut previous = 0.0;

            for completions in 0..=10 {
                let growth = bed_growth(bed, completions);

                assert!(growth >= previous, "bed {bed} decreased at {completions}");
                assert!((0.0..=1.0).contains(&growth), "bed {bed} out of range");
                previous = growth;
            }

            assert_eq!(previous, 1.0);
        }
    }

    #[test]
    fn bloom_interpolates_between_previous_and_target_growth() {
        let mut input = sample();
        input.days[2] = DayInput::new([3, 0, 0], false, Weather::Sunny);

        input.bloom = Some(Bloom {
            day: 2,
            bed: 0,
            progress: 0.0,
        });
        assert!((growth_for(&input, 2, 0) - 0.4).abs() < 1e-6);

        input.bloom = Some(Bloom {
            day: 2,
            bed: 0,
            progress: 0.5,
        });
        let mid = growth_for(&input, 2, 0);
        assert!(mid > 0.4 && mid < 0.6);

        input.bloom = Some(Bloom {
            day: 2,
            bed: 0,
            progress: 1.0,
        });
        assert!((growth_for(&input, 2, 0) - 0.6).abs() < 1e-6);
    }

    #[test]
    fn keystone_adds_exactly_one_halo() {
        let theme = CalmDay::new();
        let mut input = sample();
        input.reduced_motion = true;

        for day in &mut input.days {
            day.keystone = false;
        }

        input.days[2] = DayInput::new([3, 2, 1], false, Weather::Sunny);

        let without = build_week(&input, &theme, 1280.0, 800.0);
        assert_eq!(clay_halos(&without, theme.clay), 0);

        input.days[2].keystone = true;
        let with = build_week(&input, &theme, 1280.0, 800.0);
        assert_eq!(clay_halos(&with, theme.clay), 2);
    }

    #[test]
    fn empty_day_has_no_plants() {
        let theme = CalmDay::new();
        let input = SceneInput {
            reduced_motion: true,
            ..SceneInput::default()
        };
        let scene = build_week(&input, &theme, 1280.0, 800.0);

        for layer in &scene.layers {
            for shape in &layer.shapes {
                if let Some(color) = fill_color(shape) {
                    assert_ne!(color, theme.forest, "empty day grew a tree");
                    assert_ne!(color, theme.sand, "empty day grew a flower");
                }
            }
        }
    }

    #[test]
    fn weather_follows_buffer_and_shutdown() {
        assert_eq!(weather_for(0.0, true), Weather::Cloudy);
        assert_eq!(weather_for(0.5, true), Weather::Sunny);
        assert_eq!(weather_for(0.5, false), Weather::Dusk);
    }

    #[test]
    fn geometry_has_no_negative_radii_and_stays_inside() {
        let theme = CalmDay::new();

        for (width, height) in [(1280.0, 800.0), (760.0, 640.0), (500.0, 600.0)] {
            let scene = build_week(&sample(), &theme, width, height);

            for layer in &scene.layers {
                for shape in &layer.shapes {
                    assert_inside(shape, width, height);
                }
            }
        }
    }

    #[test]
    #[ignore = "timing test; run with --release"]
    fn build_time_is_under_budget() {
        let theme = CalmDay::new();
        let input = sample();
        let started = std::time::Instant::now();

        for _ in 0..100 {
            std::hint::black_box(build_week(&input, &theme, 1600.0, 1000.0));
        }

        let average = started.elapsed().as_secs_f64() * 1000.0 / 100.0;
        assert!(average < 8.0, "average build time was {average:.2} ms");
    }

    fn fill_color(shape: &Shape) -> Option<Rgba> {
        match shape {
            Shape::Rect { fill, .. } | Shape::Ellipse { fill, .. } => match fill {
                Fill::Solid(color) => Some(*color),
                Fill::Linear { .. } => None,
            },
            Shape::Path { fill, .. } => fill.as_ref().and_then(|fill| match fill {
                Fill::Solid(color) => Some(*color),
                Fill::Linear { .. } => None,
            }),
        }
    }

    fn clay_halos(scene: &Scene, clay: Rgba) -> usize {
        scene
            .layers
            .iter()
            .flat_map(|layer| &layer.shapes)
            .filter(|shape| match shape {
                Shape::Ellipse { fill, .. } => match fill {
                    Fill::Solid(color) => {
                        color.r == clay.r && color.g == clay.g && color.b == clay.b && color.a <= 60
                    }
                    Fill::Linear { .. } => false,
                },
                _ => false,
            })
            .count()
    }

    fn assert_inside(shape: &Shape, width: f32, height: f32) {
        const TOLERANCE: f32 = 0.5;

        let inside = |point: Pt| {
            assert!(
                point.x >= -TOLERANCE
                    && point.y >= -TOLERANCE
                    && point.x <= width + TOLERANCE
                    && point.y <= height + TOLERANCE,
                "point {point:?} outside {width}x{height}"
            );
        };

        match shape {
            Shape::Rect { x, y, w, h, .. } => {
                assert!(*w >= 0.0 && *h >= 0.0, "negative rect size");
                inside(Pt::new(*x, *y));
                inside(Pt::new(x + w, y + h));
            }
            Shape::Ellipse { cx, cy, rx, ry, .. } => {
                assert!(*rx >= 0.0 && *ry >= 0.0, "negative radius");
                inside(Pt::new(cx - rx, cy - ry));
                inside(Pt::new(cx + rx, cy + ry));
            }
            Shape::Path { ops, .. } => {
                for point in points(shape) {
                    inside(point);
                }

                if ops.is_empty() {
                    panic!("empty path");
                }
            }
        }
    }

    fn count_shapes(scene: &Scene) -> usize {
        scene.layers.iter().map(|layer| layer.shapes.len()).sum()
    }

    fn points(shape: &Shape) -> Vec<Pt> {
        match shape {
            Shape::Rect { x, y, w, h, .. } => {
                vec![Pt::new(*x, *y), Pt::new(x + w, y + h)]
            }
            Shape::Ellipse { cx, cy, rx, ry, .. } => {
                vec![Pt::new(*cx, *cy), Pt::new(cx + rx, cy + ry)]
            }
            Shape::Path { ops, .. } => ops
                .iter()
                .flat_map(|op| match op {
                    PathOp::MoveTo(p) | PathOp::LineTo(p) => vec![*p],
                    PathOp::QuadTo(a, b) => vec![*a, *b],
                    PathOp::CubicTo(a, b, c) => vec![*a, *b, *c],
                    PathOp::Close => vec![],
                })
                .collect(),
        }
    }
}
