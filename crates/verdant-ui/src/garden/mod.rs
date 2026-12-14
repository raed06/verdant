//! The procedural garden: a pure scene model, parametric species and an iced adapter.
//!
//! The scene is renderer-agnostic on purpose. The week page draws one canvas per plot, but
//! the same [`scene::build_plot`] output can be rasterised offscreen for tests or cached
//! images.

pub mod canvas;
pub mod layout;
pub mod plants;
pub mod scene;

pub use canvas::PlotCanvas;
pub use scene::{
    bed_growth, build_day, build_plot, build_week, growth_for, weather_for, Bloom, DayInput, Scene,
    SceneInput, Shape, Weather, GROWTH_PER_BLOCK, MAX_COMPLETIONS,
};
