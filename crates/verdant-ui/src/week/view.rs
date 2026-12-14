//! Widget tree for the weekly garden page.

use iced::widget::{
    button, canvas, column, container, mouse_area, responsive, row, rule, space, stack, text,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Size};

use super::grid::{GridLayout, LABEL_GAP};
use super::{GuardianNoteView, WeekMessage, WeekView};
use crate::chrome::{Page, TopBar};
use crate::garden::{PlotCanvas, SceneInput};
use crate::guardian::{GuardianAnswer, GuardianView};
use crate::theme::{Lane, Theme};

/// Width of the guardian drawer.
const GUARDIAN_WIDTH: f32 = 360.0;

/// Reserved height for the week summary card.
const SUMMARY_HEIGHT: f32 = 130.0;

/// The weekly garden page.
///
/// The page borrows its view model and theme, so the composition root can keep them in
/// application state and rebuild the widgets every frame. It is `Copy` because it only
/// holds references and scalars, which lets helper methods return elements tied to `'a`.
#[derive(Clone, Copy, Debug)]
pub struct WeekPage<'a> {
    /// Week to draw.
    pub week: &'a WeekView,
    /// Active theme.
    pub theme: &'a Theme,
    /// Seconds since the window opened; drives ambient sway.
    pub time: f32,
    /// Disables sway and growth animation.
    pub reduced_motion: bool,
}

impl<'a> WeekPage<'a> {
    /// Builds a page from a view model and theme.
    pub fn new(week: &'a WeekView, theme: &'a Theme, time: f32, reduced_motion: bool) -> Self {
        Self {
            week,
            theme,
            time,
            reduced_motion,
        }
    }

    /// Renders the page.
    pub fn view(self) -> Element<'a, WeekMessage> {
        let paper = self.theme.palette.paper;
        let ink = self.theme.palette.ink;

        let content = column![self.header(), self.body()]
            .width(Length::Fill)
            .height(Length::Fill);

        let page: Element<'a, WeekMessage> = container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(paper.into())),
                text_color: Some(ink.into()),
                ..Default::default()
            })
            .into();

        if !self.week.guardian_open {
            return page;
        }

        // The drawer floats over the garden instead of shrinking it, so opening it does
        // not reflow the plots. The layer is transparent outside the card and does not
        // capture clicks, which keeps the page usable while the guardian speaks.
        let drawer = container(self.guardian_panel())
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([
                56.0 + self.theme.spacing.lg,
                self.theme.spacing.xl,
            ]))
            .align_x(Alignment::End)
            .align_y(Alignment::Start);

        stack![page, drawer].into()
    }

    fn guardian_panel(self) -> Element<'a, WeekMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let radius = self.theme.radius;
        let typography = self.theme.typography;

        let close = button(
            text(&self.week.guardian_close)
                .size(typography.caption)
                .color(palette.ink_muted),
        )
        .padding(Padding::from([2.0, 6.0]))
        .on_press(WeekMessage::CloseGuardian)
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
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: radius.sm.into(),
                },
                ..Default::default()
            }
        });

        let mut body = column![row![
            text(&self.week.guardian)
                .size(typography.body)
                .color(palette.ink),
            space::horizontal(),
            close,
        ]
        .width(Length::Fill)
        .align_y(Alignment::Center),]
        .spacing(spacing.sm);

        match &self.week.guardian_card {
            Some(card) => body = body.push(self.guardian_card(card)),
            None => {
                body = body.push(
                    text(&self.week.guardian_empty)
                        .size(typography.body)
                        .color(palette.ink_muted)
                        .wrapping(text::Wrapping::Word),
                );
            }
        }

        container(body)
            .width(Length::Fixed(GUARDIAN_WIDTH))
            .padding(Padding::from([spacing.lg, spacing.xl]))
            .style(move |_| container::Style {
                background: Some(Background::Color(palette.surface.into())),
                border: Border {
                    color: palette.border.into(),
                    width: 1.0,
                    radius: radius.lg.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn guardian_card(self, card: &'a GuardianView) -> Element<'a, WeekMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        column![
            text(&card.heading)
                .size(typography.caption)
                .color(palette.ink_muted),
            text(&card.message)
                .size(typography.body)
                .color(palette.ink)
                .wrapping(text::Wrapping::Word),
            self.guardian_primary(
                &card.accept,
                WeekMessage::AnswerGuardian(GuardianAnswer::Accept)
            ),
            row![
                self.guardian_secondary(
                    &card.dismiss,
                    WeekMessage::AnswerGuardian(GuardianAnswer::Dismiss)
                ),
                self.guardian_secondary(
                    &card.mute,
                    WeekMessage::AnswerGuardian(GuardianAnswer::Mute)
                ),
            ]
            .spacing(spacing.xs),
        ]
        .spacing(spacing.sm)
        .width(Length::Fill)
        .into()
    }

    fn guardian_primary(self, label: &'a str, message: WeekMessage) -> Element<'a, WeekMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        button(
            text(label)
                .size(self.theme.typography.body)
                .color(palette.surface),
        )
        .width(Length::Fill)
        .padding(Padding::from([8.0, 12.0]))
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
                    radius: radius.md.into(),
                },
                ..Default::default()
            }
        })
        .into()
    }

    fn guardian_secondary(self, label: &'a str, message: WeekMessage) -> Element<'a, WeekMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        button(
            text(label)
                .size(self.theme.typography.caption)
                .color(palette.ink_muted),
        )
        .width(Length::Fill)
        .padding(Padding::from([6.0, 8.0]))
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

    fn header(self) -> Element<'a, WeekMessage> {
        TopBar {
            brand: &self.week.brand,
            title: &self.week.title,
            subtitle: &self.week.range,
            keystone: self.week.keystone.as_ref(),
            buffer: &self.week.buffer,
            guardian: &self.week.guardian,
            day_tab: &self.week.day_tab,
            garden_tab: &self.week.garden_tab,
            active: Page::Garden,
        }
        .view(
            self.theme,
            WeekMessage::OpenDay(self.week.today.min(6)),
            WeekMessage::OpenGarden,
            WeekMessage::Guardian,
        )
    }

    fn body(self) -> Element<'a, WeekMessage> {
        let spacing = self.theme.spacing;

        container(responsive(move |size| self.body_content(size)))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([spacing.xl, spacing.xxl]))
            .into()
    }

    fn body_content(self, available: Size) -> Element<'a, WeekMessage> {
        let spacing = self.theme.spacing;

        // The 2×4 fallback already fills a short window; the summary and footer would
        // crowd it out, so the narrow page is the garden alone.
        let show_summary = available.width >= 900.0 && available.height >= 560.0;
        let footer_height = if show_summary {
            20.0 + spacing.xl * 2.0
        } else {
            0.0
        };
        let summary_height = if show_summary {
            SUMMARY_HEIGHT + spacing.xl
        } else {
            0.0
        };
        let grid_height = (available.height - footer_height - summary_height).max(160.0);
        let layout = GridLayout::compute(Size::new(available.width, grid_height), spacing.md);
        let input = self.week.scene_input(self.time, self.reduced_motion);

        let mut rows = column![]
            .spacing(layout.gap)
            .width(Length::Fill)
            .align_x(Alignment::Center);

        let mut index = 0;
        for count in &layout.rows {
            let mut line = row![].spacing(layout.gap).align_y(Alignment::Start);

            for _ in 0..*count {
                line = line.push(self.plot_cell(&input, index, layout.cell));
                index += 1;
            }

            rows = rows.push(
                container(line)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            );
        }

        if show_summary {
            // Centre the garden and its summary in the body, but keep the footer on the
            // floor so the page has a base instead of a floating stripe of plants.
            let main = column![rows, self.summary(false)]
                .spacing(spacing.xl)
                .width(Length::Fill);

            column![
                container(main)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(Alignment::Center),
                self.legend(),
            ]
            .spacing(spacing.xl)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            container(rows)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(Alignment::Center)
                .into()
        }
    }

    fn summary(self, narrow: bool) -> Element<'a, WeekMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;
        let radius = self.theme.radius;
        let summary = &self.week.summary;

        let mut stats = row![].spacing(spacing.xxl).align_y(Alignment::Center);
        for (lane, total) in Lane::ALL.iter().zip(summary.lanes.iter()) {
            let color = self.theme.lane_color(*lane);
            let dot = container(space::Space::new().width(8.0).height(8.0)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(color.into())),
                    border: Border {
                        radius: radius.pill.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            });

            stats = stats.push(
                row![
                    dot,
                    column![
                        text(&total.value).size(typography.title).color(palette.ink),
                        text(&total.label)
                            .size(typography.caption)
                            .color(palette.ink_muted),
                    ]
                    .spacing(0.0),
                ]
                .spacing(spacing.xs)
                .align_y(Alignment::Center),
            );
        }

        let left = column![
            text(&summary.title)
                .size(typography.caption)
                .color(palette.ink_muted),
            stats,
        ]
        .spacing(spacing.sm);

        let content: Element<'a, WeekMessage> = match &summary.note {
            Some(note) if narrow => column![
                left,
                note_divider(palette.border),
                self.guardian_note(note, true),
            ]
            .spacing(spacing.md)
            .into(),
            Some(note) => row![
                left,
                space::horizontal(),
                summary_divider(palette.border, radius.sm),
                self.guardian_note(note, false),
            ]
            .spacing(spacing.xl)
            .align_y(Alignment::Center)
            .into(),
            None => left.into(),
        };

        container(content)
            .width(Length::Fill)
            .padding(Padding::from([spacing.lg, spacing.xl]))
            .style(move |_| container::Style {
                background: Some(Background::Color(palette.surface.into())),
                border: Border {
                    color: palette.border.into(),
                    width: 1.0,
                    radius: radius.lg.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn guardian_note(self, note: &'a GuardianNoteView, narrow: bool) -> Element<'a, WeekMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        let name = row![
            container(space::Space::new().width(6.0).height(6.0)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(palette.clay.into())),
                    border: Border {
                        radius: 99.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            },),
            text(note.name.clone())
                .size(typography.caption)
                .color(palette.clay),
        ]
        .spacing(spacing.xs)
        .align_y(Alignment::Center);

        let body = text(note.text.clone())
            .size(typography.caption)
            .color(palette.ink_muted)
            .width(if narrow {
                Length::Fill
            } else {
                Length::Fixed(520.0)
            })
            .wrapping(text::Wrapping::Word);

        column![name, body]
            .spacing(spacing.xs)
            .width(if narrow {
                Length::Fill
            } else {
                Length::Fixed(520.0)
            })
            .into()
    }

    fn plot_cell(self, input: &SceneInput, index: usize, cell: Size) -> Element<'a, WeekMessage> {
        let palette = &self.theme.palette;
        let typography = self.theme.typography;
        let day = &self.week.days[index];
        let today = index == self.week.today.min(6);

        let label_color = if today {
            palette.clay
        } else {
            palette.ink_muted
        };

        // Keep the weekday and its date together. Pushing the date to the far edge of a
        // plot reads as a floating number next to the following weekday.
        let label = row![
            text(&day.label).size(typography.caption).color(label_color),
            text(&day.date).size(typography.caption).color(label_color),
        ]
        .spacing(self.theme.spacing.xs)
        .width(Length::Fixed(cell.width))
        .align_y(Alignment::Center);

        let plot = canvas(PlotCanvas {
            input: input.clone(),
            day: index,
            theme: &self.theme.palette,
        })
        .width(Length::Fixed(cell.width))
        .height(Length::Fixed(cell.height));

        let cell = column![label, plot]
            .spacing(LABEL_GAP)
            .width(Length::Fixed(cell.width));

        mouse_area(cell)
            .on_press(WeekMessage::OpenDay(index))
            .interaction(iced::mouse::Interaction::Pointer)
            .into()
    }

    fn legend(self) -> Element<'a, WeekMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;
        let radius = self.theme.radius;

        let mut items = row![].spacing(spacing.lg).align_y(Alignment::Center);

        for (lane, label) in Lane::ALL.iter().zip(self.week.legend.iter()) {
            let color = self.theme.lane_color(*lane);

            let dot = container(space::Space::new().width(8.0).height(8.0)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(color.into())),
                    border: Border {
                        radius: radius.pill.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            });

            items = items.push(
                row![
                    dot,
                    text(label)
                        .size(typography.caption)
                        .color(palette.ink_muted)
                ]
                .spacing(spacing.xs)
                .align_y(Alignment::Center),
            );
        }

        row![
            items,
            space::horizontal(),
            text(&self.week.hint)
                .size(typography.caption)
                .color(palette.ink_muted),
        ]
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .into()
    }
}

fn note_divider(color: crate::theme::Rgba) -> Element<'static, WeekMessage> {
    rule::horizontal(1.0)
        .style(move |_| rule::Style {
            color: color.into(),
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
            snap: true,
        })
        .into()
}

fn summary_divider(color: crate::theme::Rgba, radius: f32) -> Element<'static, WeekMessage> {
    container(space::Space::new().width(1.0).height(56.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(color.into())),
            border: Border {
                radius: radius.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}
