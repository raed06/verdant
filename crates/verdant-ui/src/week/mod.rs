//! The weekly garden page and its view models.
//!
//! The page owns no domain state. It receives a [`WeekView`] built by `verdant-app` (or by
//! the demo composition root until that crate lands) and renders it with the garden scene.
//! Every visible string comes from the view model so Fluent can supply it later.
//!
//! # Layout
//!
//! - A 56 px header with the brand, the week, the keystone, the buffer meter, the guardian
//!   button and the Day/Garden switch.
//! - A centred garden grid: seven plots in one row when there is room, otherwise a 2×4
//!   fallback whose last row is centred.
//! - A legend pinned to the bottom, so a tall window reads as a page instead of a floating
//!   row of plots.
//!
//! # Example
//!
//! ```no_run
//! use verdant_ui::theme::Theme;
//! use verdant_ui::week::{WeekPage, WeekView};
//!
//! # fn view<'a>(
//! #     week: &'a WeekView,
//! #     theme: &'a Theme,
//! #     time: f32,
//! # ) -> iced::Element<'a, ()> {
//! let page = WeekPage::new(week, theme, time, false);
//! page.view().map(|_| ())
//! # }
//! ```

mod grid;
mod view;

pub use grid::{GridLayout, PLOT_ASPECT};
pub use view::WeekPage;

use crate::chrome::{BufferView, KeystoneView};
use crate::garden::{DayInput, SceneInput};
use crate::guardian::{GuardianAnswer, GuardianView};

/// One day as the week page sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct DayView {
    /// Short weekday label supplied by i18n ("Mon", "lun", …).
    pub label: String,
    /// Day of the month, already formatted.
    pub date: String,
    /// Garden input for the day.
    pub input: DayInput,
}

/// One lane's total in the week summary.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneTotalView {
    /// Localized lane name ("Focus", "Enfoque", …).
    pub label: String,
    /// Formatted total ("19").
    pub value: String,
}

/// A guardian sentence shown in the week summary.
#[derive(Clone, Debug, PartialEq)]
pub struct GuardianNoteView {
    /// Guardian name from config ("Hortelado" by default).
    pub name: String,
    /// One calm observation about the week.
    pub text: String,
}

/// A short, quiet summary below the garden.
#[derive(Clone, Debug, PartialEq)]
pub struct WeekSummaryView {
    /// Small title ("This week").
    pub title: String,
    /// Totals in [`crate::theme::Lane::ALL`] order.
    pub lanes: [LaneTotalView; 3],
    /// Optional guardian observation.
    pub note: Option<GuardianNoteView>,
}

/// A complete week, Monday first.
#[derive(Clone, Debug, PartialEq)]
pub struct WeekView {
    /// Product name, kept in the view model so a future rebrand is data.
    pub brand: String,
    /// Week title ("Week 47").
    pub title: String,
    /// Date range ("16 – 22 November").
    pub range: String,
    /// Seven days, Monday first.
    pub days: [DayView; 7],
    /// Index of today's plot.
    pub today: usize,
    /// Deterministic garden seed for the week.
    pub seed: u64,
    /// Buffer meter.
    pub buffer: BufferView,
    /// Keystone mission, if one is set.
    pub keystone: Option<KeystoneView>,
    /// Quiet summary below the garden.
    pub summary: WeekSummaryView,
    /// Guardian button label.
    pub guardian: String,
    /// Whether the guardian drawer is open.
    pub guardian_open: bool,
    /// The suggestion waiting for an answer, if any.
    pub guardian_card: Option<GuardianView>,
    /// Copy shown when the drawer is open and the guardian is quiet.
    pub guardian_empty: String,
    /// Close button label.
    pub guardian_close: String,
    /// Day tab label.
    pub day_tab: String,
    /// Garden tab label.
    pub garden_tab: String,
    /// Legend labels in [`crate::theme::Lane::ALL`] order.
    pub legend: [String; 3],
    /// One short hint under the grid.
    pub hint: String,
}

impl WeekView {
    /// Builds the scene input shared by the seven plot canvases.
    pub fn scene_input(&self, time: f32, reduced_motion: bool) -> SceneInput {
        SceneInput {
            seed: self.seed,
            days: std::array::from_fn(|index| self.days[index].input.clone()),
            time,
            reduced_motion,
            today: self.today.min(6),
            bloom: None,
        }
    }
}

/// Messages emitted by the week page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WeekMessage {
    /// Open the day page for a plot.
    OpenDay(usize),
    /// Stay on the garden page, or return to it.
    OpenGarden,
    /// Toggle the guardian drawer.
    Guardian,
    /// Close the guardian drawer without answering.
    CloseGuardian,
    /// Answer the waiting guardian suggestion.
    AnswerGuardian(GuardianAnswer),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::garden::Weather;

    fn week() -> WeekView {
        WeekView {
            brand: "Verdant".to_owned(),
            title: "Week 47".to_owned(),
            range: "16 – 22 November".to_owned(),
            days: std::array::from_fn(|index| DayView {
                label: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][index].to_owned(),
                date: (16 + index).to_string(),
                input: DayInput::new([index as u8, 0, 0], false, Weather::Sunny),
            }),
            today: 3,
            seed: 7,
            buffer: BufferView {
                label: "Buffer".to_owned(),
                value: "38%".to_owned(),
                ratio: 0.38,
            },
            keystone: None,
            summary: WeekSummaryView {
                title: "This week".to_owned(),
                lanes: [
                    LaneTotalView {
                        label: "Focus".to_owned(),
                        value: "12".to_owned(),
                    },
                    LaneTotalView {
                        label: "Shallow".to_owned(),
                        value: "4".to_owned(),
                    },
                    LaneTotalView {
                        label: "Rest".to_owned(),
                        value: "2".to_owned(),
                    },
                ],
                note: None,
            },
            guardian: "Hortelado".to_owned(),
            guardian_open: false,
            guardian_card: None,
            guardian_empty: "Quiet for now.".to_owned(),
            guardian_close: "Close".to_owned(),
            day_tab: "Day".to_owned(),
            garden_tab: "Garden".to_owned(),
            legend: ["Focus".to_owned(), "Shallow".to_owned(), "Rest".to_owned()],
            hint: "Select a plot to open its day.".to_owned(),
        }
    }

    #[test]
    fn scene_input_mirrors_the_view() {
        let week = week();
        let input = week.scene_input(1.5, true);

        assert_eq!(input.seed, 7);
        assert_eq!(input.today, 3);
        assert!(input.reduced_motion);
        assert_eq!(input.time, 1.5);
        assert_eq!(input.days[4].completions, [4, 0, 0]);
        assert!(input.bloom.is_none());
    }

    #[test]
    fn today_is_clamped_to_a_real_plot() {
        let mut week = week();
        week.today = 42;

        assert_eq!(week.scene_input(0.0, false).today, 6);
    }
}
