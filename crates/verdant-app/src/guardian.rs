//! The guardian port and the suggestion state folded from the event log.
//!
//! Rules are pure and live in `verdant-guardian`. The application layer owns the port, the
//! persisted suggestion state and the commands an accepted suggestion runs.

use std::collections::{BTreeMap, BTreeSet};

use time::OffsetDateTime;
use verdant_domain::{
    Event, EventEnvelope, GuardianCommand, MinuteOfDay, RuleId, SuggestionAnswer, SuggestionId,
};

use crate::projection::{DayReadModel, TaskReadModel};

/// One suggestion proposed by a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// Rule that produced it.
    pub rule: RuleId,
    /// Command the user may accept.
    pub command: GuardianCommand,
    /// Fluent key for the rationale.
    pub rationale_key: &'static str,
    /// Higher values are shown first.
    pub priority: u8,
}

/// Everything a rule may observe. Rules receive no store and no clock.
pub struct GuardianContext<'a> {
    /// Current wall-clock minute.
    pub now: MinuteOfDay,
    /// Day being reviewed.
    pub day: &'a DayReadModel,
    /// Previous day, when it has events.
    pub yesterday: Option<&'a DayReadModel>,
    /// Open tasks, ideas first.
    pub tasks: &'a [TaskReadModel],
}

/// A pure rule engine.
pub trait Guardian {
    /// Returns the suggestions that currently apply, in no particular order.
    fn evaluate(&self, context: &GuardianContext<'_>) -> Vec<Suggestion>;
}

/// Engine used by tests and by builds that do not wire the real guardian yet.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoGuardian;

impl Guardian for NoGuardian {
    fn evaluate(&self, _context: &GuardianContext<'_>) -> Vec<Suggestion> {
        Vec::new()
    }
}

/// The suggestion currently waiting for an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestionReadModel {
    /// Stable identifier.
    pub id: SuggestionId,
    /// Rule that produced it.
    pub rule: RuleId,
    /// Command to run when accepted.
    pub command: GuardianCommand,
    /// Fluent key for the rationale.
    pub rationale_key: String,
}

/// How long a dismissed rule stays quiet before it may speak again.
pub const DISMISS_COOLDOWN: time::Duration = time::Duration::minutes(20);

/// Guardian state for one day.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuardianReadModel {
    /// The suggestion waiting for an answer, if any.
    pub suggestion: Option<SuggestionReadModel>,
    /// Rules silenced for the rest of the day.
    pub suppressed: Vec<RuleId>,
    /// Rules whose suggestion was accepted today.
    pub accepted: Vec<RuleId>,
    /// When each rule was last dismissed, used for the cooldown.
    pub dismissed_at: BTreeMap<RuleId, OffsetDateTime>,
}

impl GuardianReadModel {
    /// Returns `true` while a dismissed rule is still cooling down.
    pub fn is_cooling_down(&self, rule: RuleId, now: OffsetDateTime) -> bool {
        self.dismissed_at
            .get(&rule)
            .is_some_and(|at| now - *at < DISMISS_COOLDOWN)
    }
}

/// Folds guardian events into the state the drawer renders.
///
/// A muted rule stays quiet for the rest of the day. A dismissed rule is quiet for
/// [`DISMISS_COOLDOWN`] and may then return. Accepted suggestions are not suppressed: their
/// command changes the day, which is what stops the rule from firing again.
pub(crate) fn state(events: &[EventEnvelope]) -> GuardianReadModel {
    let mut suggestions = BTreeMap::new();
    let mut answered = BTreeSet::new();
    let mut suppressed = BTreeSet::new();
    let mut accepted = BTreeSet::new();
    let mut dismissed_at = BTreeMap::new();

    for envelope in events {
        match &envelope.payload {
            Event::GuardianSuggested {
                suggestion,
                rule,
                command,
                rationale_key,
            } => {
                suggestions.insert(
                    *suggestion,
                    SuggestionReadModel {
                        id: *suggestion,
                        rule: *rule,
                        command: *command,
                        rationale_key: rationale_key.clone(),
                    },
                );
            }
            Event::GuardianAnswered {
                suggestion,
                rule,
                answer,
            } => {
                answered.insert(*suggestion);

                match answer {
                    SuggestionAnswer::Dismissed => {
                        dismissed_at.insert(*rule, envelope.at);
                    }
                    SuggestionAnswer::Muted => {
                        suppressed.insert(*rule);
                    }
                    SuggestionAnswer::Accepted => {
                        accepted.insert(*rule);
                    }
                }
            }
            _ => {}
        }
    }

    let suggestion = suggestions
        .values()
        .find(|suggestion| !answered.contains(&suggestion.id))
        .cloned();

    GuardianReadModel {
        suggestion,
        suppressed: suppressed.into_iter().collect(),
        accepted: accepted.into_iter().collect(),
        dismissed_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;
    use verdant_domain::{Actor, DayId, Minutes};

    fn day() -> DayId {
        DayId::parse_iso("2026-11-19").expect("valid date")
    }

    fn envelope(payload: Event) -> EventEnvelope {
        EventEnvelope::new(
            uuid::Uuid::now_v7(),
            datetime!(2026-11-19 14:32 UTC),
            day(),
            Actor::Guardian,
            payload,
        )
    }

    #[test]
    fn a_suggestion_stays_active_until_it_is_answered() {
        let id = SuggestionId::now();
        let active = state(&[envelope(suggestion_event(id))]);

        assert_eq!(active.suggestion.expect("suggestion").id, id);

        let answered = state(&[
            envelope(suggestion_event(id)),
            envelope(Event::GuardianAnswered {
                suggestion: id,
                rule: RuleId::Break,
                answer: SuggestionAnswer::Accepted,
            }),
        ]);

        assert!(answered.suggestion.is_none());
        assert!(answered.suppressed.is_empty());
        assert_eq!(answered.accepted, vec![RuleId::Break]);
    }

    #[test]
    fn muting_suppresses_the_rule_for_the_day() {
        let id = SuggestionId::now();
        let state = state(&[
            envelope(suggestion_event(id)),
            envelope(Event::GuardianAnswered {
                suggestion: id,
                rule: RuleId::Break,
                answer: SuggestionAnswer::Muted,
            }),
        ]);

        assert!(state.suggestion.is_none());
        assert_eq!(state.suppressed, vec![RuleId::Break]);
        assert!(state.dismissed_at.is_empty());
    }

    #[test]
    fn dismissing_starts_a_cooldown_but_does_not_mute_the_rule() {
        let id = SuggestionId::now();
        let state = state(&[
            envelope(suggestion_event(id)),
            envelope(Event::GuardianAnswered {
                suggestion: id,
                rule: RuleId::Break,
                answer: SuggestionAnswer::Dismissed,
            }),
        ]);
        let dismissed_at = datetime!(2026-11-19 14:32 UTC);

        assert!(state.suggestion.is_none());
        assert!(state.suppressed.is_empty());
        assert!(state.is_cooling_down(RuleId::Break, dismissed_at));
        assert!(!state.is_cooling_down(RuleId::Break, dismissed_at + DISMISS_COOLDOWN));
    }

    fn suggestion_event(id: SuggestionId) -> Event {
        Event::GuardianSuggested {
            suggestion: id,
            rule: RuleId::Break,
            command: GuardianCommand::TakeBreak {
                minutes: Minutes(10),
            },
            rationale_key: "guardian-rule-break".to_owned(),
        }
    }
}
