# Verdant — English (source locale)

app-name = Verdant

week-title = Week { $number }
week-range-same-month = { $start } – { $end } { $month }
week-range-two-months = { $startDay } { $startMonth } – { $endDay } { $endMonth }
week-summary-title = This week
week-hint = Select a plot to open its day.

week-kept-none = Nothing is fixed yet. One mission is enough.
week-kept-one = One keystone kept. Leave tomorrow afternoon open.
week-kept-many = { $count ->
    [one] One keystone kept. The week still has room.
   *[other] { $count } keystones kept. The week still has room.
  }
week-kept-and-closed = { $kept ->
    [one] One keystone kept and
   *[other] { $kept } keystones kept and
  } { $closed ->
    [one] one day closed.
   *[other] { $closed } days closed.
  } Rest is part of the plan.

guardian-nothing-yet = Nothing to watch yet.
guardian-day-closed = The day is closed. Nothing else needs you.
guardian-day-quiet = Nothing needs your attention.
guardian-unplanned = { $count ->
    [one] One unplanned block. It still counts.
   *[other] { $count } unplanned blocks. The plan bent; it did not break.
  }
guardian-drift = { $count ->
    [one] One block drifted from the plan. The rest of the day is still yours.
   *[other] { $count } blocks drifted from the plan. The rest of the day is still yours.
  }
guardian-mixed = { $drift ->
    [one] One block drifted
   *[other] { $drift } blocks drifted
  } and { $unplanned ->
    [one] one arrived unplanned.
   *[other] { $unplanned } arrived unplanned.
  } Keep the next hour small.
guardian-empty = Quiet for now. Nothing needs your attention.
guardian-card-title = A gentle suggestion
guardian-accept = Do it
guardian-dismiss = Not now
guardian-mute = Mute today
guardian-close = Close
guardian-rule-break = You have been working for a while. Ten minutes away would help.
guardian-rule-shutdown-time = The day window has ended. Close it and let tomorrow start fresh.
guardian-rule-unclosed-day = Yesterday was never closed. Closing it keeps your plans honest.
guardian-rule-overload = Today is almost fully planned. Moving the smallest open block to tomorrow leaves room to breathe.
guardian-rule-no-buffer = Less than thirty minutes of buffer are left. Moving one block to tomorrow protects them.
guardian-rule-unmarked-block = A planned block ended a while ago and is still unmarked. Mark it done if it happened.
guardian-rule-task-too-big = A mission is longer than the largest free gap left today. Plan the part that fits, or split it.
guardian-rule-backlog-bloat = The backlog has grown past a dozen items. A short pruning pass keeps it useful.
guardian-rule-drift = The day has drifted from the plan several times. Shift what is left to start from now.

day-title = { $weekday } { $day }
day-subtitle = { $month } · Week { $week }
day-plan-label = Plan
day-plan-hint = What you intended
day-actual-label = Actual
day-actual-hint = What happened
day-zoom-level = { $percent }%
day-drawer-close = Close

drawer-backlog = Backlog
drawer-shutdown = Shutdown
drawer-guardian = Guardian
drawer-backlog-hint = Pick a mission to plan it.
drawer-shutdown-hint = Closing keeps unfinished missions in the backlog.
drawer-guardian-hint = { $name } speaks only when you ask.
drawer-shutdown-closed = The day is closed. Tomorrow can wait until morning.
drawer-shutdown-open = The day closes here, not at midnight. Unfinished missions stay in the backlog.
drawer-shutdown-action = Close the day

shutdown-title = Close the day
shutdown-summary-none = Nothing was left unfinished.
shutdown-summary-one = One block was left unfinished.
shutdown-summary-many = { $count ->
    [one] One block was left unfinished.
   *[other] { $count } blocks were left unfinished.
  }
shutdown-note-label = A line for tomorrow
shutdown-note-placeholder = What should tomorrow remember?
shutdown-policy-move = Move to tomorrow
shutdown-policy-drop = Drop them
shutdown-policy-keep = Leave them

draft-pending = Tomorrow's plan is waiting. Confirm it when you are ready.
draft-confirm = Confirm plan
draft-edit = Edit first

keystone-label = Keystone
keystone-fallback = Keystone mission
buffer-label = Buffer
day-tab = Day
garden-tab = Garden

block-untitled = Untitled block
task-meta-idea = No estimate · Idea
task-meta-mission = { $duration } · { $lane }
task-meta-mission-no-lane = { $duration }

duration-zero = 0
duration-minutes = { $minutes }m
duration-hours = { $hours }h
duration-hours-minutes = { $hours }h { $minutes }m
percent = { $value }%

lane-focus = Focus
lane-shallow = Shallow
lane-rest = Rest

backlog-promote = Promote
backlog-plan = Plan
backlog-keystone = Keystone
backlog-done = Done
backlog-drop = Drop

drawer-capture-placeholder = Capture an idea
drawer-capture-add = Add
drawer-new-block = New block
day-shift-label = Shift the plan
day-shift-earlier = 15 min earlier
day-shift-later = 15 min later
palette-heading = Command
palette-hint = add "review PR" 30m tomorrow · export day · move block 3 to 15:00
palette-placeholder = Type a command
palette-action = Run
palette-close = Close
palette-error-empty = Type a command, like add "review PR" 30m tomorrow.
palette-error-command = Verdant does not know that command yet.
palette-error-title = Put the title in quotes.
palette-error-quote = Close the title with a quote.
palette-error-duration = Add a duration, like 30m or 1h.
palette-error-invalid-duration = That duration does not fit the day. Try 30m or 1h.
palette-error-time = Use a time between 00:00 and 24:00.
palette-error-block = Use a block number, like move block 3 to 15:00.
palette-error-task = Use a backlog number, like done mission 2.
palette-error-trailing = That command has extra words Verdant does not understand.

export-notes = Notes
export-week-title = Week { $number } · { $year }
export-week-empty = Nothing was recorded this week.
export-month-title = { $month } { $year }
export-month-empty = Nothing was recorded this month.
export-range-title = { $start } – { $end }
export-range-empty = Nothing was recorded in this range.
export-date = { $day } { $month } { $year }
export-no-plan = No blocks planned.
export-no-actual = No time recorded.
export-unplanned-tag = (unplanned)
export-buffer = Buffer: { $duration }
export-breaks = Breaks: { $duration }
export-unplanned = Unplanned: { $duration }
export-closed = Closed at { $time }
export-closing-note = Closing note
export-saved = Saved to { $path }
export-failed = Could not save the export: { $reason }
shortcuts-heading = Keyboard
shortcuts-hint = Press ? again to close
shortcuts-palette = Command palette
shortcuts-sheet = Show this sheet
shortcuts-new-block = New block
shortcuts-backlog = Backlog
shortcuts-shutdown = Shutdown
shortcuts-guardian = Guardian
shortcuts-zoom = Zoom in or out
shortcuts-zoom-reset = Reset zoom
shortcuts-escape = Close a panel
shortcuts-tab = Move between fields
shortcuts-nudge = Move block 15 minutes
shortcuts-close = Close

promotion-title = Make it a mission
promotion-confirm = Make mission
promotion-cancel = Cancel

editor-new-title = New block
editor-edit-title = Block
editor-title-placeholder = What is this block for?
block-kind-plan = Plan
block-kind-actual = Actual
editor-save-plan = Plan block
editor-save-actual = Log actual
editor-start-label = Start
editor-duration-label = Duration
editor-cancel = Cancel
editor-back = Back
editor-actual-label = Actual interval
editor-end-label = End
editor-record-actual = Record actual
editor-update-actual = Update actual

block-meta = { $time } · { $lane } · { $state }
block-start-now = Start now
block-stop-now = Stop now
block-move-earlier = 15 min earlier
block-move-later = 15 min later
block-longer = 15 min longer
block-shorter = 15 min shorter
block-mark-done = Mark done
block-drop = Drop
block-state-planned = Planned
block-state-active = Recording
block-state-recorded = Recorded
block-state-done = Done
block-state-dropped = Dropped
block-state-moved = Moved

error-overlap = That block overlaps another one.
error-invalid-interval = That interval does not fit the day.
error-day-closed = The day is closed.
error-task-not-found = That mission is no longer open.
error-task-not-mission = Promote the idea first.
error-task-not-idea = That is already a mission.
error-day-not-found = That day could not be opened.
error-block-not-found = That block is gone.
error-suggestion-not-found = That suggestion is already settled.
error-block-not-started = Start the block before stopping it.
error-block-finished = That block is already finished.
error-empty-title = Write a title first.
error-invalid-estimate = Choose an estimate above zero.
error-store = The store could not be updated.
startup-store-locked = Verdant is already open in another window. Close it and try again.
startup-store-error = Verdant could not open its store: { $reason }

weekday-0 = Mon
weekday-1 = Tue
weekday-2 = Wed
weekday-3 = Thu
weekday-4 = Fri
weekday-5 = Sat
weekday-6 = Sun

month-1 = January
month-2 = February
month-3 = March
month-4 = April
month-5 = May
month-6 = June
month-7 = July
month-8 = August
month-9 = September
month-10 = October
month-11 = November
month-12 = December

# First run

onboarding-progress = Step { $step } of 3
onboarding-next = Continue
onboarding-back = Back
onboarding-finish = Start the day

onboarding-window-title = When does your day begin?
onboarding-window-body = Verdant treats this as the working window for the day. Time outside it stays unplanned.
onboarding-window-label = Day window
onboarding-start = Start
onboarding-end = End
onboarding-duration = { $duration } available

onboarding-keystone-title = Choose one keystone
onboarding-keystone-body = A keystone is the mission that would make today feel worthwhile if it were the only thing you finished.
onboarding-keystone-label = Today's keystone
onboarding-keystone-placeholder = Write the proposal
onboarding-keystone-hint = One mission, not a list. You can change it later.

onboarding-mission-title = Plant a first mission
onboarding-mission-body = A mission is a concrete piece of work with an estimate. It waits in the backlog until you plan a block for it.
onboarding-mission-label = First mission
onboarding-mission-placeholder = Read the brief
onboarding-mission-hint = Keep it small enough to finish.

onboarding-error-keystone = Give the keystone a name before continuing.
onboarding-error-mission = Give the first mission a name before starting.
error-invalid-window = The day window needs at least four hours without crossing midnight.

# Headless commands

cli-help =
    Usage: verdant-cli [options] <command>

    Commands:
      status    Show a day's plan, actual time and backlog.
      rebuild   Replay the event log into the projections.
      export    Print a day, a range or a digest as Markdown.
      run CMD   Run one palette command, like add "review PR" 30m tomorrow.
      close     Close a day or an ISO week; needs --unfinished move, drop or keep.

    Options:
      --day DATE     today, tomorrow or YYYY-MM-DD (default: today)
      --json         print status as stable JSON
      --follow       keep status refreshing as the store changes
      --notice       one line when the followed day closes or runs out of buffer
      --interval SEC refresh period in seconds, 1-60 (with --follow)
      --week         export or close the ISO week that contains --day
      --month        export the calendar month that contains --day
      --from DATE    first day of a custom export range
      --to DATE      last day of a custom export range (needs --from)
      --unfinished   move, drop or keep unfinished blocks (close only)
      --day-policy   DATE=move|drop|keep for one day of a week close
      --note TEXT    note for the closed day (close only; not with --week)
      --at HH:MM     closing minute instead of now (close only)
      --out PATH     write the export to a file instead of stdout
      --db PATH      override the database file
      --config PATH  override the config file
      -h, --help     show this help
      -V, --version  show the version

cli-status-open = Open
cli-status-closed = Closed at { $time }
cli-status-keystone = Keystone: { $title }
cli-status-no-keystone = No keystone
cli-status-empty = No events for this day.
cli-status-planned = Planned { $duration }
cli-status-actual = Actual { $duration }
cli-status-buffer = Buffer { $duration }
cli-status-backlog = Backlog: { $count } open
cli-status-events = Events: { $count }
cli-rebuild-done = Projections rebuilt from { $count } events.
cli-idea-captured = Captured "{ $title }" in the backlog.
cli-block-planned = Planned "{ $title }" from { $start } to { $end }.
cli-block-moved = Moved the block to { $start }–{ $end }.
cli-block-retitled = Renamed the block to "{ $title }".
cli-task-done = Marked "{ $title }" as done.
cli-task-dropped = Dropped "{ $title }".
cli-break-taken = Recorded a { $duration } break.
cli-closed = Closed { $day } at { $time }.
cli-closed-already = { $day } is already closed at { $time }.
cli-unfinished-none = No unfinished blocks.
cli-unfinished-moved =
    { $count ->
        [one] Moved one unfinished block to tomorrow.
       *[other] Moved { $count } unfinished blocks to tomorrow.
    }
cli-unfinished-moved-some =
    { $count ->
        [one] Moved one unfinished block to tomorrow; the rest stayed in the closed day.
       *[other] Moved { $count } unfinished blocks to tomorrow; the rest stayed in the closed day.
    }
cli-unfinished-dropped =
    { $count ->
        [one] Dropped one unfinished block.
       *[other] Dropped { $count } unfinished blocks.
    }
cli-unfinished-kept =
    { $count ->
        [one] Left one unfinished block in the closed day.
       *[other] Left { $count } unfinished blocks in the closed day.
    }
cli-week-unfinished-none = No unfinished blocks in the week.
cli-week-unfinished-moved =
    { $count ->
        [one] Moved one unfinished block to { $day }.
       *[other] Moved { $count } unfinished blocks to { $day }.
    }
cli-week-unfinished-dropped =
    { $count ->
        [one] Dropped one unfinished block.
       *[other] Dropped { $count } unfinished blocks.
    }
cli-week-unfinished-kept =
    { $count ->
        [one] Left one unfinished block in its closed day.
       *[other] Left { $count } unfinished blocks in their closed days.
    }
cli-week-closed =
    { $count ->
        [one] Closed one day in week { $week }.
       *[other] Closed { $count } days in week { $week }.
    }
cli-week-nothing = Nothing to close in week { $week }.
cli-week-skipped =
    { $count ->
        [one] Left one day untouched.
       *[other] Left { $count } days untouched.
    }
cli-ui-only = That command only works in the app.
cli-follow-hint = Refreshing every { $seconds }s. Press Ctrl-C to stop.
cli-notice-closed = The day closed at { $time }.
cli-notice-no-buffer = The day has no buffer left.
cli-error = verdant-cli: { $reason }
