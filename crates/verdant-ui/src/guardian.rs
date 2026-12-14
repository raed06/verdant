//! View models shared by the guardian surfaces.
//!
//! The guardian appears in the day drawer and in the week drawer. Both show the same
//! card and offer the same three answers, so the copy and the answer type live here
//! instead of in either page.

/// What the user decided about a guardian suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardianAnswer {
    /// Run the proposed command.
    Accept,
    /// Hide the card for now.
    Dismiss,
    /// Silence the rule for the rest of the day.
    Mute,
}

/// The guardian's card in a drawer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardianView {
    /// Small heading above the rationale.
    pub heading: String,
    /// Why the guardian is speaking.
    pub message: String,
    /// Accept button label.
    pub accept: String,
    /// Dismiss button label.
    pub dismiss: String,
    /// Mute button label.
    pub mute: String,
}
