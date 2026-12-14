//! Fluent bundles and locale negotiation for Verdant.
//!
//! The crate owns the embedded `en` and `es` bundles and turns message keys into strings.
//! It holds no business rules: widgets receive finished text from view models, and this
//! crate is only used by the composition root.
//!
//! Locale negotiation follows the design: `auto` reads the system locale, then falls back
//! to English. Explicit `en` and `es` always win.
//!
//! # Example
//!
//! ```
//! use verdant_i18n::{Locale, Translations, Value};
//!
//! let translations = Translations::load(Locale::Es)?;
//! let title = translations.format("week-title", &[("number", Value::Number(47))]);
//!
//! assert_eq!(title, "Semana 47");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![deny(missing_docs)]

use std::fmt;
use std::str::FromStr;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use thiserror::Error;
use unic_langid::LanguageIdentifier;

const ENGLISH: &str = include_str!("../../../locales/en/verdant.ftl");
const SPANISH: &str = include_str!("../../../locales/es/verdant.ftl");

/// A supported interface language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Locale {
    /// English.
    En,
    /// Spanish.
    Es,
}

impl Locale {
    /// Every supported locale, in display order.
    pub const ALL: [Self; 2] = [Self::En, Self::Es];

    /// Returns the BCP 47 tag (`en` or `es`).
    pub const fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
        }
    }

    /// Resolves the configured preference against a system locale tag.
    ///
    /// `preference` is `auto`, `en` or `es`. When it is `auto`, `system` is inspected for
    /// an `es` prefix; anything else falls back to English.
    pub fn resolve(preference: &str, system: Option<&str>) -> Self {
        match preference.trim().to_ascii_lowercase().as_str() {
            "en" => Self::En,
            "es" => Self::Es,
            _ => match system {
                Some(tag) if tag.trim().to_ascii_lowercase().starts_with("es") => Self::Es,
                _ => Self::En,
            },
        }
    }

    fn language_identifier(self) -> Result<LanguageIdentifier, I18nError> {
        LanguageIdentifier::from_str(self.tag())
            .map_err(|error| I18nError::Locale(format!("{}: {error}", self.tag())))
    }
}

/// The first non-empty locale environment variable, if any.
///
/// `LC_ALL` wins over `LC_MESSAGES`, which wins over `LANG`.
pub fn system_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
}

/// A value passed to a Fluent message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    /// Free text, such as a guardian name or a month.
    Text(&'a str),
    /// A whole number, used for plurals.
    Number(u32),
}

/// One loaded locale bundle.
pub struct Translations {
    locale: Locale,
    bundle: FluentBundle<FluentResource>,
}

impl Translations {
    /// Loads the embedded bundle for `locale`.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError`] when the embedded Fluent source cannot be parsed or added to
    /// the bundle. The sources ship with the binary, so this only happens after a bad edit.
    pub fn load(locale: Locale) -> Result<Self, I18nError> {
        let source = match locale {
            Locale::En => ENGLISH,
            Locale::Es => SPANISH,
        };
        let language = locale.language_identifier()?;
        let resource =
            FluentResource::try_new(source.to_owned()).map_err(|(_, errors)| I18nError::Parse {
                locale: locale.tag(),
                message: join(errors.iter()),
            })?;
        let mut bundle = FluentBundle::new(vec![language]);
        bundle.set_use_isolating(false);
        bundle
            .add_resource(resource)
            .map_err(|errors| I18nError::Bundle {
                locale: locale.tag(),
                message: join(errors.iter()),
            })?;

        Ok(Self { locale, bundle })
    }

    /// Returns the loaded locale.
    pub const fn locale(&self) -> Locale {
        self.locale
    }

    /// Returns whether a message id exists in this bundle.
    pub fn has(&self, key: &str) -> bool {
        self.bundle.get_message(key).is_some()
    }

    /// Formats a message without arguments.
    ///
    /// A missing key returns the key itself so the UI stays readable during development.
    pub fn text(&self, key: &str) -> String {
        self.format(key, &[])
    }

    /// Formats a message with named arguments.
    ///
    /// A missing key returns the key itself. Unknown arguments are ignored by Fluent.
    pub fn format(&self, key: &str, args: &[(&str, Value<'_>)]) -> String {
        let Some(message) = self.bundle.get_message(key) else {
            return key.to_owned();
        };
        let Some(pattern) = message.value() else {
            return key.to_owned();
        };

        let mut fluent_args = FluentArgs::new();

        for (name, value) in args {
            match *value {
                Value::Text(text) => fluent_args.set(*name, FluentValue::from(text)),
                Value::Number(number) => {
                    fluent_args.set(*name, FluentValue::from(i64::from(number)));
                }
            }
        }

        let mut errors = Vec::new();
        let text = self
            .bundle
            .format_pattern(pattern, Some(&fluent_args), &mut errors);

        text.into_owned()
    }
}

/// Failure while loading an embedded bundle.
#[derive(Debug, Error)]
pub enum I18nError {
    /// The locale tag is not valid BCP 47.
    #[error("invalid locale tag {0}")]
    Locale(String),
    /// The Fluent source has a syntax error.
    #[error("could not parse the {locale} bundle: {message}")]
    Parse {
        /// Locale tag being loaded.
        locale: &'static str,
        /// Parser diagnostics.
        message: String,
    },
    /// The resource could not be added to the bundle.
    #[error("could not register the {locale} bundle: {message}")]
    Bundle {
        /// Locale tag being loaded.
        locale: &'static str,
        /// Fluent diagnostics.
        message: String,
    },
}

fn join<'a>(errors: impl Iterator<Item = &'a (impl fmt::Display + 'a)>) -> String {
    errors
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: &[&str] = &[
        "app-name",
        "week-title",
        "week-range-same-month",
        "week-range-two-months",
        "export-week-title",
        "export-week-empty",
        "export-month-title",
        "export-month-empty",
        "export-range-title",
        "export-range-empty",
        "export-date",
        "week-summary-title",
        "week-hint",
        "week-kept-none",
        "week-kept-one",
        "week-kept-many",
        "week-kept-and-closed",
        "guardian-nothing-yet",
        "guardian-day-closed",
        "guardian-day-quiet",
        "guardian-unplanned",
        "guardian-drift",
        "guardian-mixed",
        "guardian-empty",
        "guardian-card-title",
        "guardian-accept",
        "guardian-dismiss",
        "guardian-mute",
        "guardian-rule-break",
        "guardian-rule-shutdown-time",
        "guardian-rule-unclosed-day",
        "day-title",
        "day-subtitle",
        "day-plan-label",
        "day-plan-hint",
        "day-actual-label",
        "day-actual-hint",
        "drawer-backlog",
        "drawer-shutdown",
        "drawer-guardian",
        "drawer-backlog-hint",
        "drawer-shutdown-hint",
        "drawer-guardian-hint",
        "drawer-shutdown-closed",
        "drawer-shutdown-open",
        "drawer-shutdown-action",
        "shutdown-title",
        "shutdown-summary-none",
        "shutdown-summary-one",
        "shutdown-summary-many",
        "shutdown-note-label",
        "shutdown-note-placeholder",
        "shutdown-policy-move",
        "shutdown-policy-drop",
        "shutdown-policy-keep",
        "draft-pending",
        "draft-confirm",
        "draft-edit",
        "keystone-label",
        "keystone-fallback",
        "buffer-label",
        "day-tab",
        "garden-tab",
        "block-untitled",
        "task-meta-idea",
        "task-meta-mission",
        "task-meta-mission-no-lane",
        "duration-zero",
        "duration-minutes",
        "duration-hours",
        "duration-hours-minutes",
        "percent",
        "lane-focus",
        "lane-shallow",
        "lane-rest",
        "backlog-promote",
        "backlog-plan",
        "backlog-keystone",
        "backlog-done",
        "backlog-drop",
        "drawer-capture-placeholder",
        "drawer-capture-add",
        "drawer-new-block",
        "promotion-title",
        "promotion-confirm",
        "promotion-cancel",
        "editor-new-title",
        "editor-edit-title",
        "editor-title-placeholder",
        "block-kind-plan",
        "block-kind-actual",
        "editor-save-plan",
        "editor-save-actual",
        "editor-start-label",
        "editor-duration-label",
        "editor-cancel",
        "editor-back",
        "block-meta",
        "block-start-now",
        "block-stop-now",
        "block-move-earlier",
        "block-move-later",
        "block-longer",
        "block-shorter",
        "block-mark-done",
        "block-drop",
        "block-state-planned",
        "block-state-active",
        "block-state-recorded",
        "block-state-done",
        "block-state-dropped",
        "block-state-moved",
        "error-overlap",
        "error-invalid-interval",
        "error-day-closed",
        "error-task-not-found",
        "error-task-not-mission",
        "error-task-not-idea",
        "error-day-not-found",
        "error-block-not-found",
        "error-suggestion-not-found",
        "error-block-not-started",
        "error-block-finished",
        "error-empty-title",
        "error-invalid-estimate",
        "error-store",
        "startup-store-locked",
        "startup-store-error",
        "cli-help",
        "cli-status-open",
        "cli-status-closed",
        "cli-status-keystone",
        "cli-status-no-keystone",
        "cli-status-empty",
        "cli-status-planned",
        "cli-status-actual",
        "cli-status-buffer",
        "cli-status-backlog",
        "cli-status-events",
        "cli-rebuild-done",
        "cli-idea-captured",
        "cli-block-planned",
        "cli-block-moved",
        "cli-block-retitled",
        "cli-task-done",
        "cli-task-dropped",
        "cli-break-taken",
        "cli-closed",
        "cli-closed-already",
        "cli-unfinished-none",
        "cli-unfinished-moved",
        "cli-unfinished-moved-some",
        "cli-unfinished-dropped",
        "cli-unfinished-kept",
        "cli-week-unfinished-none",
        "cli-week-unfinished-moved",
        "cli-week-unfinished-dropped",
        "cli-week-unfinished-kept",
        "cli-week-closed",
        "cli-week-nothing",
        "cli-week-skipped",
        "cli-ui-only",
        "cli-follow-hint",
        "cli-notice-closed",
        "cli-notice-no-buffer",
        "cli-error",
    ];

    fn translations(locale: Locale) -> Translations {
        Translations::load(locale).expect("embedded bundle loads")
    }

    #[test]
    fn every_locale_defines_the_same_core_keys() {
        for locale in Locale::ALL {
            let translations = translations(locale);

            for key in KEYS {
                assert!(translations.has(key), "{} is missing {key}", locale.tag());
            }

            for index in 0..7 {
                assert!(translations.has(&format!("weekday-{index}")));
            }

            for index in 1..=12 {
                assert!(translations.has(&format!("month-{index}")));
            }
        }
    }

    #[test]
    fn english_and_spanish_differ() {
        let english = translations(Locale::En);
        let spanish = translations(Locale::Es);

        assert_eq!(english.text("week-summary-title"), "This week");
        assert_eq!(spanish.text("week-summary-title"), "Esta semana");
        assert_eq!(english.text("app-name"), spanish.text("app-name"));
    }

    #[test]
    fn plural_messages_use_the_count() {
        let english = translations(Locale::En);
        let one = english.format("guardian-unplanned", &[("count", Value::Number(1))]);
        let many = english.format("guardian-unplanned", &[("count", Value::Number(3))]);

        assert!(one.starts_with("One unplanned block"), "{one}");
        assert!(many.starts_with("3 unplanned blocks"), "{many}");
    }

    #[test]
    fn spanish_plurals_use_its_own_rules() {
        let spanish = translations(Locale::Es);
        let one = spanish.format("guardian-unplanned", &[("count", Value::Number(1))]);
        let many = spanish.format("guardian-unplanned", &[("count", Value::Number(3))]);

        assert!(one.starts_with("Un bloque no planificado"), "{one}");
        assert!(many.starts_with("3 bloques no planificados"), "{many}");
    }

    #[test]
    fn nested_plurals_combine_two_counts() {
        let english = translations(Locale::En);
        let text = english.format(
            "week-kept-and-closed",
            &[("kept", Value::Number(2)), ("closed", Value::Number(3))],
        );

        assert!(text.contains("2 keystones kept"), "{text}");
        assert!(text.contains("3 days closed"), "{text}");
        assert!(text.contains("Rest is part of the plan."), "{text}");
    }

    #[test]
    fn guardian_name_is_an_argument() {
        let spanish = translations(Locale::Es);
        let text = spanish.format(
            "drawer-guardian-hint",
            &[("name", Value::Text("Hortelado"))],
        );

        assert_eq!(text, "Hortelado habla solo cuando se lo pides.");
    }

    #[test]
    fn missing_keys_are_visible_not_fatal() {
        let english = translations(Locale::En);

        assert_eq!(english.text("does-not-exist"), "does-not-exist");
    }

    #[test]
    fn locale_preference_and_system_tags_resolve() {
        assert_eq!(Locale::resolve("es", Some("en_US.UTF-8")), Locale::Es);
        assert_eq!(Locale::resolve("en", Some("es_ES.UTF-8")), Locale::En);
        assert_eq!(Locale::resolve("auto", Some("es_ES.UTF-8")), Locale::Es);
        assert_eq!(Locale::resolve("auto", Some("en_US.UTF-8")), Locale::En);
        assert_eq!(Locale::resolve("auto", Some("C")), Locale::En);
        assert_eq!(Locale::resolve("auto", None), Locale::En);
        assert_eq!(Locale::resolve("fr", Some("es_ES.UTF-8")), Locale::Es);
    }

    #[test]
    fn formatted_text_has_no_isolation_marks() {
        let english = translations(Locale::En);
        let text = english.format("week-title", &[("number", Value::Number(47))]);

        assert_eq!(text, "Week 47");
        assert!(!text.contains('\u{2068}'));
    }
}
