//! Verdant's interface layer, built with iced.
//!
//! This crate owns the design system, the procedural garden and the screens. It holds no
//! business rules: it receives plain view models from `verdant-app` (when that crate lands)
//! and turns them into widgets.
//!
//! # Structure
//!
//! - [`theme`] — semantic colours, spacing, radii, motion and type scale.
//! - [`chrome`] — the shared top bar, buffer meter, keystone chip and page switch.
//! - [`guardian`] — the card and answers shared by the day and week drawers.
//! - [`garden`] — pure scene model, species and the iced canvas adapter.
//! - [`week`] — the weekly garden page and its view models.
//! - [`day`] — the Plan/Actual timeline, hour axis and drawer.
//! - [`onboarding`] — the three-step first-run wizard.
//!
//! # Example
//!
//! ```no_run
//! use verdant_ui::theme::Theme;
//! use verdant_ui::week::WeekPage;
//!
//! # fn view<'a>(
//! #     week: &'a verdant_ui::week::WeekView,
//! #     theme: &'a Theme,
//! # ) -> iced::Element<'a, ()> {
//! let page = WeekPage::new(week, theme, 0.0, false);
//! page.view().map(|_| ())
//! # }
//! ```
//!
//! ## License
//!
//! SPDX-License-Identifier: MIT OR Apache-2.0

pub mod chrome;
pub mod day;
pub mod garden;
pub mod guardian;
pub mod onboarding;
pub mod theme;
pub mod week;

pub use theme::Theme;
