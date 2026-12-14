//! Shared page chrome: the 56 px top bar and the view models it shows.
//!
//! Both pages use the same bar so the brand, the buffer meter, the guardian and the
//! Day/Garden switch never drift apart. The bar is generic over the page message: each
//! page passes its own constructors and iced maps them into the application message.

use iced::widget::{button, column, container, progress_bar, responsive, row, rule, space, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

use crate::theme::Theme;

/// The two top-level pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// The day timeline.
    Day,
    /// The weekly garden.
    Garden,
}

/// The buffer meter in the header.
#[derive(Clone, Debug, PartialEq)]
pub struct BufferView {
    /// Meter label ("Buffer").
    pub label: String,
    /// Formatted value ("38%").
    pub value: String,
    /// Filled fraction, clamped to `0.0..=1.0` when drawn.
    pub ratio: f32,
}

/// The keystone chip in the header.
#[derive(Clone, Debug, PartialEq)]
pub struct KeystoneView {
    /// Small label ("Keystone").
    pub label: String,
    /// Mission title, shortened by the app if it is long.
    pub title: String,
}

/// The 56 px bar at the top of every page.
#[derive(Clone, Copy, Debug)]
pub struct TopBar<'a> {
    /// Product name, kept in the view model so a future rebrand is data.
    pub brand: &'a str,
    /// Week or day title.
    pub title: &'a str,
    /// Secondary line, hidden when the window is narrow.
    pub subtitle: &'a str,
    /// Keystone mission, if one is set.
    pub keystone: Option<&'a KeystoneView>,
    /// Buffer meter.
    pub buffer: &'a BufferView,
    /// Guardian button label.
    pub guardian: &'a str,
    /// Label of the day tab.
    pub day_tab: &'a str,
    /// Label of the garden tab.
    pub garden_tab: &'a str,
    /// Page currently shown.
    pub active: Page,
}

impl<'a> TopBar<'a> {
    /// Renders the bar.
    ///
    /// The three messages are cloned into the responsive closure, so they must be cheap to
    /// clone. [`crate::week::WeekMessage`] and [`crate::day::DayMessage`] are small enums.
    pub fn view<Message>(
        self,
        theme: &'a Theme,
        on_day: Message,
        on_garden: Message,
        on_guardian: Message,
    ) -> Element<'a, Message>
    where
        Message: Clone + 'a,
    {
        let spacing = theme.spacing;
        let surface = theme.palette.surface;

        let bar = responsive(move |size| {
            self.content(
                theme,
                size.width < 900.0,
                on_day.clone(),
                on_garden.clone(),
                on_guardian.clone(),
            )
        });

        let header = container(bar)
            .width(Length::Fill)
            .height(Length::Fixed(56.0))
            .padding(Padding::from([0.0, spacing.xl]))
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(surface.into())),
                ..Default::default()
            });

        let border = theme.palette.border;
        let line = rule::horizontal(1.0).style(move |_| rule::Style {
            color: border.into(),
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
            snap: true,
        });

        column![header, line].into()
    }

    fn content<Message>(
        self,
        theme: &'a Theme,
        narrow: bool,
        on_day: Message,
        on_garden: Message,
        on_guardian: Message,
    ) -> Element<'a, Message>
    where
        Message: Clone + 'a,
    {
        let spacing = theme.spacing;
        let palette = &theme.palette;
        let typography = theme.typography;

        let brand = text(self.brand).size(typography.title).color(palette.ink);

        let mut title =
            column![text(self.title).size(typography.body).color(palette.ink)].spacing(1.0);

        if !narrow {
            title = title.push(
                text(self.subtitle)
                    .size(typography.caption)
                    .color(palette.ink_muted),
            );
        }

        let mut right = row![].spacing(spacing.md).align_y(Alignment::Center);

        if !narrow {
            if let Some(keystone) = self.keystone {
                right = right.push(keystone_chip(keystone, theme));
            }
        }

        right = right
            .push(buffer_meter(self.buffer, theme))
            .push(guardian_button(self.guardian, theme, on_guardian))
            .push(tabs(self, theme, on_day, on_garden));

        let divider = rule::vertical(1.0).style(move |_| rule::Style {
            color: palette.border.into(),
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
            snap: true,
        });

        row![brand, divider, title, space::horizontal(), right]
            .spacing(spacing.lg)
            .align_y(Alignment::Center)
            .into()
    }
}

fn keystone_chip<'a, Message: 'a>(
    keystone: &'a KeystoneView,
    theme: &'a Theme,
) -> Element<'a, Message> {
    let palette = &theme.palette;
    let typography = theme.typography;
    let radius = theme.radius;

    container(
        row![
            text(&keystone.label)
                .size(typography.caption)
                .color(palette.clay),
            text(&keystone.title)
                .size(typography.caption)
                .color(palette.ink)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(theme.spacing.xs)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([4.0, 10.0]))
    .max_width(280.0)
    .clip(true)
    .style(move |_| container::Style {
        background: Some(Background::Color(palette.clay.with_alpha(22).into())),
        border: Border {
            color: palette.clay.with_alpha(70).into(),
            width: 1.0,
            radius: radius.pill.into(),
        },
        ..Default::default()
    })
    .into()
}

fn buffer_meter<'a, Message: 'a>(buffer: &'a BufferView, theme: &'a Theme) -> Element<'a, Message> {
    let spacing = theme.spacing;
    let palette = &theme.palette;
    let typography = theme.typography;
    let radius = theme.radius;

    let bar = progress_bar(0.0..=1.0, buffer.ratio.clamp(0.0, 1.0))
        .length(Length::Fixed(72.0))
        .girth(Length::Fixed(6.0))
        .style(move |_| progress_bar::Style {
            background: Background::Color(palette.border.into()),
            bar: Background::Color(palette.moss.into()),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: radius.pill.into(),
            },
        });

    row![
        text(&buffer.label)
            .size(typography.caption)
            .color(palette.ink_muted),
        bar,
        text(&buffer.value)
            .size(typography.caption)
            .color(palette.ink),
    ]
    .spacing(spacing.xs)
    .align_y(Alignment::Center)
    .into()
}

fn guardian_button<'a, Message: Clone + 'a>(
    label: &'a str,
    theme: &'a Theme,
    message: Message,
) -> Element<'a, Message> {
    let palette = &theme.palette;
    let typography = theme.typography;
    let radius = theme.radius;

    button(
        text(label)
            .size(typography.caption)
            .color(palette.ink_muted),
    )
    .padding(Padding::from([5.0, 10.0]))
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
                radius: radius.pill.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

fn tabs<'a, Message: Clone + 'a>(
    bar: TopBar<'a>,
    theme: &'a Theme,
    on_day: Message,
    on_garden: Message,
) -> Element<'a, Message> {
    let palette = &theme.palette;
    let radius = theme.radius;

    let garden = tab(bar.garden_tab, bar.active == Page::Garden, theme, on_garden);
    let day = tab(bar.day_tab, bar.active == Page::Day, theme, on_day);

    container(row![garden, day].spacing(2.0))
        .padding(2.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(palette.paper.into())),
            border: Border {
                color: palette.border.into(),
                width: 1.0,
                radius: radius.pill.into(),
            },
            ..Default::default()
        })
        .into()
}

fn tab<'a, Message: Clone + 'a>(
    label: &'a str,
    active: bool,
    theme: &'a Theme,
    message: Message,
) -> Element<'a, Message> {
    let palette = &theme.palette;
    let typography = theme.typography;
    let radius = theme.radius;

    button(text(label).size(typography.caption).color(if active {
        palette.forest
    } else {
        palette.ink_muted
    }))
    .padding(Padding::from([4.0, 10.0]))
    .on_press(message)
    .style(move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);

        button::Style {
            background: if active {
                Some(Background::Color(palette.surface.into()))
            } else {
                hovered.then(|| Background::Color(palette.surface_today.into()))
            },
            text_color: if active {
                palette.forest.into()
            } else if hovered {
                palette.ink.into()
            } else {
                palette.ink_muted.into()
            },
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: radius.pill.into(),
            },
            ..Default::default()
        }
    })
    .into()
}
