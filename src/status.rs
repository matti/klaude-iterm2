//! Session state: from a hook event to a visible icon and a tab color.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// The session started; no input yet.
    Starting,
    /// Claude is working.
    Working,
    /// Waiting for you: a permission prompt or other input.
    NeedsInput,
    /// The turn is done, waiting for the next prompt.
    Idle,
    /// The session ended.
    Ended,
    /// A session that started before installation and runs no hooks. Its state
    /// is unknown and must not be presented as a guess.
    Adopted,
}

/// What to do with the tab's background color.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabColor {
    Set((u8, u8, u8)),
    /// Restore the profile's default color.
    Reset,
    /// Leave the color alone.
    Leave,
}

impl Status {
    /// Derives the state from a hook event. `notification_type` only matters
    /// for the `Notification` event.
    pub fn from_hook(event: &str, notification_type: Option<&str>) -> Option<Self> {
        Some(match event {
            "SessionStart" => Self::Starting,
            "UserPromptSubmit" => Self::Working,
            "Stop" | "StopFailure" => Self::Idle,
            "SessionEnd" => Self::Ended,
            "Notification" => match notification_type {
                Some("permission_prompt" | "elicitation_dialog" | "agent_needs_input") => {
                    Self::NeedsInput
                }
                Some("idle_prompt") => Self::Idle,
                // Other notifications (auth_success, elicitation_complete, ...)
                // say nothing about the state of the session.
                _ => return None,
            },
            _ => return None,
        })
    }

    /// The badge prefix. Single glyph and wide, so it reads at a glance.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Starting => "○",
            Self::Working => "●",
            Self::NeedsInput => "▲",
            Self::Idle => "✓",
            Self::Ended => "·",
            Self::Adopted => "",
        }
    }

    /// A short label for the `user.klaudeStatus` variable.
    pub fn label(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Working => "working",
            Self::NeedsInput => "needs-input",
            Self::Idle => "idle",
            Self::Ended => "ended",
            Self::Adopted => "unknown",
        }
    }

    pub fn tab_color(self) -> TabColor {
        match self {
            Self::Starting => TabColor::Set((70, 72, 84)),
            Self::Working => TabColor::Set((38, 96, 186)),
            Self::NeedsInput => TabColor::Set((198, 118, 22)),
            Self::Idle => TabColor::Set((34, 126, 72)),
            Self::Ended => TabColor::Reset,
            Self::Adopted => TabColor::Leave,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_lifecycle_events() {
        assert_eq!(Status::from_hook("SessionStart", None), Some(Status::Starting));
        assert_eq!(Status::from_hook("UserPromptSubmit", None), Some(Status::Working));
        assert_eq!(Status::from_hook("Stop", None), Some(Status::Idle));
        assert_eq!(Status::from_hook("SessionEnd", None), Some(Status::Ended));
    }

    #[test]
    fn notification_type_selects_status() {
        let permission = Status::from_hook("Notification", Some("permission_prompt"));
        assert_eq!(permission, Some(Status::NeedsInput));
        assert_eq!(Status::from_hook("Notification", Some("idle_prompt")), Some(Status::Idle));
    }

    #[test]
    fn uninteresting_events_are_ignored() {
        assert_eq!(Status::from_hook("Notification", Some("auth_success")), None);
        assert_eq!(Status::from_hook("PreToolUse", None), None);
    }

    #[test]
    fn adopted_session_never_claims_a_state() {
        // A hookless session must not be colored: the color would freeze and lie.
        assert_eq!(Status::Adopted.tab_color(), TabColor::Leave);
        assert!(Status::Adopted.icon().is_empty());
    }

    #[test]
    fn ended_session_restores_the_profile_color() {
        assert_eq!(Status::Ended.tab_color(), TabColor::Reset);
    }
}
