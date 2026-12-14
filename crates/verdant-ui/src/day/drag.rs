//! Pointer layer for dragging and resizing planned blocks.
//!
//! The layer is a transparent canvas over the Plan column. It owns the gesture state and
//! draws a ghost at the proposed position; the block itself only moves when the gesture
//! ends and the composition root accepts the command. Keeping the gesture here means the
//! page needs no global mouse subscription and the block widgets stay simple.

use iced::widget::canvas;
use iced::{mouse, window, Color, Point, Rectangle, Size};

use super::timeline::{TimelineLayout, MINUTES_PER_DAY, SNAP_MINUTES};
use super::DayMessage;
use crate::theme::Rgba;

/// How a drag changes a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockDragKind {
    /// Keep the duration and change both endpoints.
    Move,
    /// Keep the end and move the start.
    ResizeStart,
    /// Keep the start and move the end.
    ResizeEnd,
}

/// One planned block the layer can grab.
///
/// The rectangle comes from the real layout rather than from minutes alone, because a block
/// shorter than [`MIN_RENDERED_HEIGHT`] is drawn taller than its interval and the extra pixels
/// would otherwise shift every block below it.
#[derive(Clone, Copy, Debug)]
pub(super) struct DragBlock {
    /// Source index in the application's block list.
    pub source: usize,
    /// Start, minutes since local midnight.
    pub start: u16,
    /// End, minutes since local midnight.
    pub end: u16,
    /// Distance from the top of the column, in logical pixels.
    pub top: f32,
    /// Rendered height, in logical pixels.
    pub height: f32,
    /// Whether the gesture may grab this block. Finished blocks still occupy the column,
    /// so they block a preview even though they cannot be dragged.
    pub grabbable: bool,
    /// Lane colour used by the ghost.
    pub lane: Rgba,
}

/// Height the column gives to a block, even when its interval is shorter.
pub const MIN_RENDERED_HEIGHT: f32 = 18.0;

/// Minimum vertical movement before a press becomes a drag, in logical pixels.
const DRAG_THRESHOLD: f32 = 3.0;

/// Height of the resize edges at the top and bottom of a block.
const EDGE_HEIGHT: f32 = 6.0;

/// Shortest block that can be resized from an edge.
const MIN_RESIZE_HEIGHT: f32 = 28.0;

/// Smallest block the gesture may produce.
const MIN_BLOCK_MINUTES: u16 = 15;

/// A press that may become a drag.
#[derive(Clone, Copy, Debug)]
struct Press {
    source: usize,
    start: u16,
    end: u16,
    top: f32,
    lane: Rgba,
    kind: BlockDragKind,
    origin_y: f32,
    preview: (u16, u16),
    dragging: bool,
}

/// Gesture state kept by the canvas.
#[derive(Debug, Default)]
pub(super) struct DragState {
    press: Option<Press>,
}

/// The transparent pointer layer over the Plan column.
pub(super) struct BlockDrag {
    /// Planned blocks, in drawing order.
    pub blocks: Vec<DragBlock>,
    /// Vertical zoom.
    pub hour_height: f32,
    /// Horizontal inset matching the block cards.
    pub inset: f32,
    /// Corner radius matching the block cards.
    pub radius: f32,
}

impl BlockDrag {
    fn block_at(&self, y: f32) -> Option<&DragBlock> {
        self.blocks
            .iter()
            .filter(|block| block.grabbable)
            .find(|block| y >= block.top && y < block.top + block.height)
    }

    fn kind_at(&self, block: &DragBlock, y: f32) -> BlockDragKind {
        let top = block.top;
        let bottom = block.top + block.height;
        let height = block.height;

        if height >= MIN_RESIZE_HEIGHT && y >= bottom - EDGE_HEIGHT {
            BlockDragKind::ResizeEnd
        } else if height >= MIN_RESIZE_HEIGHT && y <= top + EDGE_HEIGHT {
            BlockDragKind::ResizeStart
        } else {
            BlockDragKind::Move
        }
    }

    fn preview(&self, press: &Press, delta_y: f32) -> (u16, u16) {
        let minutes = delta_y / self.hour_height * 60.0;
        let step = (minutes / f32::from(SNAP_MINUTES)).round() as i32 * i32::from(SNAP_MINUTES);
        let start = i32::from(press.start);
        let end = i32::from(press.end);
        let day = i32::from(MINUTES_PER_DAY);
        let minimum = i32::from(MIN_BLOCK_MINUTES);

        let candidate = match press.kind {
            BlockDragKind::Move => {
                let duration = end - start;
                let next = (start + step).clamp(0, (day - duration).max(0));

                (next as u16, (next + duration) as u16)
            }
            BlockDragKind::ResizeStart => {
                let latest = (end - minimum).max(0);
                let next = (start + step).clamp(0, latest);

                (next as u16, press.end)
            }
            BlockDragKind::ResizeEnd => {
                let earliest = (start + minimum).min(day);
                let next = (end + step).clamp(earliest, day);

                (press.start, next as u16)
            }
        };

        if self.overlaps(press.source, candidate) {
            press.preview
        } else {
            candidate
        }
    }

    fn overlaps(&self, source: usize, interval: (u16, u16)) -> bool {
        self.blocks
            .iter()
            .filter(|block| block.source != source)
            .any(|block| interval.0 < block.end && block.start < interval.1)
    }
}

impl canvas::Program<DayMessage> for BlockDrag {
    type State = DragState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<DayMessage>> {
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let point = cursor.position_in(bounds)?;
                let block = self.block_at(point.y)?;
                let kind = self.kind_at(block, point.y);

                state.press = Some(Press {
                    source: block.source,
                    start: block.start,
                    end: block.end,
                    top: block.top,
                    lane: block.lane,
                    kind,
                    origin_y: point.y,
                    preview: (block.start, block.end),
                    dragging: false,
                });

                Some(canvas::Action::capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let press = state.press.as_mut()?;
                let position = cursor.position()?;
                let delta = position.y - bounds.y - press.origin_y;

                if !press.dragging && delta.abs() >= DRAG_THRESHOLD {
                    press.dragging = true;
                }

                if press.dragging {
                    let preview = self.preview(press, delta);

                    if preview != press.preview {
                        press.preview = preview;

                        return Some(canvas::Action::request_redraw());
                    }
                }

                None
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let press = state.press.take()?;

                if press.dragging {
                    if press.preview != (press.start, press.end) {
                        return Some(
                            canvas::Action::publish(DayMessage::CommitBlockDrag {
                                source: press.source,
                                kind: press.kind,
                                start: press.preview.0,
                                end: press.preview.1,
                            })
                            .and_capture(),
                        );
                    }
                } else {
                    return Some(
                        canvas::Action::publish(DayMessage::SelectBlock {
                            source: press.source,
                        })
                        .and_capture(),
                    );
                }

                Some(canvas::Action::capture())
            }
            iced::Event::Window(window::Event::Unfocused) => {
                state.press.take().map(|_| canvas::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());

        if let Some(press) = state.press.as_ref().filter(|press| press.dragging) {
            let layout = TimelineLayout::new(self.hour_height);
            let shift = f32::from(press.preview.0) - f32::from(press.start);
            let top = press.top + shift / 60.0 * self.hour_height;
            let height = layout
                .block_height(press.preview.0, press.preview.1)
                .max(MIN_RENDERED_HEIGHT);
            let width = (bounds.width - self.inset * 2.0).max(0.0);
            let path = canvas::Path::rounded_rectangle(
                Point::new(self.inset, top),
                Size::new(width, height),
                self.radius.into(),
            );

            frame.fill(&path, Color::from(press.lane.with_alpha(44)));
            frame.stroke(
                &path,
                canvas::Stroke {
                    style: canvas::Style::Solid(Color::from(press.lane.with_alpha(180))),
                    width: 1.5,
                    ..Default::default()
                },
            );
            frame.fill_rectangle(
                Point::new(self.inset + 3.0, top + 3.0),
                Size::new(3.0, (height - 6.0).max(0.0)),
                Color::from(press.lane),
            );
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.press.is_some_and(|press| press.dragging) {
            return mouse::Interaction::Grabbing;
        }

        let Some(point) = cursor.position_in(bounds) else {
            return mouse::Interaction::None;
        };
        let Some(block) = self.block_at(point.y) else {
            return mouse::Interaction::None;
        };

        match self.kind_at(block, point.y) {
            BlockDragKind::Move => mouse::Interaction::Grab,
            BlockDragKind::ResizeStart | BlockDragKind::ResizeEnd => {
                mouse::Interaction::ResizingVertically
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::canvas::Program;

    fn bounds() -> Rectangle {
        Rectangle::new(Point::ORIGIN, Size::new(200.0, 1440.0))
    }

    fn cursor(y: f32) -> mouse::Cursor {
        mouse::Cursor::Available(Point::new(100.0, y))
    }

    fn press_at(layer: &BlockDrag, state: &mut DragState, y: f32) -> Option<DayMessage> {
        layer
            .update(
                state,
                &iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                bounds(),
                cursor(y),
            )
            .and_then(|action| action.into_inner().0)
    }

    fn drag(layer: &BlockDrag, state: &mut DragState, y: f32) {
        layer.update(
            state,
            &iced::Event::Mouse(mouse::Event::CursorMoved {
                position: Point::new(100.0, y),
            }),
            bounds(),
            cursor(y),
        );
    }

    fn release(layer: &BlockDrag, state: &mut DragState, y: f32) -> Option<DayMessage> {
        layer
            .update(
                state,
                &iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                bounds(),
                cursor(y),
            )
            .and_then(|action| action.into_inner().0)
    }

    fn layer() -> BlockDrag {
        BlockDrag {
            blocks: vec![
                DragBlock {
                    source: 0,
                    start: 480,
                    end: 570,
                    top: 480.0,
                    height: 90.0,
                    grabbable: true,
                    lane: Rgba::rgb(0xFF_FF_FF),
                },
                DragBlock {
                    source: 1,
                    start: 600,
                    end: 660,
                    top: 600.0,
                    height: 60.0,
                    grabbable: true,
                    lane: Rgba::rgb(0xFF_FF_FF),
                },
            ],
            hour_height: 60.0,
            inset: 8.0,
            radius: 10.0,
        }
    }

    fn press(kind: BlockDragKind) -> Press {
        Press {
            source: 0,
            start: 480,
            end: 570,
            top: 480.0,
            lane: Rgba::rgb(0xFF_FF_FF),
            kind,
            origin_y: 0.0,
            preview: (480, 570),
            dragging: true,
        }
    }

    #[test]
    fn moving_keeps_the_duration_and_snaps() {
        let layer = layer();
        let press = press(BlockDragKind::Move);

        assert_eq!(layer.preview(&press, 14.0), (495, 585));
        assert_eq!(layer.preview(&press, -60.0), (420, 510));
    }

    #[test]
    fn resizing_keeps_the_other_endpoint() {
        let layer = layer();

        assert_eq!(
            layer.preview(&press(BlockDragKind::ResizeEnd), 15.0),
            (480, 585)
        );
        assert_eq!(
            layer.preview(&press(BlockDragKind::ResizeStart), 30.0),
            (510, 570)
        );
    }

    #[test]
    fn a_block_never_leaves_the_day() {
        let layer = layer();

        assert_eq!(
            layer.preview(&press(BlockDragKind::Move), -10_000.0),
            (0, 90)
        );
        assert_eq!(
            layer.preview(&press(BlockDragKind::Move), 10_000.0),
            (1350, 1440)
        );
    }

    #[test]
    fn overlapping_previews_are_rejected() {
        let layer = layer();
        let press = press(BlockDragKind::Move);

        // Moving down by 135 minutes would start at 10:15, inside the 10:00 block.
        assert_eq!(layer.preview(&press, 135.0), (480, 570));
    }

    #[test]
    fn the_edges_resize_and_the_body_moves() {
        let layer = layer();
        let block = &layer.blocks[0];

        assert_eq!(layer.kind_at(block, 481.0), BlockDragKind::ResizeStart);
        assert_eq!(layer.kind_at(block, 525.0), BlockDragKind::Move);
        assert_eq!(layer.kind_at(block, 569.0), BlockDragKind::ResizeEnd);
    }

    #[test]
    fn a_click_selects_the_block() {
        let layer = layer();
        let mut state = DragState::default();

        assert_eq!(press_at(&layer, &mut state, 520.0), None);
        assert_eq!(
            release(&layer, &mut state, 520.0),
            Some(DayMessage::SelectBlock { source: 0 })
        );
    }

    #[test]
    fn a_drag_commits_the_preview_on_release() {
        let layer = layer();
        let mut state = DragState::default();

        assert_eq!(press_at(&layer, &mut state, 520.0), None);
        drag(&layer, &mut state, 535.0);
        assert_eq!(
            release(&layer, &mut state, 535.0),
            Some(DayMessage::CommitBlockDrag {
                source: 0,
                kind: BlockDragKind::Move,
                start: 495,
                end: 585,
            })
        );
    }

    #[test]
    fn an_edge_drag_resizes_instead_of_moving() {
        let layer = layer();
        let mut state = DragState::default();

        assert_eq!(press_at(&layer, &mut state, 569.0), None);
        drag(&layer, &mut state, 554.0);
        assert_eq!(
            release(&layer, &mut state, 554.0),
            Some(DayMessage::CommitBlockDrag {
                source: 0,
                kind: BlockDragKind::ResizeEnd,
                start: 480,
                end: 555,
            })
        );
    }

    #[test]
    fn an_overlapping_drag_commits_nothing() {
        let layer = layer();
        let mut state = DragState::default();

        assert_eq!(press_at(&layer, &mut state, 520.0), None);
        drag(&layer, &mut state, 655.0);
        assert_eq!(release(&layer, &mut state, 655.0), None);
    }

    #[test]
    fn a_press_outside_the_column_is_ignored() {
        let layer = layer();
        let mut state = DragState::default();
        let action = layer.update(
            &mut state,
            &iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds(),
            mouse::Cursor::Available(Point::new(300.0, 520.0)),
        );

        assert!(action.is_none());
        assert!(state.press.is_none());
    }

    #[test]
    fn unfocus_cancels_the_gesture() {
        let layer = layer();
        let mut state = DragState::default();

        press_at(&layer, &mut state, 520.0);
        drag(&layer, &mut state, 535.0);
        let action = layer.update(
            &mut state,
            &iced::Event::Window(window::Event::Unfocused),
            bounds(),
            cursor(535.0),
        );

        assert!(action.is_some());
        assert!(state.press.is_none());
        assert_eq!(release(&layer, &mut state, 535.0), None);
    }

    #[test]
    fn a_finished_block_blocks_the_ghost_without_being_grabbable() {
        let mut layer = layer();
        layer.blocks[1].grabbable = false;
        let mut state = DragState::default();

        // Pressing the finished block does nothing.
        assert_eq!(press_at(&layer, &mut state, 620.0), None);

        // Dragging the first block onto it keeps the last valid preview.
        press_at(&layer, &mut state, 520.0);
        drag(&layer, &mut state, 655.0);
        assert_eq!(release(&layer, &mut state, 655.0), None);
    }
}
