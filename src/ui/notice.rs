//! The one notice Home shows, chosen in a fixed order so the most important thing always wins.
//! Pure: it reads a `Status` and hands back a short line for Home and the full explanation for
//! Advanced. Nothing is dropped; only where it's read changes.

use crate::monitor::Hold;
use crate::session::{RelayList, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// `apply pending`
    SwitchNow,
    /// `clear pending`
    CancelPending,
    /// `clear pick`
    ClearPick,
    /// Open the setup help.
    SetUpLog,
    /// Open Advanced, where the update can be installed.
    ShowUpdate,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Self::SwitchNow => "Switch now",
            Self::CancelPending => "Cancel switch",
            Self::ClearPick => "Clear block",
            Self::SetUpLog => "Set up match detection",
            Self::ShowUpdate => "Details",
        }
    }

    /// The command a click runs, if it's a command rather than a page move.
    pub fn command(self) -> Option<&'static str> {
        match self {
            Self::SwitchNow => Some("apply pending"),
            Self::CancelPending => Some("clear pending"),
            Self::ClearPick => Some("clear pick"),
            Self::SetUpLog | Self::ShowUpdate => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Notice {
    pub title: String,
    /// One short line, all Home shows.
    pub body: String,
    /// The full explanation, shown on Advanced.
    pub detail: String,
    pub actions: Vec<Action>,
    /// Whether the title is a failure, which is the only thing red is for.
    pub danger: bool,
}

fn notice(title: &str, body: String, detail: String) -> Notice {
    Notice {
        title: title.to_string(),
        body,
        detail,
        actions: Vec::new(),
        danger: false,
    }
}

impl Notice {
    fn with(mut self, action: Action) -> Self {
        self.actions.push(action);
        self
    }

    fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

/// The notice Home should show: the first one that applies, in the planned order.
pub fn choose(status: &Status, update: Option<&str>) -> Option<Notice> {
    if let Some(error) = &status.error {
        return Some(
            notice(
                "The block couldn't be changed",
                "The block stays as it was.".to_string(),
                format!("{error}. The block stays as it was."),
            )
            .danger(),
        );
    }
    if status.relays == RelayList::Offline {
        return Some(notice(
            "Steam can't be reached",
            "Retrying. Your block is unchanged.".to_string(),
            "Steam's relay list couldn't be fetched. DayShift Resolver keeps retrying and never \
             lifts an existing block."
                .to_string(),
        ));
    }
    // Only complain once a list has loaded: while loading, every pick is missing from it.
    if !status.pick.is_empty()
        && status.pick_desc.is_none()
        && matches!(status.relays, RelayList::Current | RelayList::Stale)
    {
        return Some(
            notice(
                "This server isn't listed any more",
                format!("{} is still blocked.", status.pick),
                format!(
                    "{} is still blocked, but Steam's relay list no longer has it. The list may \
                     be out of date.",
                    status.pick
                ),
            )
            .with(Action::ClearPick),
        );
    }
    if let Some(pending) = &status.pending {
        return Some(
            notice(
                "Waiting for the match to end",
                format!("{} starts after this match.", pending.server),
                format!(
                    "{} applies after this match, so the switch doesn't cut it. Steam can stay \
                     open. Switch now ends the match's connection.",
                    pending.server
                ),
            )
            .with(Action::CancelPending)
            .with(Action::SwitchNow),
        );
    }
    if status.hold == Hold::RestartGame {
        return Some(notice(
            "Restart Deadlock",
            "The game needs a restart to use this server.".to_string(),
            "The game measured relays before this pick and only measures when it starts. Restart \
             only the game. Steam can stay open."
                .to_string(),
        ));
    }
    if let Some(version) = update {
        return Some(
            notice(
                "An update is ready",
                format!("Version {version} is available."),
                format!(
                    "DayShift Resolver {version} is available. Nothing installs until you choose \
                     to install it."
                ),
            )
            .with(Action::ShowUpdate),
        );
    }
    match status.hold {
        Hold::LogSilent if !status.pick.is_empty() => Some(
            notice(
                "Match detection is off",
                "A pick made mid-match would apply at once.".to_string(),
                "The game is running without writing its log, so a pick made mid-match applies at \
                 once instead of waiting. Add -condebug -lognetapi to the game's launch options."
                    .to_string(),
            )
            .with(Action::SetUpLog),
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::GameView;
    use crate::monitor::Monitor;
    use crate::session::{Pending, RelayList, Status};

    fn status() -> Status {
        Status {
            pick: "sgp".to_string(),
            pick_desc: Some("Singapore".to_string()),
            backup: None,
            blocked: 200,
            sites_blocked: 40,
            relays: RelayList::Current,
            hold: Hold::Quiet,
            error: None,
            monitor: Monitor::default(),
            pending: None,
            view: GameView::Unknown,
            setup_done: false,
            check_updates: false,
            update: crate::update::State::Idle,
        }
    }

    #[test]
    fn a_failed_change_comes_before_everything_else() {
        let status = Status {
            error: Some("denied".to_string()),
            relays: RelayList::Offline,
            pending: Some(Pending {
                server: "jnb".to_string(),
                desc: "Johannesburg".to_string(),
                backup: None,
            }),
            ..status()
        };
        let notice = choose(&status, Some("1.0.1")).unwrap();
        assert!(notice.title.contains("couldn't be changed"));
        assert!(notice.detail.contains("denied"));
        assert!(notice.body.is_ascii() && notice.detail.is_ascii());
        assert!(notice.actions.is_empty());
    }

    #[test]
    fn offline_comes_before_a_missing_server() {
        let status = Status {
            pick_desc: None,
            relays: RelayList::Offline,
            ..status()
        };
        assert!(choose(&status, None).unwrap().title.contains("Steam"));
    }

    #[test]
    fn a_missing_server_only_warns_once_a_list_has_loaded() {
        let loading = Status {
            pick_desc: None,
            relays: RelayList::Loading,
            ..status()
        };
        assert!(choose(&loading, None).is_none());
        let current = Status {
            pick_desc: None,
            ..status()
        };
        let notice = choose(&current, None).unwrap();
        assert_eq!(notice.actions, [Action::ClearPick]);
        assert_eq!(Action::ClearPick.command(), Some("clear pick"));
        assert!(notice.detail.contains("still blocked"));
    }

    #[test]
    fn a_pending_pick_offers_switch_now_and_cancel() {
        let status = Status {
            pending: Some(Pending {
                server: "jnb".to_string(),
                desc: "Johannesburg".to_string(),
                backup: None,
            }),
            hold: Hold::Pending,
            ..status()
        };
        let notice = choose(&status, Some("1.0.1")).unwrap();
        assert_eq!(notice.actions, [Action::CancelPending, Action::SwitchNow]);
        assert_eq!(notice.actions[0].command(), Some("clear pending"));
        assert_eq!(notice.actions[1].command(), Some("apply pending"));
        assert!(notice.body.contains("jnb"));
        assert!(notice.detail.contains("doesn't cut it"));
    }

    #[test]
    fn restarting_the_game_comes_before_an_update() {
        let status = Status {
            hold: Hold::RestartGame,
            ..status()
        };
        let notice = choose(&status, Some("1.0.1")).unwrap();
        assert!(notice.title.contains("Restart"));
        assert!(notice.body.contains("restart"));
        assert_eq!(notice.actions, Vec::new());
    }

    #[test]
    fn an_update_is_one_line_and_never_installs_itself() {
        let notice = choose(&status(), Some("1.0.1")).unwrap();
        assert!(notice.body.contains("1.0.1"));
        assert!(notice.detail.contains("Nothing installs"));
        assert_eq!(notice.actions, [Action::ShowUpdate]);
        assert_eq!(Action::ShowUpdate.command(), None);
    }

    #[test]
    fn a_missing_log_is_last_and_says_what_to_add() {
        let status = Status {
            hold: Hold::LogSilent,
            ..status()
        };
        let notice = choose(&status, None).unwrap();
        assert_eq!(notice.body, "A pick made mid-match would apply at once.");
        assert!(notice.detail.contains("-condebug"));
        assert_eq!(notice.actions, [Action::SetUpLog]);
    }

    #[test]
    fn a_missing_log_does_not_nag_before_a_server_is_picked() {
        let status = Status {
            pick: String::new(),
            pick_desc: None,
            hold: Hold::LogSilent,
            ..status()
        };
        assert!(choose(&status, None).is_none());
    }

    #[test]
    fn no_log_at_all_is_left_to_advanced() {
        let status = Status {
            hold: Hold::NoLog,
            ..status()
        };
        assert!(choose(&status, None).is_none());
    }

    #[test]
    fn a_healthy_connection_has_no_notice() {
        assert!(choose(&status(), None).is_none());
        let no_pick = Status {
            pick: String::new(),
            pick_desc: None,
            ..status()
        };
        assert!(choose(&no_pick, None).is_none());
    }

    #[test]
    fn notice_text_is_plain_ascii() {
        let status = Status {
            error: Some("x".to_string()),
            ..status()
        };
        let notice = choose(&status, None).unwrap();
        assert!(notice.title.is_ascii() && notice.body.is_ascii());
    }
}
