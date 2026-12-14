//! Widget tree for the day page.

use iced::widget::{
    button, canvas, column, container, mouse_area, responsive, row, rule, scrollable, space, stack,
    text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Padding, Point, Rectangle, Size,
};

use super::drag::{BlockDrag, DragBlock, MIN_RENDERED_HEIGHT};
use super::timeline::{
    TimelineLayout, AXIS_WIDTH, DEFAULT_HOUR_HEIGHT, DRAWER_WIDTH, MINUTES_PER_DAY,
};
use super::{
    BlockKind, BlockView, CaptureView, DayMessage, DayView, DrawerTab, EditorView, GuardianAnswer,
    GuardianView, NewBlockView, PaletteView, PendingPlanView, PromotionView, ShortcutSheetView,
    ShutdownView,
};
use crate::chrome::{Page, TopBar};
use crate::theme::{Rgba, Theme};

/// Identifier of the scrollable timeline, used by the composition root to scroll it to the
/// working hours when the page opens.
pub const TIMELINE_SCROLL_ID: &str = "day-timeline";

/// Identifier of the backlog capture input, used by Tab traversal and focus.
pub const CAPTURE_INPUT_ID: &str = "day-capture";

/// Identifier of the shutdown note input, used by Tab traversal and focus.
pub const SHUTDOWN_NOTE_INPUT_ID: &str = "day-shutdown-note";

/// Identifier of the new-block title input, used to focus it when the form opens.
pub const EDITOR_TITLE_INPUT_ID: &str = "day-editor-title";

/// Identifier of the command palette input, used to focus it when the palette opens.
pub const PALETTE_INPUT_ID: &str = "day-palette";

/// Height of the Plan/Actual column headers above the scrollable.
const COLUMN_HEADER_HEIGHT: f32 = 46.0;

/// The day page.
///
/// It borrows its view model and theme, so the composition root can keep them in application
/// state and rebuild the widgets every frame.
#[derive(Clone, Copy, Debug)]
pub struct DayPage<'a> {
    /// Day to draw.
    pub day: &'a DayView,
    /// Active theme.
    pub theme: &'a Theme,
    /// Vertical zoom, in pixels per hour.
    pub hour_height: f32,
}

impl<'a> DayPage<'a> {
    /// Builds a page at the default zoom.
    pub fn new(day: &'a DayView, theme: &'a Theme) -> Self {
        Self {
            day,
            theme,
            hour_height: DEFAULT_HOUR_HEIGHT,
        }
    }

    /// Sets the vertical zoom, clamped by [`TimelineLayout`].
    pub fn with_hour_height(mut self, hour_height: f32) -> Self {
        self.hour_height = hour_height;
        self
    }

    /// Renders the page.
    pub fn view(self) -> Element<'a, DayMessage> {
        let paper = self.theme.palette.paper;
        let ink = self.theme.palette.ink;

        let content = column![self.header(), self.body()]
            .width(Length::Fill)
            .height(Length::Fill);

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(paper.into())),
                text_color: Some(ink.into()),
                ..Default::default()
            })
            .into()
    }

    fn header(self) -> Element<'a, DayMessage> {
        TopBar {
            brand: &self.day.brand,
            title: &self.day.title,
            subtitle: &self.day.subtitle,
            keystone: self.day.keystone.as_ref(),
            buffer: &self.day.buffer,
            guardian: &self.day.guardian,
            day_tab: &self.day.day_tab,
            garden_tab: &self.day.garden_tab,
            active: Page::Day,
        }
        .view(
            self.theme,
            DayMessage::OpenDay,
            DayMessage::OpenGarden,
            DayMessage::Guardian,
        )
    }

    fn body(self) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;

        container(responsive(move |size| self.body_content(size)))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([spacing.xl, spacing.xxl]))
            .into()
    }

    fn body_content(self, available: Size) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let layout = TimelineLayout::new(self.hour_height);
        let narrow = available.width < 900.0;

        let timeline = self.timeline(layout);

        let content: Element<'a, DayMessage> = if narrow {
            // The drawer cannot dock, so a compact strip above the timeline opens it as an
            // overlay. The timeline keeps the full width until the user asks for a pane.
            column![
                row![space::horizontal(), self.drawer_launcher()]
                    .width(Length::Fill)
                    .align_y(Alignment::Center),
                timeline,
            ]
            .spacing(spacing.sm)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            row![timeline, self.drawer(false)]
                .spacing(spacing.xl)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };

        let mut page = column![].spacing(spacing.lg).height(Length::Fill);

        if let Some(pending) = &self.day.pending_plan {
            page = page.push(self.pending_plan(pending));
        }

        page = page.push(content);

        if narrow && self.day.drawer_open {
            // The sheet sits above the page and is transparent outside the card, so the
            // timeline stays readable and clickable around it.
            stack![
                page,
                container(self.drawer(true))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::End)
                    .align_y(Alignment::Start),
            ]
            .into()
        } else {
            page.into()
        }
    }

    fn pending_plan(self, pending: &'a PendingPlanView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        container(
            row![
                text(&pending.message)
                    .size(self.theme.typography.body)
                    .color(palette.ink)
                    .wrapping(text::Wrapping::Word)
                    .width(Length::Fill),
                self.pill(&pending.confirm, true, DayMessage::ConfirmMorning),
                self.pill(&pending.edit, false, DayMessage::DismissDraft),
            ]
            .spacing(spacing.sm)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .padding(Padding::from([spacing.sm, spacing.md]))
        .style(move |_| container::Style {
            background: Some(Background::Color(palette.surface_today.into())),
            border: Border {
                color: palette.border.into(),
                width: 1.0,
                radius: radius.md.into(),
            },
            ..Default::default()
        })
        .into()
    }

    fn timeline(self, layout: TimelineLayout) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;

        let plan = self.column(layout, true);
        let actual = self.column(layout, false);
        let axis = self.axis(layout);

        let border = palette.border;
        let divider = move || {
            rule::vertical(1.0).style(move |_| rule::Style {
                color: border.into(),
                radius: 0.0.into(),
                fill_mode: rule::FillMode::Full,
                snap: true,
            })
        };

        let headers = row![
            container(space::Space::new())
                .width(Length::Fixed(AXIS_WIDTH))
                .height(Length::Fixed(COLUMN_HEADER_HEIGHT)),
            divider(),
            self.column_header(&self.day.plan_label, &self.day.plan_hint),
            divider(),
            self.actual_header(),
        ]
        .width(Length::Fill)
        .height(Length::Fixed(COLUMN_HEADER_HEIGHT));

        let header_rule = rule::horizontal(1.0).style(move |_| rule::Style {
            color: palette.border.into(),
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
            snap: true,
        });

        let content = row![axis, divider(), plan, divider(), actual]
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Start);

        let body = scrollable(content)
            .id(iced::widget::Id::new(TIMELINE_SCROLL_ID))
            .width(Length::Fill)
            .height(Length::Fill)
            .on_scroll(|viewport| {
                DayMessage::TimelineScrolled(viewport.absolute_offset().y.max(0.0).round() as u32)
            })
            .style(move |_theme, status| {
                let hovered = matches!(status, scrollable::Status::Hovered { .. });
                let scroller = scrollable::Scroller {
                    background: Background::Color(if hovered {
                        palette.border_strong.into()
                    } else {
                        palette.border.into()
                    }),
                    border: Border {
                        radius: 99.0.into(),
                        ..Default::default()
                    },
                };

                scrollable::Style {
                    container: container::Style::default(),
                    vertical_rail: scrollable::Rail {
                        background: None,
                        border: Border::default(),
                        scroller,
                    },
                    horizontal_rail: scrollable::Rail {
                        background: None,
                        border: Border::default(),
                        scroller: scrollable::Scroller {
                            background: Background::Color(Color::TRANSPARENT),
                            border: Border::default(),
                        },
                    },
                    gap: None,
                    auto_scroll: scrollable::AutoScroll {
                        background: Background::Color(Color::TRANSPARENT),
                        border: Border::default(),
                        shadow: iced::Shadow::default(),
                        icon: Color::TRANSPARENT,
                    },
                }
            });

        column![headers, header_rule, body]
            .spacing(0.0)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn column_header(self, label: &'a str, hint: &'a str) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        container(
            column![
                text(label).size(typography.body).color(palette.ink),
                text(hint).size(typography.caption).color(palette.ink_muted),
            ]
            .spacing(1.0),
        )
        .width(Length::Fill)
        .height(Length::Fixed(COLUMN_HEADER_HEIGHT))
        .padding(Padding::from([0.0, spacing.sm]))
        .align_y(Alignment::Center)
        .into()
    }

    fn actual_header(self) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        container(
            row![
                column![
                    text(&self.day.actual_label)
                        .size(typography.body)
                        .color(palette.ink),
                    text(&self.day.actual_hint)
                        .size(typography.caption)
                        .color(palette.ink_muted),
                ]
                .spacing(1.0)
                .width(Length::Fill),
                self.zoom_controls(),
            ]
            .spacing(spacing.sm)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fixed(COLUMN_HEADER_HEIGHT))
        .padding(Padding::from([0.0, spacing.sm]))
        .align_y(Alignment::Center)
        .into()
    }

    fn zoom_controls(self) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        row![
            self.zoom_button("−", DayMessage::ZoomOut, self.day.zoom.can_zoom_out),
            container(
                text(&self.day.zoom.label)
                    .size(typography.caption)
                    .color(palette.ink_muted),
            )
            .width(Length::Fixed(42.0))
            .align_x(Alignment::Center),
            self.zoom_button("+", DayMessage::ZoomIn, self.day.zoom.can_zoom_in),
        ]
        .spacing(spacing.xxs)
        .align_y(Alignment::Center)
        .into()
    }

    fn zoom_button(
        self,
        label: &'a str,
        message: DayMessage,
        enabled: bool,
    ) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        let mut control = button(
            text(label)
                .size(self.theme.typography.caption)
                .color(palette.ink_muted),
        )
        .padding(Padding::from([2.0, 7.0]))
        .style(move |_theme, status| {
            let disabled = matches!(status, button::Status::Disabled);
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);

            button::Style {
                background: (hovered && !disabled)
                    .then(|| Background::Color(palette.surface_today.into())),
                text_color: if disabled {
                    palette.ink_muted.with_alpha(90).into()
                } else if hovered {
                    palette.ink.into()
                } else {
                    palette.ink_muted.into()
                },
                border: Border {
                    color: if disabled {
                        palette.border.with_alpha(90).into()
                    } else {
                        palette.border.into()
                    },
                    width: 1.0,
                    radius: radius.sm.into(),
                },
                ..Default::default()
            }
        });

        if enabled {
            control = control.on_press(message);
        }

        control.into()
    }

    fn axis(self, layout: TimelineLayout) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        let mut labels = column![].width(Length::Fixed(AXIS_WIDTH)).spacing(0.0);

        for (index, label) in self.day.axis.iter().enumerate().take(25) {
            // The 24:00 label closes the axis but has no hour band of its own.
            let row_height = if index == 24 {
                18.0
            } else {
                layout.hour_height()
            };

            labels = labels.push(
                container(text(label).size(typography.axis).color(palette.ink_muted))
                    .width(Length::Fill)
                    .height(Length::Fixed(row_height))
                    .padding(Padding {
                        top: 0.0,
                        right: spacing.sm,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .align_x(Alignment::End)
                    .align_y(Alignment::Start),
            );
        }

        labels.into()
    }

    fn column(self, layout: TimelineLayout, planned: bool) -> Element<'a, DayMessage> {
        let blocks = if planned {
            &self.day.plan
        } else {
            &self.day.actual
        };

        // Blocks within a day never overlap, so the column is a simple sequence of gaps
        // and blocks. This keeps every block a real widget (with text) and avoids absolute
        // layering, which does not survive iced's scrollable translation.
        let mut ordered: Vec<&BlockView> = blocks.iter().collect();
        ordered.sort_by_key(|block| (block.start, block.end));

        let mut slots = column![].width(Length::Fill).spacing(0.0);
        let mut cursor = 0u16;
        let mut drag_blocks = Vec::new();
        let mut pixel = 0.0f32;

        for &block in &ordered {
            let start = block.start.min(MINUTES_PER_DAY);
            let end = block.end.min(MINUTES_PER_DAY).max(start);

            if start > cursor {
                slots = slots.push(self.gap(layout, cursor, start));
                pixel += layout.block_height(cursor, start);
            }

            if end > start {
                let height = layout.block_height(start, end).max(MIN_RENDERED_HEIGHT);

                drag_blocks.push(DragBlock {
                    source: block.source,
                    start: block.start,
                    end: block.end,
                    top: pixel,
                    height,
                    grabbable: block.draggable,
                    lane: self.theme.lane_color(block.lane),
                });

                slots = slots.push(self.block_widget(layout, block));
                pixel += height;
            }

            cursor = cursor.max(end);
        }

        if cursor < MINUTES_PER_DAY {
            slots = slots.push(self.gap(layout, cursor, MINUTES_PER_DAY));
        }

        if !planned || !drag_blocks.iter().any(|block| block.grabbable) {
            return slots.into();
        }

        // The drag layer sits above the planned blocks, so it can turn a press on a block
        // into a move or an edge resize. It draws a ghost and only writes on release.
        let drag = BlockDrag {
            blocks: drag_blocks,
            hour_height: layout.hour_height(),
            inset: self.theme.spacing.sm,
            radius: self.theme.radius.md,
        };

        stack![
            slots,
            canvas(drag)
                .width(Length::Fill)
                .height(Length::Fixed(layout.height()))
        ]
        .into()
    }

    fn gap(self, layout: TimelineLayout, from: u16, to: u16) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let height = layout.block_height(from, to);

        canvas(GapGrid {
            layout,
            from,
            to,
            now: self.day.now_line,
            hour: palette.border,
            half: palette.border.with_alpha(70),
            now_color: palette.clay.with_alpha(190),
        })
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
    }

    fn block_widget(self, layout: TimelineLayout, block: &'a BlockView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;
        let radius = self.theme.radius;
        let lane = self.theme.lane_color(block.lane);
        let height = layout.block_height(block.start, block.end).max(18.0);

        let bar = container(space::Space::new().width(3.0).height(Length::Fill))
            .width(Length::Fixed(3.0))
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(lane.into())),
                ..Default::default()
            });

        let mut title = row![].spacing(spacing.xs).align_y(Alignment::Center);

        if block.keystone {
            title = title.push(dot(palette.clay, 6.0, radius.pill));
        }

        if block.unplanned {
            title = title.push(dot(palette.water, 6.0, radius.pill));
        }

        title = title.push(
            text(&block.title)
                .size(typography.body)
                .color(palette.ink)
                .wrapping(text::Wrapping::Word),
        );

        let mut body = column![title].spacing(1.0).width(Length::Fill);

        if layout.shows_detail(block.start, block.end) {
            body = body.push(
                text(&block.time)
                    .size(typography.caption)
                    .color(palette.ink_muted),
            );
        }

        let card = container(
            row![
                bar,
                container(body)
                    .width(Length::Fill)
                    .padding(Padding::from([3.0, 6.0])),
            ]
            .width(Length::Fill)
            .height(Length::Fixed(height)),
        )
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(lane.with_alpha(26).into())),
            border: Border {
                color: lane.with_alpha(80).into(),
                width: 1.0,
                radius: radius.md.into(),
            },
            ..Default::default()
        });

        container(
            mouse_area(card)
                .on_press(DayMessage::SelectBlock {
                    source: block.source,
                })
                .interaction(iced::mouse::Interaction::Pointer),
        )
        .width(Length::Fill)
        .padding(Padding::from([0.0, spacing.sm]))
        .into()
    }

    fn drawer(self, closable: bool) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let radius = self.theme.radius;
        let drawer = &self.day.drawer;

        let tabs = self.drawer_tabs(closable);

        let mut pane = column![].spacing(spacing.md).width(Length::Fill);

        if let Some(notice) = &self.day.notice {
            pane = pane.push(
                container(
                    text(notice)
                        .size(self.theme.typography.caption)
                        .color(palette.clay)
                        .wrapping(text::Wrapping::Word),
                )
                .width(Length::Fill)
                .padding(Padding::from([6.0, 8.0]))
                .style(move |_| container::Style {
                    background: Some(Background::Color(palette.surface_today.into())),
                    border: Border {
                        color: palette.clay.with_alpha(90).into(),
                        width: 1.0,
                        radius: radius.sm.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        if let Some(palette) = &self.day.palette {
            pane = pane.push(self.palette(palette));
        } else if let Some(sheet) = &self.day.shortcuts {
            pane = pane.push(self.shortcut_sheet(sheet));
        } else if let Some(editor) = &self.day.editor {
            pane = pane.push(self.editor(editor));
        } else if let Some(promotion) = &self.day.promotion {
            pane = pane.push(self.promotion(promotion));
        } else if drawer.active == DrawerTab::Shutdown {
            if !drawer.pane.message.is_empty() {
                pane = pane.push(
                    text(&drawer.pane.message)
                        .size(self.theme.typography.body)
                        .color(palette.ink_muted)
                        .wrapping(text::Wrapping::Word),
                );
            }

            if let Some(shutdown) = &self.day.shutdown {
                pane = pane.push(self.shutdown_panel(shutdown));
            }
        } else if drawer.active == DrawerTab::Guardian {
            if let Some(guardian) = &self.day.guardian_card {
                pane = pane.push(self.guardian_panel(guardian));
            } else if !drawer.pane.message.is_empty() {
                pane = pane.push(
                    text(&drawer.pane.message)
                        .size(self.theme.typography.body)
                        .color(palette.ink_muted)
                        .wrapping(text::Wrapping::Word),
                );
            }
        } else {
            if let Some(capture) = &drawer.pane.capture {
                pane = pane.push(self.capture(capture));
            }

            if !drawer.pane.message.is_empty() {
                pane = pane.push(
                    text(&drawer.pane.message)
                        .size(self.theme.typography.body)
                        .color(palette.ink_muted)
                        .wrapping(text::Wrapping::Word),
                );
            }

            for item in &drawer.pane.items {
                pane = pane.push(self.drawer_item(item));
            }

            if let Some(shift) = &drawer.pane.shift {
                pane = pane.push(self.shift_day(shift));
            }

            if let Some(action) = &drawer.pane.action {
                pane = pane.push(self.primary_button(action, DayMessage::DrawerAction));
            }

            if let Some(action) = &drawer.pane.secondary_action {
                pane = pane.push(self.block_button(action, DayMessage::BeginNewBlock));
            }
        }

        container(
            column![
                tabs,
                pane,
                space::vertical(),
                text(&drawer.hint)
                    .size(self.theme.typography.caption)
                    .color(palette.ink_muted)
                    .wrapping(text::Wrapping::Word),
            ]
            .spacing(spacing.lg)
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::Fixed(DRAWER_WIDTH))
        .height(Length::Fill)
        .padding(Padding::from([spacing.lg, spacing.lg]))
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

    fn capture(self, capture: &'a CaptureView) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;
        let typography = self.theme.typography;

        let input = text_input(&capture.placeholder, &capture.value)
            .id(CAPTURE_INPUT_ID)
            .on_input(DayMessage::CaptureChanged)
            .on_submit(DayMessage::CaptureSubmit)
            .padding(Padding::from([6.0, 8.0]))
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

        row![
            input.width(Length::Fill),
            self.primary_button(&capture.action, DayMessage::CaptureSubmit),
        ]
        .spacing(self.theme.spacing.xs)
        .align_y(Alignment::Center)
        .into()
    }

    fn promotion(self, promotion: &'a PromotionView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        let mut estimate_row = row![].spacing(spacing.xs);

        for estimate in &promotion.estimates {
            estimate_row = estimate_row.push(self.pill(
                &estimate.label,
                estimate.selected,
                DayMessage::SelectPromotionEstimate(estimate.minutes),
            ));
        }

        let estimates = estimate_row.wrap();

        let mut lanes = row![].spacing(spacing.xs);

        for (index, lane) in super::Lane::ALL.iter().enumerate() {
            lanes = lanes.push(self.pill(
                &promotion.lanes[index],
                promotion.lane == *lane,
                DayMessage::SelectPromotionLane(*lane),
            ));
        }

        column![
            text(&promotion.heading)
                .size(typography.body)
                .color(palette.ink),
            text(&promotion.title)
                .size(typography.caption)
                .color(palette.ink_muted)
                .wrapping(text::Wrapping::Word),
            estimates,
            lanes,
            row![
                self.primary_button(&promotion.action, DayMessage::ConfirmPromotion),
                self.block_button(&promotion.cancel, DayMessage::CancelPromotion),
            ]
            .spacing(spacing.xs),
        ]
        .spacing(spacing.xs)
        .width(Length::Fill)
        .into()
    }

    fn shutdown_panel(self, shutdown: &'a ShutdownView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let radius = self.theme.radius;
        let typography = self.theme.typography;

        let input = text_input(&shutdown.note_placeholder, &shutdown.note)
            .id(SHUTDOWN_NOTE_INPUT_ID)
            .on_input(DayMessage::ShutdownNoteChanged)
            .padding(Padding::from([6.0, 8.0]))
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

        let mut policies = row![].spacing(spacing.xs);

        for policy in &shutdown.policies {
            policies = policies.push(self.pill(
                &policy.label,
                policy.selected,
                DayMessage::SelectShutdownPolicy(policy.policy),
            ));
        }

        column![
            text(&shutdown.heading)
                .size(typography.body)
                .color(palette.ink),
            text(&shutdown.summary)
                .size(typography.caption)
                .color(palette.ink_muted)
                .wrapping(text::Wrapping::Word),
            text(&shutdown.note_label)
                .size(typography.caption)
                .color(palette.ink_muted),
            input,
            policies.wrap(),
            self.primary_button(&shutdown.action, DayMessage::DrawerAction),
        ]
        .spacing(spacing.xs)
        .width(Length::Fill)
        .into()
    }

    fn guardian_panel(self, guardian: &'a GuardianView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        column![
            text(&guardian.heading)
                .size(typography.body)
                .color(palette.ink),
            text(&guardian.message)
                .size(typography.body)
                .color(palette.ink_muted)
                .wrapping(text::Wrapping::Word),
            self.primary_button(
                &guardian.accept,
                DayMessage::AnswerGuardian(GuardianAnswer::Accept)
            ),
            row![
                self.block_button(
                    &guardian.dismiss,
                    DayMessage::AnswerGuardian(GuardianAnswer::Dismiss)
                ),
                self.block_button(
                    &guardian.mute,
                    DayMessage::AnswerGuardian(GuardianAnswer::Mute)
                ),
            ]
            .spacing(spacing.xs),
        ]
        .spacing(spacing.xs)
        .width(Length::Fill)
        .into()
    }

    fn palette(self, view: &'a PaletteView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let radius = self.theme.radius;
        let typography = self.theme.typography;

        let input = text_input(&view.placeholder, &view.value)
            .id(PALETTE_INPUT_ID)
            .on_input(DayMessage::PaletteChanged)
            .on_submit(DayMessage::PaletteSubmit)
            .padding(Padding::from([6.0, 8.0]))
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

        let mut body = column![
            text(&view.heading).size(typography.body).color(palette.ink),
            text(&view.hint)
                .size(typography.caption)
                .color(palette.ink_muted)
                .wrapping(text::Wrapping::Word),
        ]
        .spacing(spacing.xs)
        .width(Length::Fill);

        if let Some(error) = &view.error {
            body = body.push(
                text(error)
                    .size(typography.caption)
                    .color(palette.clay)
                    .wrapping(text::Wrapping::Word),
            );
        }

        body.push(
            row![
                input.width(Length::Fill),
                self.primary_button(&view.action, DayMessage::PaletteSubmit),
            ]
            .spacing(spacing.xs)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .push(self.block_button(&view.close, DayMessage::PaletteClose))
        .into()
    }

    fn shortcut_sheet(self, sheet: &'a ShortcutSheetView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;
        let radius = self.theme.radius;

        let mut rows = column![].spacing(spacing.xs).width(Length::Fill);

        for entry in &sheet.entries {
            let keys = container(
                text(&entry.keys)
                    .size(typography.caption)
                    .color(palette.ink_muted),
            )
            .width(Length::Fixed(64.0))
            .center_x(Length::Fixed(64.0))
            .padding(Padding::from([3.0, 6.0]))
            .style(move |_| container::Style {
                border: Border {
                    color: palette.border.into(),
                    width: 1.0,
                    radius: radius.sm.into(),
                },
                ..Default::default()
            });

            rows = rows.push(
                row![
                    keys,
                    text(&entry.label)
                        .size(typography.caption)
                        .color(palette.ink)
                        .wrapping(text::Wrapping::Word),
                ]
                .spacing(spacing.sm)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            );
        }

        column![
            text(&sheet.heading)
                .size(typography.body)
                .color(palette.ink),
            text(&sheet.hint)
                .size(typography.caption)
                .color(palette.ink_muted)
                .wrapping(text::Wrapping::Word),
            rows,
            self.block_button(&sheet.close, DayMessage::ToggleShortcuts),
        ]
        .spacing(spacing.md)
        .width(Length::Fill)
        .into()
    }

    fn editor(self, editor: &'a EditorView) -> Element<'a, DayMessage> {
        match editor {
            EditorView::New(view) => self.new_block_editor(view),
            EditorView::Existing(view) => {
                let spacing = self.theme.spacing;
                let palette = &self.theme.palette;
                let typography = self.theme.typography;
                let mut actions = column![].spacing(spacing.xs).width(Length::Fill);

                for action in &view.actions {
                    actions = actions.push(self.inspector_button(action));
                }

                let mut body = column![
                    text(&view.heading).size(typography.body).color(palette.ink),
                    text(&view.title)
                        .size(typography.body)
                        .color(palette.ink)
                        .wrapping(text::Wrapping::Word),
                    text(&view.meta)
                        .size(typography.caption)
                        .color(palette.ink_muted)
                        .wrapping(text::Wrapping::Word),
                ]
                .spacing(spacing.md)
                .width(Length::Fill);

                if let Some(actual) = &view.actual {
                    body = body.push(self.actual_editor(actual));
                }

                body.push(actions)
                    .push(self.block_button(&view.back, DayMessage::EditorClose))
                    .into()
            }
        }
    }

    fn actual_editor(self, view: &'a super::ActualEditorView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        column![
            text(&view.label)
                .size(typography.caption)
                .color(palette.ink_muted),
            row![
                self.stepper(
                    &view.start_label,
                    &view.start,
                    DayMessage::EditorActualStartDelta(-1),
                    DayMessage::EditorActualStartDelta(1),
                ),
                self.stepper(
                    &view.end_label,
                    &view.end,
                    DayMessage::EditorActualEndDelta(-1),
                    DayMessage::EditorActualEndDelta(1),
                ),
            ]
            .spacing(spacing.sm)
            .wrap(),
            self.block_button(&view.action, DayMessage::EditorRecordActual),
        ]
        .spacing(spacing.xs)
        .width(Length::Fill)
        .into()
    }

    fn new_block_editor(self, view: &'a NewBlockView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;
        let radius = self.theme.radius;

        let title: Element<'a, DayMessage> = if let Some(task) = &view.task_title {
            text(task)
                .size(typography.body)
                .color(palette.ink)
                .wrapping(text::Wrapping::Word)
                .into()
        } else if view.editable_title {
            text_input(&view.title_placeholder, &view.title)
                .id(EDITOR_TITLE_INPUT_ID)
                .on_input(DayMessage::EditorTitleChanged)
                .on_submit(DayMessage::EditorSubmit)
                .padding(Padding::from([6.0, 8.0]))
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
                })
                .into()
        } else {
            text(&view.title)
                .size(typography.body)
                .color(palette.ink)
                .into()
        };

        let mut lanes = row![].spacing(spacing.xs);

        for (index, lane) in super::Lane::ALL.iter().enumerate() {
            lanes = lanes.push(self.pill(
                &view.lanes[index],
                view.lane == *lane,
                DayMessage::EditorSelectLane(*lane),
            ));
        }

        let mut kinds = row![].spacing(spacing.xs);
        kinds = kinds.push(self.pill(
            &view.plan_label,
            view.kind == BlockKind::Planned,
            DayMessage::EditorSelectKind(BlockKind::Planned),
        ));
        kinds = kinds.push(self.pill(
            &view.actual_label,
            view.kind == BlockKind::Actual,
            DayMessage::EditorSelectKind(BlockKind::Actual),
        ));

        column![
            text(&view.heading).size(typography.body).color(palette.ink),
            title,
            lanes,
            row![
                self.stepper(
                    &view.start_label,
                    &view.start,
                    DayMessage::EditorStartDelta(-1),
                    DayMessage::EditorStartDelta(1),
                ),
                self.stepper(
                    &view.duration_label,
                    &view.duration,
                    DayMessage::EditorDurationDelta(-1),
                    DayMessage::EditorDurationDelta(1),
                ),
            ]
            .spacing(spacing.sm)
            .wrap(),
            kinds,
            row![
                self.primary_button(&view.primary, DayMessage::EditorSubmit),
                self.block_button(&view.cancel, DayMessage::EditorClose),
            ]
            .spacing(spacing.xs),
        ]
        .spacing(spacing.md)
        .width(Length::Fill)
        .into()
    }

    fn stepper(
        self,
        label: &'a str,
        value: &'a str,
        minus: DayMessage,
        plus: DayMessage,
    ) -> Element<'a, DayMessage> {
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
                        .size(typography.caption)
                        .color(palette.ink)
                        .font(iced::Font::MONOSPACE),
                )
                .padding(Padding::from([4.0, 2.0])),
                self.symbol_button("+", plus),
            ]
            .spacing(spacing.xxs)
            .align_y(Alignment::Center),
        ]
        .spacing(2.0)
        .into()
    }

    fn pill(self, label: &'a str, selected: bool, message: DayMessage) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;
        let typography = self.theme.typography;

        button(text(label).size(typography.caption).color(if selected {
            palette.surface
        } else {
            palette.ink_muted
        }))
        .padding(Padding::from([4.0, 9.0]))
        .on_press(message)
        .style(move |_theme, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);

            button::Style {
                background: if selected {
                    Some(Background::Color(palette.forest.into()))
                } else if hovered {
                    Some(Background::Color(palette.surface_today.into()))
                } else {
                    None
                },
                text_color: if selected {
                    palette.surface.into()
                } else {
                    palette.ink_muted.into()
                },
                border: Border {
                    color: if selected {
                        Color::TRANSPARENT
                    } else {
                        palette.border.into()
                    },
                    width: 1.0,
                    radius: radius.pill.into(),
                },
                ..Default::default()
            }
        })
        .into()
    }

    fn symbol_button(self, label: &'a str, message: DayMessage) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        button(
            text(label)
                .size(self.theme.typography.caption)
                .color(palette.ink_muted),
        )
        .padding(Padding::from([2.0, 6.0]))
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

    fn primary_button(self, label: &'a str, message: DayMessage) -> Element<'a, DayMessage> {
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

    fn block_button(self, label: &'a str, message: DayMessage) -> Element<'a, DayMessage> {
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

    fn inspector_button(self, action: &'a super::BlockActionView) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;
        let label = action.label.as_str();
        let message = DayMessage::EditorAction(action.action);
        let primary = action.primary;

        button(
            text(label)
                .size(self.theme.typography.body)
                .color(if primary {
                    palette.surface
                } else {
                    palette.ink_muted
                }),
        )
        .width(Length::Fill)
        .padding(Padding::from([7.0, 10.0]))
        .on_press(message)
        .style(move |_theme, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);

            button::Style {
                background: if primary {
                    Some(Background::Color(if hovered {
                        palette.forest_light.into()
                    } else {
                        palette.forest.into()
                    }))
                } else if hovered {
                    Some(Background::Color(palette.surface_today.into()))
                } else {
                    None
                },
                text_color: if primary {
                    palette.surface.into()
                } else if hovered {
                    palette.ink.into()
                } else {
                    palette.ink_muted.into()
                },
                border: Border {
                    color: if primary {
                        Color::TRANSPARENT
                    } else {
                        palette.border.into()
                    },
                    width: 1.0,
                    radius: radius.sm.into(),
                },
                ..Default::default()
            }
        })
        .into()
    }

    fn drawer_tabs(self, closable: bool) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;
        let drawer = &self.day.drawer;

        let mut tabs = row![].spacing(2.0).align_y(Alignment::Center);

        for (index, tab) in DrawerTab::ALL.iter().enumerate() {
            let label = &drawer.tabs[index];
            let active = drawer.active == *tab;

            tabs = tabs.push(self.tab_button(label, active, DayMessage::SelectDrawer(*tab)));
        }

        if closable {
            tabs = tabs
                .push(space::horizontal())
                .push(self.close_button(&drawer.close));
        }

        container(tabs)
            .width(Length::Fill)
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

    /// Compact tab strip that opens the floating drawer in the narrow fallback.
    fn drawer_launcher(self) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;
        let drawer = &self.day.drawer;

        let mut tabs = row![].spacing(2.0).align_y(Alignment::Center);

        for (index, tab) in DrawerTab::ALL.iter().enumerate() {
            let label = &drawer.tabs[index];
            let active = drawer.active == *tab;

            tabs = tabs.push(self.tab_button(label, active, DayMessage::OpenDrawer(*tab)));
        }

        container(tabs)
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

    fn tab_button(
        self,
        label: &'a str,
        active: bool,
        message: DayMessage,
    ) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        button(
            text(label)
                .size(self.theme.typography.caption)
                .color(if active {
                    palette.forest
                } else {
                    palette.ink_muted
                }),
        )
        .padding(Padding::from([4.0, 8.0]))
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

    fn close_button(self, label: &'a str) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        button(
            text(label)
                .size(self.theme.typography.caption)
                .color(palette.ink_muted),
        )
        .padding(Padding::from([4.0, 8.0]))
        .on_press(DayMessage::CloseDrawer)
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
                    radius: radius.pill.into(),
                },
                ..Default::default()
            }
        })
        .into()
    }

    fn shift_day(self, shift: &'a super::ShiftDayView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;

        column![
            text(&shift.label)
                .size(typography.caption)
                .color(palette.ink_muted),
            row![
                self.shift_button(
                    &shift.earlier,
                    DayMessage::ShiftDayEarlier,
                    shift.can_earlier
                ),
                self.shift_button(&shift.later, DayMessage::ShiftDayLater, shift.can_later),
            ]
            .spacing(spacing.xs),
        ]
        .spacing(spacing.xs)
        .width(Length::Fill)
        .into()
    }

    fn shift_button(
        self,
        label: &'a str,
        message: DayMessage,
        enabled: bool,
    ) -> Element<'a, DayMessage> {
        let palette = &self.theme.palette;
        let radius = self.theme.radius;

        let mut control = button(
            text(label)
                .size(self.theme.typography.caption)
                .color(palette.ink_muted),
        )
        .width(Length::Fill)
        .padding(Padding::from([5.0, 8.0]))
        .style(move |_theme, status| {
            let disabled = matches!(status, button::Status::Disabled);
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);

            button::Style {
                background: (hovered && !disabled)
                    .then(|| Background::Color(palette.surface_today.into())),
                text_color: if disabled {
                    palette.ink_muted.with_alpha(90).into()
                } else if hovered {
                    palette.ink.into()
                } else {
                    palette.ink_muted.into()
                },
                border: Border {
                    color: if disabled {
                        palette.border.with_alpha(90).into()
                    } else {
                        palette.border.into()
                    },
                    width: 1.0,
                    radius: radius.sm.into(),
                },
                ..Default::default()
            }
        });

        if enabled {
            control = control.on_press(message);
        }

        control.into()
    }

    fn drawer_item(self, item: &'a super::DrawerItemView) -> Element<'a, DayMessage> {
        let spacing = self.theme.spacing;
        let palette = &self.theme.palette;
        let typography = self.theme.typography;
        let radius = self.theme.radius;

        let mut title = row![].spacing(spacing.xs).align_y(Alignment::Center);

        if let Some(lane) = item.lane {
            title = title.push(dot(self.theme.lane_color(lane), 6.0, radius.pill));
        }

        title = title.push(
            text(&item.title)
                .size(typography.body)
                .color(palette.ink)
                .wrapping(text::Wrapping::Word),
        );

        if item.keystone {
            title = title.push(dot(palette.clay, 6.0, radius.pill));
        }

        let mut details = column![title].spacing(1.0).width(Length::Fill);
        details = details.push(
            text(&item.meta)
                .size(typography.caption)
                .color(palette.ink_muted),
        );

        if !item.actions.is_empty() {
            let mut actions = row![].spacing(spacing.xxs);

            for action in &item.actions {
                actions = actions.push(self.pill(
                    &action.label,
                    false,
                    DayMessage::BacklogAction {
                        source: item.source,
                        action: action.action,
                    },
                ));
            }

            details = details.push(actions.wrap());
        }

        details.into()
    }
}

/// Canvas program for the rules in one empty stretch of a timeline column.
///
/// Drawing the rules per gap, instead of behind the whole column, lets the column be a
/// simple sequence of widgets. Blocks cover the rules where they sit; the gaps keep the
/// hour structure readable.
struct GapGrid {
    layout: TimelineLayout,
    from: u16,
    to: u16,
    now: Option<u16>,
    hour: Rgba,
    half: Rgba,
    now_color: Rgba,
}

impl<Message> canvas::Program<Message> for GapGrid {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let width = bounds.width;
        let offset = self.layout.y(self.from);

        let mut minute = self.from.div_euclid(30) * 30;
        while minute <= self.to {
            if minute >= self.from {
                let y = self.layout.y(minute) - offset;
                let color = if minute.is_multiple_of(60) {
                    self.hour
                } else {
                    self.half
                };
                let path = canvas::Path::line(Point::new(0.0, y), Point::new(width, y));

                frame.stroke(
                    &path,
                    canvas::Stroke {
                        style: canvas::Style::Solid(color.into()),
                        width: 1.0,
                        line_cap: canvas::LineCap::Butt,
                        line_join: canvas::LineJoin::Miter,
                        line_dash: canvas::LineDash {
                            segments: &[],
                            offset: 0,
                        },
                    },
                );
            }

            minute = minute.saturating_add(30);
        }

        if let Some(now) = self.now.filter(|now| (self.from..=self.to).contains(now)) {
            let y = self.layout.y(now) - offset;
            let path = canvas::Path::line(Point::new(0.0, y), Point::new(width, y));

            frame.stroke(
                &path,
                canvas::Stroke {
                    style: canvas::Style::Solid(self.now_color.into()),
                    width: 1.5,
                    line_cap: canvas::LineCap::Butt,
                    line_join: canvas::LineJoin::Miter,
                    line_dash: canvas::LineDash {
                        segments: &[],
                        offset: 0,
                    },
                },
            );
        }

        vec![frame.into_geometry()]
    }
}

fn dot(color: Rgba, size: f32, radius: f32) -> Element<'static, DayMessage> {
    container(
        space::Space::new()
            .width(Length::Fixed(size))
            .height(Length::Fixed(size)),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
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
