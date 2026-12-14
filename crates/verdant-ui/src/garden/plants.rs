//! Procedural species for the garden.
//!
//! Each function is pure and returns shapes relative to a baseline. Placement and growth
//! come from the caller, so a species never decides where it lives.
//!
//! # Silhouette first
//!
//! Every species is built from a small number of overlapping lobes in one base colour, so
//! the result reads as a single silhouette at weekly-plot size. Highlights are added on top
//! with partial alpha; they enrich the shape without breaking it into separate blobs.

use std::f32::consts::TAU;

use crate::garden::scene::{PathOp, Pt, Shape, StrokeStyle};
use crate::theme::CalmDay;

/// Draws a tree: a tapered trunk, two branches, a shadow and a layered canopy.
///
/// `growth` scales height and canopy; `sway` shifts the canopy horizontally for ambient
/// motion.
pub fn tree(x: f32, base: f32, height: f32, growth: f32, theme: &CalmDay, sway: f32) -> Vec<Shape> {
    let growth = growth.clamp(0.0, 1.0);
    let h = height * (0.35 + 0.65 * growth);
    let trunk_h = h * 0.58;
    let top = base - trunk_h;
    let trunk_w = (1.0 + 2.1 * growth).max(0.9);

    let mut shapes = Vec::with_capacity(16);

    // A soft shadow grounds the tree without drawing an outline.
    shapes.push(Shape::Ellipse {
        cx: x,
        cy: base + 0.5,
        rx: h * 0.20,
        ry: (h * 0.035).max(1.0),
        fill: theme.ground_dark.with_alpha(120).into(),
    });

    shapes.push(Shape::Path {
        ops: vec![
            PathOp::MoveTo(Pt::new(x - trunk_w, base)),
            PathOp::QuadTo(
                Pt::new(x - trunk_w * 0.82, base - trunk_h * 0.52),
                Pt::new(x - trunk_w * 0.46, top),
            ),
            PathOp::LineTo(Pt::new(x + trunk_w * 0.46, top)),
            PathOp::QuadTo(
                Pt::new(x + trunk_w * 0.82, base - trunk_h * 0.52),
                Pt::new(x + trunk_w, base),
            ),
            PathOp::Close,
        ],
        fill: Some(theme.trunk.into()),
        stroke: None,
    });

    let branch_width = (0.8 + 0.7 * growth).max(0.7);

    for direction in [-1.0_f32, 1.0] {
        shapes.push(Shape::Path {
            ops: vec![
                PathOp::MoveTo(Pt::new(x, top + trunk_h * 0.06)),
                PathOp::QuadTo(
                    Pt::new(x + direction * h * 0.09, top - h * 0.02),
                    Pt::new(x + direction * h * 0.16 + sway * 0.3, top - h * 0.13),
                ),
            ],
            fill: None,
            stroke: Some(StrokeStyle {
                color: theme.trunk,
                width: branch_width,
            }),
        });
    }

    let cx = x + sway;
    let cy = base - h * 0.79;
    let r = h * 0.30;

    // One base colour for every lobe: the overlaps merge into a single canopy.
    let lobes = [
        (0.00, 0.00, 1.00),
        (-0.62, 0.12, 0.62),
        (0.60, 0.10, 0.60),
        (-0.34, -0.44, 0.56),
        (0.30, -0.40, 0.54),
        (0.02, 0.38, 0.60),
        (-0.72, -0.18, 0.40),
        (0.72, -0.16, 0.38),
    ];

    for (dx, dy, scale) in lobes {
        shapes.push(Shape::Ellipse {
            cx: cx + dx * r,
            cy: cy + dy * r,
            rx: r * scale,
            ry: r * scale * 0.86,
            fill: theme.forest.into(),
        });
    }

    let highlights = [
        (-0.38, -0.26, 0.34),
        (0.02, -0.48, 0.26),
        (-0.60, 0.02, 0.22),
    ];

    for (dx, dy, scale) in highlights {
        shapes.push(Shape::Ellipse {
            cx: cx + dx * r,
            cy: cy + dy * r,
            rx: r * scale,
            ry: r * scale * 0.80,
            fill: theme.forest_light.with_alpha(150).into(),
        });
    }

    shapes
}

/// Draws a shrub: one silhouette of overlapping lobes with a lighter crown.
pub fn shrub(
    x: f32,
    base: f32,
    height: f32,
    growth: f32,
    theme: &CalmDay,
    sway: f32,
) -> Vec<Shape> {
    let growth = growth.clamp(0.0, 1.0);
    let radius = height * (0.38 + 0.62 * growth);
    let cx = x + sway * 0.5;
    let cy = base - radius * 0.70;

    let blobs = [
        (0.00, 0.00, 1.00),
        (-0.55, 0.15, 0.72),
        (0.55, 0.12, 0.68),
        (-0.20, -0.35, 0.60),
        (0.32, -0.30, 0.56),
        (0.02, 0.35, 0.62),
    ];

    let mut shapes: Vec<Shape> = blobs
        .into_iter()
        .map(|(dx, dy, scale)| Shape::Ellipse {
            cx: cx + dx * radius,
            cy: cy + dy * radius,
            rx: radius * scale,
            ry: radius * scale * 0.76,
            fill: theme.moss.into(),
        })
        .collect();

    for (dx, dy, scale) in [(-0.28, -0.20, 0.38), (0.16, -0.38, 0.28)] {
        shapes.push(Shape::Ellipse {
            cx: cx + dx * radius,
            cy: cy + dy * radius,
            rx: radius * scale,
            ry: radius * scale * 0.70,
            fill: theme.moss_light.with_alpha(190).into(),
        });
    }

    shapes
}

/// Draws a flower: a curved stem, a leaf and five petals around a warm centre.
pub fn flower(
    x: f32,
    base: f32,
    height: f32,
    growth: f32,
    theme: &CalmDay,
    sway: f32,
) -> Vec<Shape> {
    let growth = growth.clamp(0.0, 1.0);
    let h = height * (0.45 + 0.55 * growth);
    let petal = (h * 0.075).clamp(1.6, 12.0);
    let top = Pt::new(x + sway, base - h);

    let mut shapes = Vec::with_capacity(9);

    shapes.push(Shape::Path {
        ops: vec![
            PathOp::MoveTo(Pt::new(x, base)),
            PathOp::QuadTo(Pt::new(x - petal * 0.25, base - h * 0.5), top),
        ],
        fill: None,
        stroke: Some(StrokeStyle {
            color: theme.moss,
            width: (1.0 + petal * 0.10).max(0.8),
        }),
    });

    shapes.push(Shape::Ellipse {
        cx: x - petal * 1.05,
        cy: base - h * 0.46,
        rx: petal * 1.25,
        ry: petal * 0.50,
        fill: theme.moss.with_alpha(225).into(),
    });

    for index in 0..5 {
        let angle = index as f32 / 5.0 * TAU - std::f32::consts::FRAC_PI_2;
        let color = if index % 2 == 0 {
            theme.sand
        } else {
            theme.clay
        };

        shapes.push(Shape::Ellipse {
            cx: top.x + angle.cos() * petal * 0.88,
            cy: top.y + angle.sin() * petal * 0.88,
            rx: petal,
            ry: petal * 0.86,
            fill: color.into(),
        });
    }

    shapes.push(Shape::Ellipse {
        cx: top.x,
        cy: top.y,
        rx: petal * 0.56,
        ry: petal * 0.56,
        fill: theme.sun.into(),
    });

    shapes
}

/// Draws a small tuft of grass: three tapered blades.
///
/// Grass is ground texture, not a reward. It fills empty soil so a quiet day still reads as
/// a garden rather than a blank rectangle.
pub fn grass(x: f32, base: f32, height: f32, theme: &CalmDay, sway: f32) -> Vec<Shape> {
    let blades = [
        (-0.30_f32, 0.72_f32, 0.55_f32),
        (0.00, 1.00, 0.00),
        (0.28, 0.80, -0.45),
    ];

    blades
        .into_iter()
        .map(|(dx, scale, lean)| {
            let top = Pt::new(x + dx * height + sway * scale, base - height * scale);
            let control = Pt::new(
                x + dx * height * 0.5 + lean * height * 0.25 + sway * scale * 0.6,
                base - height * scale * 0.55,
            );

            Shape::Path {
                ops: vec![
                    PathOp::MoveTo(Pt::new(x + dx * height * 0.6, base)),
                    PathOp::QuadTo(control, top),
                ],
                fill: None,
                stroke: Some(StrokeStyle {
                    color: theme.moss.with_alpha(170),
                    width: 1.1,
                }),
            }
        })
        .collect()
}

/// Draws a reed: a tall stem with a seed head and one leaf.
pub fn reed(x: f32, base: f32, height: f32, theme: &CalmDay, sway: f32) -> Vec<Shape> {
    let top = Pt::new(x + sway, base - height);
    let mut shapes = vec![Shape::Path {
        ops: vec![
            PathOp::MoveTo(Pt::new(x, base)),
            PathOp::QuadTo(Pt::new(x + sway * 0.35, base - height * 0.5), top),
        ],
        fill: None,
        stroke: Some(StrokeStyle {
            color: theme.moss,
            width: 1.2,
        }),
    }];

    shapes.push(Shape::Ellipse {
        cx: top.x,
        cy: top.y - height * 0.05,
        rx: (1.2 + height * 0.030).max(1.2),
        ry: (2.6 + height * 0.075).max(2.2),
        fill: theme.sand.into(),
    });

    shapes.push(Shape::Path {
        ops: vec![
            PathOp::MoveTo(Pt::new(x, base - height * 0.40)),
            PathOp::QuadTo(
                Pt::new(x + height * 0.20, base - height * 0.50),
                Pt::new(x + height * 0.26, base - height * 0.64),
            ),
        ],
        fill: None,
        stroke: Some(StrokeStyle {
            color: theme.moss.with_alpha(200),
            width: 1.1,
        }),
    });

    shapes
}

/// Draws a butterfly seen from above: a body, antennae and two wing pairs.
///
/// `flap` is in pixels and opens or closes the wings, so a small ambient sway reads as
/// breathing rather than flight.
pub fn butterfly(x: f32, y: f32, size: f32, theme: &CalmDay, flap: f32) -> Vec<Shape> {
    let open = 0.45 + 0.55 * (flap / size.max(0.1)).clamp(-1.0, 1.0).abs();
    let mut shapes = Vec::with_capacity(7);

    for (dy, scale, color) in [(-0.34, 1.00, theme.clay), (0.36, 0.70, theme.sand)] {
        for direction in [-1.0_f32, 1.0] {
            shapes.push(Shape::Ellipse {
                cx: x + direction * size * 0.60 * open,
                cy: y + dy * size,
                rx: size * 0.56 * open,
                ry: size * 0.44 * scale,
                fill: color.with_alpha(225).into(),
            });
        }
    }

    shapes.push(Shape::Path {
        ops: vec![
            PathOp::MoveTo(Pt::new(x, y - size * 0.58)),
            PathOp::LineTo(Pt::new(x, y + size * 0.62)),
        ],
        fill: None,
        stroke: Some(StrokeStyle {
            color: theme.ink_muted,
            width: 1.0,
        }),
    });

    for direction in [-1.0_f32, 1.0] {
        shapes.push(Shape::Path {
            ops: vec![
                PathOp::MoveTo(Pt::new(x, y - size * 0.55)),
                PathOp::QuadTo(
                    Pt::new(x + direction * size * 0.20, y - size * 0.80),
                    Pt::new(x + direction * size * 0.34, y - size * 0.92),
                ),
            ],
            fill: None,
            stroke: Some(StrokeStyle {
                color: theme.ink_muted,
                width: 0.8,
            }),
        });
    }

    shapes
}
