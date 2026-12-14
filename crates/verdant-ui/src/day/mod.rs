//! The day page and its view models.
//!
//! The page is a plain renderer: it receives a [`DayView`] from the composition root and
//! draws a pair of columns, **Plan** and **Actual**, over a full
//! 00:00–24:00 axis. It owns no blocks and no rules; every visible string is in the view
//! model so Fluent can supply it later.
//!
//! # Layout
//!
//! - The shared 56 px [`crate::chrome::TopBar`].
//! - A scrollable timeline with a 56 px hour axis, a flexible Plan column and a flexible
//!   Actual column.
//! - A transparent pointer layer over the Plan column; dragging the body moves a block,
//!   dragging its edges resizes it, both snapped to 15 minutes.
//! - A docked drawer with Backlog, Shutdown and Guardian panes at a wide window. In the
//!   narrow fallback the same drawer floats over the timeline, opened from the compact tab
//!   strip and closed with its button or `Esc`.
//!
//! # Example
//!
//! ```no_run
//! use verdant_ui::day::{DayPage, DayView};
//! use verdant_ui::theme::Theme;
//!
//! # fn view<'a>(day: &'a DayView, theme: &'a Theme) -> iced::Element<'a, ()> {
//! let page = DayPage::new(day, theme);
//! page.view().map(|_| ())
//! # }
//! ```

mod drag;
mod timeline;
mod view;

pub use drag::BlockDragKind;
pub use timeline::{
    next_zoom, TimelineLayout, AXIS_WIDTH, DEFAULT_HOUR_HEIGHT, DRAWER_WIDTH, MAX_HOUR_HEIGHT,
    MINUTES_PER_DAY, MIN_HOUR_HEIGHT, SNAP_MINUTES,
};
pub use view::{
    DayPage, CAPTURE_INPUT_ID, EDITOR_TITLE_INPUT_ID, PALETTE_INPUT_ID, SHUTDOWN_NOTE_INPUT_ID,
    TIMELINE_SCROLL_ID,
};

use crate::chrome::{BufferView, KeystoneView};
use crate::theme::Lane;

pub use crate::guardian::{GuardianAnswer, GuardianView};

/// One block as the timeline draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockView {
    /// Source index in the application's block list, used for selection.
    pub source: usize,
    /// Mission or task title.
    pub title: String,
    /// Lane, which selects colour and texture.
    pub lane: Lane,
    /// Start, minutes since local midnight.
    pub start: u16,
    /// End, minutes since local midnight. Must be greater than `start`.
    pub end: u16,
    /// Formatted interval ("08:00 – 09:30").
    pub time: String,
    /// Whether this block carries the day's keystone.
    pub keystone: bool,
    /// True for an actual-only block: unplanned work.
    pub unplanned: bool,
    /// Whether the Plan column may drag or resize this block.
    pub draggable: bool,
}

impl BlockView {
    /// Duration in minutes, clamped to the day.
    pub fn minutes(&self) -> u16 {
        self.end
            .min(MINUTES_PER_DAY)
            .saturating_sub(self.start.min(MINUTES_PER_DAY))
    }
}

/// The drawer's three panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerTab {
    /// Missions waiting for a block.
    Backlog,
    /// The shutdown ritual.
    Shutdown,
    /// The guardian's observations.
    Guardian,
}

impl DrawerTab {
    /// Stable order used by the pane switcher.
    pub const ALL: [Self; 3] = [Self::Backlog, Self::Shutdown, Self::Guardian];

    /// Index in [`Self::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Self::Backlog => 0,
            Self::Shutdown => 1,
            Self::Guardian => 2,
        }
    }
}

/// One inline action on a backlog row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BacklogAction {
    /// Turn an idea into a mission.
    Promote,
    /// Open the block editor with this mission assigned.
    Plan,
    /// Make this mission the day's keystone.
    Keystone,
    /// Mark this mission as done.
    Done,
    /// Abandon an open task.
    Drop,
}

/// A labelled backlog action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BacklogActionView {
    /// Action to run.
    pub action: BacklogAction,
    /// Short button label.
    pub label: String,
}

/// One mission in the backlog.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawerItemView {
    /// Source index in the application backlog.
    pub source: usize,
    /// Mission title.
    pub title: String,
    /// Secondary line ("25 min · Focus"), formatted by the app.
    pub meta: String,
    /// Lane dot, absent for a raw idea.
    pub lane: Option<Lane>,
    /// Whether this mission is the day's keystone.
    pub keystone: bool,
    /// Inline actions available on this row.
    pub actions: Vec<BacklogActionView>,
}

/// The capture form in the backlog pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureView {
    /// Placeholder for the text input.
    pub placeholder: String,
    /// Current text, owned by the application state.
    pub value: String,
    /// Label of the add button.
    pub action: String,
}

/// Day-wide bulk shift controls for the planned blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShiftDayView {
    /// "Shift the plan".
    pub label: String,
    /// Button label for moving earlier.
    pub earlier: String,
    /// Button label for moving later.
    pub later: String,
    /// Whether every shifted block can move earlier without leaving the day.
    pub can_earlier: bool,
    /// Whether every shifted block can move later without leaving the day.
    pub can_later: bool,
}

/// The body of the active drawer pane.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawerPaneView {
    /// Mission rows. Empty for the shutdown and guardian panes.
    pub items: Vec<DrawerItemView>,
    /// One calm paragraph, shown above the items or instead of them.
    pub message: String,
    /// Label for the pane's one primary action.
    pub action: Option<String>,
    /// Capture form, shown above the items in the backlog pane.
    pub capture: Option<CaptureView>,
    /// Bulk shift controls, shown below the backlog rows.
    pub shift: Option<ShiftDayView>,
    /// A second, quieter action below the rows ("New block").
    pub secondary_action: Option<String>,
}

/// The docked drawer.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawerView {
    /// Tab labels in [`DrawerTab::ALL`] order.
    pub tabs: [String; 3],
    /// Active pane.
    pub active: DrawerTab,
    /// Content for the active pane.
    pub pane: DrawerPaneView,
    /// Small hint pinned to the bottom of the drawer.
    pub hint: String,
    /// Label of the close button shown by the floating drawer.
    pub close: String,
}

/// One estimate button in the promotion form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EstimateChoiceView {
    /// Minutes carried by the button.
    pub minutes: u16,
    /// Formatted label.
    pub label: String,
    /// Whether this is the current choice.
    pub selected: bool,
}

/// The idea-to-mission form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromotionView {
    /// "Make it a mission".
    pub heading: String,
    /// Idea title, shown read-only.
    pub title: String,
    /// Estimate choices.
    pub estimates: Vec<EstimateChoiceView>,
    /// Lane labels in [`Lane::ALL`] order.
    pub lanes: [String; 3],
    /// Selected lane.
    pub lane: Lane,
    /// Confirm label.
    pub action: String,
    /// Cancel label.
    pub cancel: String,
}

/// Whether the new-block form creates a plan or logs actual work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    /// A block in the Plan column.
    Planned,
    /// Actual-only work, projected as done immediately.
    Actual,
}

/// The new-block form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewBlockView {
    /// "New block".
    pub heading: String,
    /// Mission title when the form was opened from the backlog.
    pub task_title: Option<String>,
    /// Free-text title, used when there is no task.
    pub title: String,
    /// Placeholder for the free-text title.
    pub title_placeholder: String,
    /// Whether the title input is editable.
    pub editable_title: bool,
    /// Lane labels in [`Lane::ALL`] order.
    pub lanes: [String; 3],
    /// Selected lane.
    pub lane: Lane,
    /// Label above the start stepper.
    pub start_label: String,
    /// Formatted start ("09:00").
    pub start: String,
    /// Label above the duration stepper.
    pub duration_label: String,
    /// Formatted duration ("45 min").
    pub duration: String,
    /// Plan or actual.
    pub kind: BlockKind,
    /// Label of the Plan toggle.
    pub plan_label: String,
    /// Label of the Actual toggle.
    pub actual_label: String,
    /// Primary button label.
    pub primary: String,
    /// Cancel button label.
    pub cancel: String,
}

/// One action in the block inspector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockAction {
    /// Start recording at the current minute.
    StartNow,
    /// Stop recording at the current minute.
    StopNow,
    /// Move the planned interval 15 minutes earlier.
    MoveEarlier,
    /// Move the planned interval 15 minutes later.
    MoveLater,
    /// Extend the planned interval by 15 minutes.
    Longer,
    /// Shorten the planned interval by 15 minutes.
    Shorter,
    /// Confirm the block as done.
    MarkDone,
    /// Abandon the block.
    Drop,
}

/// A labelled inspector action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockActionView {
    /// Action to run.
    pub action: BlockAction,
    /// Button label.
    pub label: String,
    /// Whether this is the pane's main action.
    pub primary: bool,
}

/// The manual actual-interval form in the block inspector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActualEditorView {
    /// "Actual interval".
    pub label: String,
    /// Label above the start stepper.
    pub start_label: String,
    /// Label above the end stepper.
    pub end_label: String,
    /// Formatted start, "09:05".
    pub start: String,
    /// Formatted end, "09:55".
    pub end: String,
    /// "Record actual" or "Update actual".
    pub action: String,
}

/// The inspector for an existing block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockEditorView {
    /// "Block".
    pub heading: String,
    /// Resolved title.
    pub title: String,
    /// "08:00 – 09:30 · Focus · Planned".
    pub meta: String,
    /// Manual actual-interval form, when the block can still be recorded.
    pub actual: Option<ActualEditorView>,
    /// Available actions.
    pub actions: Vec<BlockActionView>,
    /// Back button label.
    pub back: String,
}

/// The open editor, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorView {
    /// New block form.
    New(Box<NewBlockView>),
    /// Existing block inspector.
    Existing(Box<BlockEditorView>),
}

/// What happens to blocks that were never finished.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShutdownPolicy {
    /// Copy them to tomorrow.
    #[default]
    MoveToTomorrow,
    /// Abandon them.
    Drop,
    /// Leave them in the closed day.
    Keep,
}

impl ShutdownPolicy {
    /// Policies in display order.
    pub const ALL: [Self; 3] = [Self::MoveToTomorrow, Self::Drop, Self::Keep];
}

/// One policy choice in the shutdown panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShutdownPolicyView {
    /// Policy carried by the button.
    pub policy: ShutdownPolicy,
    /// Formatted label.
    pub label: String,
    /// Whether this is the current choice.
    pub selected: bool,
}

/// The shutdown panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShutdownView {
    /// "Close the day".
    pub heading: String,
    /// Count of unfinished blocks, already formatted.
    pub summary: String,
    /// Label above the note input.
    pub note_label: String,
    /// Placeholder for the note input.
    pub note_placeholder: String,
    /// Current note, owned by the application state.
    pub note: String,
    /// Resolution choices.
    pub policies: Vec<ShutdownPolicyView>,
    /// Primary button label.
    pub action: String,
}

/// The gentle banner that asks the user to accept a seeded plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPlanView {
    /// One calm sentence.
    pub message: String,
    /// Confirm button label.
    pub confirm: String,
    /// Dismiss button label.
    pub edit: String,
}

/// Zoom controls for the day timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoomView {
    /// Current zoom, such as "100%".
    pub label: String,
    /// Whether the timeline can widen.
    pub can_zoom_in: bool,
    /// Whether the timeline can tighten.
    pub can_zoom_out: bool,
}

/// One row in the keyboard shortcut sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutEntryView {
    /// Keys to press, such as "?" or "↑ / ↓".
    pub keys: String,
    /// What the shortcut does.
    pub label: String,
}

/// The keyboard shortcut sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutSheetView {
    /// "Keyboard".
    pub heading: String,
    /// "Press ? again to close".
    pub hint: String,
    /// Shortcut rows in display order.
    pub entries: Vec<ShortcutEntryView>,
    /// Close button label.
    pub close: String,
}

/// The command palette.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteView {
    /// "Command".
    pub heading: String,
    /// One calm line of syntax examples.
    pub hint: String,
    /// Placeholder for the command input.
    pub placeholder: String,
    /// Current command, owned by the application state.
    pub value: String,
    /// Label of the run button.
    pub action: String,
    /// Why the last command did not run, clear when the field is still valid.
    pub error: Option<String>,
    /// Close button label.
    pub close: String,
}

/// A complete day.
#[derive(Clone, Debug, PartialEq)]
pub struct DayView {
    /// Product name for the top bar.
    pub brand: String,
    /// Large title ("Thursday 19").
    pub title: String,
    /// Secondary line ("November · Week 47").
    pub subtitle: String,
    /// Header of the left timeline column ("Plan").
    pub plan_label: String,
    /// Small hint under the plan header ("What you intended").
    pub plan_hint: String,
    /// Header of the right timeline column ("Actual").
    pub actual_label: String,
    /// Small hint under the actual header ("What happened").
    pub actual_hint: String,
    /// Zoom controls for the timeline.
    pub zoom: ZoomView,
    /// Hour labels, `00:00` through `24:00`, supplied by i18n.
    pub axis: Vec<String>,
    /// Intended blocks.
    pub plan: Vec<BlockView>,
    /// Recorded blocks.
    pub actual: Vec<BlockView>,
    /// Minute under the now-line, or `None` when the page shows another day.
    pub now_line: Option<u16>,
    /// Keystone mission, if one is set.
    pub keystone: Option<KeystoneView>,
    /// Buffer meter for the top bar.
    pub buffer: BufferView,
    /// Guardian button label.
    pub guardian: String,
    /// Label of the day tab.
    pub day_tab: String,
    /// Label of the garden tab.
    pub garden_tab: String,
    /// Drawer, docked or floating.
    pub drawer: DrawerView,
    /// Whether the floating drawer is open in the narrow fallback.
    pub drawer_open: bool,
    /// Promotion form, when an idea is being promoted.
    pub promotion: Option<PromotionView>,
    /// Open editor, which replaces the drawer body.
    pub editor: Option<EditorView>,
    /// Shutdown panel, open while the day is still open.
    pub shutdown: Option<ShutdownView>,
    /// Guardian suggestion waiting for an answer.
    pub guardian_card: Option<GuardianView>,
    /// Keyboard shortcut sheet, when the user asked for it.
    pub shortcuts: Option<ShortcutSheetView>,
    /// Command palette, while the user is typing one.
    pub palette: Option<PaletteView>,
    /// Banner for a seeded plan that still needs confirmation.
    pub pending_plan: Option<PendingPlanView>,
    /// One calm error line, clear when there is nothing to report.
    pub notice: Option<String>,
}

/// Messages emitted by the day page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DayMessage {
    /// Stay on the day page.
    OpenDay,
    /// Switch to the weekly garden.
    OpenGarden,
    /// Open the guardian pane.
    Guardian,
    /// Widen the timeline by one zoom stop.
    ZoomIn,
    /// Tighten the timeline by one zoom stop.
    ZoomOut,
    /// Return the timeline to the default zoom.
    ZoomReset,
    /// Show or hide the keyboard shortcut sheet.
    ToggleShortcuts,
    /// Show or hide the command palette.
    TogglePalette,
    /// The palette command changed.
    PaletteChanged(String),
    /// Run the typed palette command.
    PaletteSubmit,
    /// Close the palette without running its command.
    PaletteClose,
    /// The timeline scrolled to a vertical offset, in logical pixels.
    TimelineScrolled(u32),
    /// Show another drawer pane.
    SelectDrawer(DrawerTab),
    /// Open the floating drawer on a pane in the narrow fallback.
    OpenDrawer(DrawerTab),
    /// Close the floating drawer.
    CloseDrawer,
    /// Run the active pane's primary action.
    DrawerAction,
    /// Select a block for the inspector.
    SelectBlock {
        /// Source index in the application's block list.
        source: usize,
    },
    /// The capture input changed.
    CaptureChanged(String),
    /// Add the captured idea.
    CaptureSubmit,
    /// Run an inline action on a backlog row.
    BacklogAction {
        /// Source index in the application backlog.
        source: usize,
        /// Action to run.
        action: BacklogAction,
    },
    /// Choose the estimate for the idea being promoted.
    SelectPromotionEstimate(u16),
    /// Choose the lane for the idea being promoted.
    SelectPromotionLane(Lane),
    /// Confirm the promotion.
    ConfirmPromotion,
    /// Close the promotion form.
    CancelPromotion,
    /// Open an empty new-block form.
    BeginNewBlock,
    /// The new block's title changed.
    EditorTitleChanged(String),
    /// Choose a lane in the new-block form.
    EditorSelectLane(Lane),
    /// Switch the new-block form between Plan and Actual.
    EditorSelectKind(BlockKind),
    /// Shift the start by a number of 15-minute steps.
    EditorStartDelta(i16),
    /// Change the duration by a number of 15-minute steps.
    EditorDurationDelta(i16),
    /// Shift the custom actual start by a number of five-minute steps.
    EditorActualStartDelta(i16),
    /// Shift the custom actual end by a number of five-minute steps.
    EditorActualEndDelta(i16),
    /// Record the custom actual interval.
    EditorRecordActual,
    /// Shift every unstarted planned block 15 minutes earlier.
    ShiftDayEarlier,
    /// Shift every unstarted planned block 15 minutes later.
    ShiftDayLater,
    /// Save the new block.
    EditorSubmit,
    /// Close the editor.
    EditorClose,
    /// Run an action in the inspector.
    EditorAction(BlockAction),
    /// The shutdown note changed.
    ShutdownNoteChanged(String),
    /// Choose how to resolve unfinished blocks.
    SelectShutdownPolicy(ShutdownPolicy),
    /// Accept the seeded plan.
    ConfirmMorning,
    /// Hide the seeded-plan banner without confirming.
    DismissDraft,
    /// Commit a block drag or resize from the timeline.
    CommitBlockDrag {
        /// Source index in the application's block list.
        source: usize,
        /// How the gesture changed the block.
        kind: BlockDragKind,
        /// New start, minutes since local midnight.
        start: u16,
        /// New end, minutes since local midnight.
        end: u16,
    },
    /// Answer the guardian's current suggestion.
    AnswerGuardian(GuardianAnswer),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_duration_is_clamped_to_the_day() {
        let mut block = BlockView {
            source: 0,
            title: "Write".to_owned(),
            lane: Lane::Focus,
            start: 540,
            end: 630,
            time: "09:00 – 10:30".to_owned(),
            keystone: false,
            unplanned: false,
            draggable: true,
        };

        assert_eq!(block.minutes(), 90);

        block.start = 1400;
        block.end = 1600;

        assert_eq!(block.minutes(), 40);
    }

    #[test]
    fn drawer_tabs_have_a_stable_order() {
        assert_eq!(DrawerTab::Backlog.index(), 0);
        assert_eq!(DrawerTab::Shutdown.index(), 1);
        assert_eq!(DrawerTab::Guardian.index(), 2);
        assert_eq!(DrawerTab::ALL[1], DrawerTab::Shutdown);
    }

    #[test]
    fn shutdown_policies_have_a_stable_order() {
        assert_eq!(
            ShutdownPolicy::ALL,
            [
                ShutdownPolicy::MoveToTomorrow,
                ShutdownPolicy::Drop,
                ShutdownPolicy::Keep
            ]
        );
        assert_eq!(ShutdownPolicy::default(), ShutdownPolicy::MoveToTomorrow);
    }

    #[test]
    fn lane_order_matches_the_editor_and_legend() {
        assert_eq!(Lane::ALL, [Lane::Focus, Lane::Shallow, Lane::Rest]);
    }
}
