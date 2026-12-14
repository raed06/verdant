//! iced canvas adapter for the scene model.
//!
//! The adapter is deliberately thin: it walks the [`scene::Scene`] and turns each [`Shape`] into a
//! canvas path. All the design decisions live in `scene.rs`, which keeps the renderer
//! replaceable.

use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Size};

use crate::garden::scene::{self, Fill, PathOp, SceneInput, Shape, StrokeStyle};
use crate::theme::{CalmDay, Rgba};

/// A canvas program that renders one day plot.
///
/// The input is owned so a page can build it inside `view` and hand the canvas to iced
/// without borrowing a local. The theme is borrowed because it lives in application state.
pub struct PlotCanvas<'a> {
    /// Inputs for the scene.
    pub input: SceneInput,
    /// Day index, `0..7`.
    pub day: usize,
    /// Active palette.
    pub theme: &'a CalmDay,
}

impl<Message> canvas::Program<Message> for PlotCanvas<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let scene = scene::build_plot(
            &self.input,
            self.day,
            self.theme,
            bounds.width,
            bounds.height,
        );
        let mut frame = canvas::Frame::new(renderer, bounds.size());

        for layer in &scene.layers {
            for shape in &layer.shapes {
                draw_shape(&mut frame, shape);
            }
        }

        vec![frame.into_geometry()]
    }
}

fn draw_shape(frame: &mut canvas::Frame, shape: &Shape) {
    match shape {
        Shape::Rect {
            x,
            y,
            w,
            h,
            radius,
            fill,
        } => {
            let path = canvas::Path::rounded_rectangle(
                Point::new(*x, *y),
                Size::new(*w, *h),
                (*radius).into(),
            );
            frame.fill(&path, to_fill(fill));
        }
        Shape::Ellipse {
            cx,
            cy,
            rx,
            ry,
            fill,
        } => {
            let path = to_path(&scene::ellipse_ops(*cx, *cy, *rx, *ry));
            frame.fill(&path, to_fill(fill));
        }
        Shape::Path { ops, fill, stroke } => {
            let path = to_path(ops);

            if let Some(fill) = fill {
                frame.fill(&path, to_fill(fill));
            }

            if let Some(stroke) = stroke {
                frame.stroke(&path, to_stroke(stroke));
            }
        }
    }
}

fn to_path(ops: &[PathOp]) -> canvas::Path {
    canvas::Path::new(|builder| {
        for op in ops {
            match op {
                PathOp::MoveTo(point) => builder.move_to(to_point(*point)),
                PathOp::LineTo(point) => builder.line_to(to_point(*point)),
                PathOp::QuadTo(control, point) => {
                    builder.quadratic_curve_to(to_point(*control), to_point(*point));
                }
                PathOp::CubicTo(first, second, point) => {
                    builder.bezier_curve_to(to_point(*first), to_point(*second), to_point(*point));
                }
                PathOp::Close => builder.close(),
            }
        }
    })
}

fn to_fill(fill: &Fill) -> canvas::Fill {
    match fill {
        Fill::Solid(color) => canvas::Fill::from(iced::Color::from(*color)),
        Fill::Linear { from, to, stops } => {
            let mut gradient = canvas::gradient::Linear::new(to_point(*from), to_point(*to));

            for (offset, color) in stops {
                gradient = gradient.add_stop(*offset, iced::Color::from(*color));
            }

            canvas::Fill::from(gradient)
        }
    }
}

fn to_stroke(stroke: &StrokeStyle) -> canvas::Stroke<'static> {
    canvas::Stroke {
        style: canvas::Style::Solid(iced::Color::from(stroke.color)),
        width: stroke.width,
        line_cap: canvas::LineCap::Round,
        line_join: canvas::LineJoin::Round,
        line_dash: canvas::LineDash {
            segments: &[],
            offset: 0,
        },
    }
}

fn to_point(point: scene::Pt) -> Point {
    Point::new(point.x, point.y)
}

/// Converts a theme colour into an iced colour.
///
/// Kept as a named helper for widget code that does not want to import [`Rgba`].
pub fn to_color(color: Rgba) -> Color {
    Color::from(color)
}
