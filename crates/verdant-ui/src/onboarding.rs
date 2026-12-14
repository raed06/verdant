//! The first-run wizard.
//!
//! The wizard replaces the calendar until the user has chosen a day window, named the
//! day's keystone and planted a first mission. It is a plain renderer: every string lives
//! in [`OnboardingView`], and the composition root owns the drafts and the use case.
//!
//! # Example
//!
//! ```no_run
//! use verdant_ui::onboarding::{OnboardingPage, OnboardingView};
//! use verdant_ui::theme::Theme;
//!
//! # fn view<'a>(wizard: &'a OnboardingView, theme: &'a Theme) -> iced::Element<'a, ()> {
//! let page = OnboardingPage::new(wizard, theme);
//! page.view().map(|_| ())
//! # }
//! ```

use iced::widget::{button, column, container, row, rule, space, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

use crate::theme::Theme;

/// Identifier of the keystone title input.
pub const KEYSTONE_INPUT_ID: &str = "onboarding-keystone";

/// Identifier of the first-mission title input.
pub const MISSION_INPUT_ID: &str = "onboarding-mission";

/// The wizard's three steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnboardingStep {
    /// Choose the reference window.
    Window,
    /// Name today's keystone.
    Keystone,
    /// Name the first mission.
    Mission,
}

impl OnboardingStep {
    /// Steps in display order.
    pub const ALL: [Self; 3] = [Self::Window, Self::Keystone, Self::Mission];

    /// Zero-based position in [`Self::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Self::Window => 0,
            Self::Keystone => 1,
            Self::Mission => 2,
        }
    }

    /// Step before this one, if any.
    pub const fn previous(self) -> Option<Self> {
        match self {
            Self::Window => None,
            Self::Keystone => Some(Self::Window),
            Self::Mission => Some(Self::Keystone),
        }
    }

    /// Step after this one, if any.
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Window => Some(Self::Keystone),
            Self::Keystone => Some(Self::Mission),
            Self::Mission => None,
        }
    }
}

/// User actions emitted by the wizard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnboardingMessage {
    /// Move the window start 30 minutes earlier.
    StartEarlier,
    /// Move the window start 30 minutes later.
    StartLater,
    /// Move the window end 30 minutes earlier.
    EndEarlier,
    /// Move the window end 30 minutes later.
    EndLater,
    /// Text typed into the keystone input.
    KeystoneChanged(String),
    /// Text typed into the first-mission input.
    MissionChanged(String),
    /// Return to the previous step.
    Back,
    /// Validate the current step and advance.
    Next,
    /// Write the wizard's answers and open the day.
    Finish,
}

/// Everything the wizard draws.
#[derive(Clone, Debug, PartialEq)]
pub struct OnboardingView {
    /// Product name.
    pub brand: String,
    /// Current step.
    pub step: OnboardingStep,
    /// "Step 1 of 3" line.
    pub progress: String,
    /// Heading of the current step.
    pub title: String,
    /// One calm sentence under the heading.
    pub body: String,
    /// Label above the window steppers.
    pub window_label: String,
    /// Start stepper label.
    pub start_label: String,
    /// Formatted start (`08:00`).
    pub start_value: String,
    /// End stepper label.
    pub end_label: String,
    /// Formatted end (`20:00`).
    pub end_value: String,
    /// Length of the window, already formatted.
    pub duration_label: String,
    /// Keystone input label.
    pub keystone_label: String,
    /// Keystone input placeholder.
    pub keystone_placeholder: String,
    /// Current keystone draft.
    pub keystone_value: String,
    /// Hint under the keystone input.
    pub keystone_hint: String,
    /// First-mission input label.
    pub mission_label: String,
    /// First-mission input placeholder.
    pub mission_placeholder: String,
    /// Current first-mission draft.
    pub mission_value: String,
    /// Hint under the first-mission input.
    pub mission_hint: String,
    /// Back button label.
    pub back: String,
    /// Primary button label; "Continue" or "Start the day".
    pub primary: String,
    /// Validation message, if the last attempt failed.
    pub error: Option<String>,
    /// Whether there is a previous step.
    pub can_go_back: bool,
    /// What pressing Enter in the active text field should do.
    pub submit: OnboardingMessage,
}

/// The first-run page.
#[derive(Clone, Copy, Debug)]
pub struct OnboardingPage<'a> {
    /// View model to draw.
    pub wizard: &'a OnboardingView,
    /// Active theme.
    pub theme: &'a Theme,
}

impl<'a> OnboardingPage<'a> {
    /// Builds the page.
    pub fn new(wizard: &'a OnboardingView, theme: &'a Theme) -> Self {
        Self { wizard, theme }
    }

    /// Renders the page.
    pub fn view(self) -> Element<'a, OnboardingMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;
        let radius = self.theme.radius;
        let wizard = self.wizard;

        let header = row![
            text(&wizard.brand)
                .size(typography.title)
                .color(palette.ink),
            space::horizontal(),
            text(&wizard.progress)
                .size(typography.caption)
                .color(palette.ink_muted),
        ]
        .align_y(Alignment::Center);

        let divider = rule::horizontal(1.0).style(move |_| rule::Style {
            color: palette.border.into(),
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
            snap: true,
        });

        let mut body = column![
            text(&wizard.title)
                .size(typography.display)
                .color(palette.ink),
            text(&wizard.body)
                .size(typography.body)
                .color(palette.ink_muted)
                .wrapping(text::Wrapping::Word),
        ]
        .spacing(spacing.sm);

        body = body.push(self.step_content());

        if let Some(error) = &wizard.error {
            body = body.push(
                text(error)
                    .size(typography.caption)
                    .color(palette.clay)
                    .wrapping(text::Wrapping::Word),
            );
        }

        body = body.push(self.actions());

        let card = container(body)
            .width(Length::Fill)
            .padding(Padding::from([spacing.xxl, spacing.xxl]))
            .style(move |_| container::Style {
                background: Some(Background::Color(palette.surface.into())),
                border: Border {
                    color: palette.border.into(),
                    width: 1.0,
                    radius: radius.lg.into(),
                },
                ..Default::default()
            });

        let content = column![header, divider, card]
            .spacing(spacing.xl)
            .max_width(760.0);

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([spacing.xxxl, spacing.xl]))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(palette.paper.into())),
                text_color: Some(palette.ink.into()),
                ..Default::default()
            })
            .into()
    }

    fn step_content(self) -> Element<'a, OnboardingMessage> {
        match self.wizard.step {
            OnboardingStep::Window => self.window_step(),
            OnboardingStep::Keystone => self.text_step(
                &self.wizard.keystone_label,
                &self.wizard.keystone_placeholder,
                &self.wizard.keystone_value,
                &self.wizard.keystone_hint,
                KEYSTONE_INPUT_ID,
                OnboardingMessage::KeystoneChanged,
            ),
            OnboardingStep::Mission => self.text_step(
                &self.wizard.mission_label,
                &self.wizard.mission_placeholder,
                &self.wizard.mission_value,
                &self.wizard.mission_hint,
                MISSION_INPUT_ID,
                OnboardingMessage::MissionChanged,
            ),
        }
    }

    fn window_step(self) -> Element<'a, OnboardingMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;
        let wizard = self.wizard;

        column![
            text(&wizard.window_label)
                .size(typography.caption)
                .color(palette.ink_muted),
            row![
                self.stepper(
                    &wizard.start_label,
                    &wizard.start_value,
                    OnboardingMessage::StartEarlier,
                    OnboardingMessage::StartLater,
                ),
                self.stepper(
                    &wizard.end_label,
                    &wizard.end_value,
                    OnboardingMessage::EndEarlier,
                    OnboardingMessage::EndLater,
                ),
            ]
            .spacing(spacing.xl)
            .align_y(Alignment::End),
            text(&wizard.duration_label)
                .size(typography.caption)
                .color(palette.ink_muted),
        ]
        .spacing(spacing.sm)
        .into()
    }

    fn text_step(
        self,
        label: &'a str,
        placeholder: &'a str,
        value: &'a str,
        hint: &'a str,
        id: &'static str,
        on_input: fn(String) -> OnboardingMessage,
    ) -> Element<'a, OnboardingMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;
        let radius = self.theme.radius;

        let input = text_input(placeholder, value)
            .id(id)
            .on_input(on_input)
            .on_submit(self.wizard.submit.clone())
            .padding(Padding::from([8.0, 10.0]))
            .size(typography.body)
            .style(move |_theme, _status| text_input::Style {
                background: Background::Color(palette.surface.into()),
                border: Border {
                    color: palette.border_strong.into(),
                    width: 1.0,
                    radius: radius.sm.into(),
                },
                icon: palette.ink_muted.into(),
                placeholder: palette.ink_muted.into(),
                value: palette.ink.into(),
                selection: palette.forest_light.with_alpha(90).into(),
            });

        column![
            text(label)
                .size(typography.caption)
                .color(palette.ink_muted),
            input,
            text(hint)
                .size(typography.caption)
                .color(palette.ink_muted)
                .wrapping(text::Wrapping::Word),
        ]
        .spacing(spacing.sm)
        .into()
    }

    fn stepper(
        self,
        label: &'a str,
        value: &'a str,
        minus: OnboardingMessage,
        plus: OnboardingMessage,
    ) -> Element<'a, OnboardingMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        column![
            text(label)
                .size(typography.caption)
                .color(palette.ink_muted),
            row![
                self.symbol_button("−", minus),
                container(
                    text(value)
                        .size(typography.body)
                        .color(palette.ink)
                        .font(iced::Font::MONOSPACE),
                )
                .padding(Padding::from([4.0, 4.0])),
                self.symbol_button("+", plus),
            ]
            .spacing(spacing.xs)
            .align_y(Alignment::Center),
        ]
        .spacing(2.0)
        .into()
    }

    fn actions(self) -> Element<'a, OnboardingMessage> {
        let spacing = self.theme.spacing;
        let wizard = self.wizard;

        let primary = self.primary_button(&wizard.primary, wizard.submit.clone());

        if wizard.can_go_back {
            row![
                self.secondary_button(&wizard.back, OnboardingMessage::Back),
                space::horizontal(),
                primary,
            ]
            .spacing(spacing.sm)
            .align_y(Alignment::Center)
            .into()
        } else {
            row![space::horizontal(), primary].into()
        }
    }

    fn primary_button(
        self,
        label: &'a str,
        message: OnboardingMessage,
    ) -> Element<'a, OnboardingMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        button(
            text(label)
                .size(self.theme.typography.body)
                .color(palette.surface),
        )
        .padding(Padding::from([9.0, 22.0]))
        .on_press(message)
        .style(move |_theme, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);

            button::Style {
                background: Some(Background::Color(if hovered {
                    palette.forest_light.into()
                } else {
                    palette.forest.into()
                })),
                text_color: palette.surface.into(),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: radius.sm.into(),
                },
                ..Default::default()
            }
        })
        .into()
    }

    fn secondary_button(
        self,
        label: &'a str,
        message: OnboardingMessage,
    ) -> Element<'a, OnboardingMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        button(
            text(label)
                .size(self.theme.typography.body)
                .color(palette.ink_muted),
        )
        .padding(Padding::from([8.0, 16.0]))
        .on_press(message)
        .style(move |_theme, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);

            button::Style {
                background: hovered.then(|| Background::Color(palette.surface_today.into())),
                text_color: if hovered {
                    palette.ink.into()
                } else {
                    palette.ink_muted.into()
                },
                border: Border {
                    color: palette.border.into(),
                    width: 1.0,
                    radius: radius.sm.into(),
                },
                ..Default::default()
            }
        })
        .into()
    }

    fn symbol_button(
        self,
        label: &'a str,
        message: OnboardingMessage,
    ) -> Element<'a, OnboardingMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        button(
            text(label)
                .size(self.theme.typography.caption)
                .color(palette.ink_muted),
        )
        .padding(Padding::from([2.0, 8.0]))
        .on_press(message)
        .style(move |_theme, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);

            button::Style {
                background: hovered.then(|| Background::Color(palette.surface_today.into())),
                text_color: if hovered {
                    palette.ink.into()
                } else {
                    palette.ink_muted.into()
                },
                border: Border {
                    color: palette.border.into(),
                    width: 1.0,
                    radius: radius.sm.into(),
                },
                ..Default::default()
            }
        })
        .into()
    }
}
