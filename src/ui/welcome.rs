//! The first run: one skippable screen in three steps. It never touches the game's launch options;
//! it only shows the text to copy.

use super::app::ViewData;
use super::picker::Picker;
use super::theme;
use crate::guide;
use crate::session::Setup;
use eframe::egui::{Align, Layout, RichText, ScrollArea, Ui};

pub const STEPS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Run(String),
    /// `set config setup_done on`
    Done,
    /// Look for Steam and the log again.
    Check,
}

#[derive(Default)]
pub struct WelcomePage {
    step: usize,
}

impl WelcomePage {
    #[cfg(test)]
    pub fn step(&self) -> usize {
        self.step
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        data: Option<&ViewData>,
        setup: Option<&Setup>,
        picker: &mut Picker,
    ) -> Option<Effect> {
        let colours = theme::of(ui);
        let mut effect = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::logo_text("WELCOME"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::pill_button(ui, "Skip setup").clicked() {
                        effect = Some(Effect::Done);
                    }
                });
            });
            ui.add_space(12.0);
            ui.label(theme::heading("Set up in three short steps"));
            ui.colored_label(
                colours.muted,
                format!(
                    "Step {} of {STEPS}. You can skip at any time.",
                    self.step + 1
                ),
            );
            ui.add_space(14.0);
            match self.step {
                0 => {
                    if let Some(chosen) = self.step_one(ui, data) {
                        effect = Some(chosen);
                    }
                }
                1 => {
                    if let Some(chosen) = self.step_two(ui, setup) {
                        effect = Some(chosen);
                    }
                }
                _ => {
                    if let Some(chosen) = self.step_three(ui, data, picker) {
                        effect = Some(chosen);
                    }
                }
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if self.step > 0 && theme::pill_button(ui, "Back").clicked() {
                    self.step -= 1;
                }
                let next = if self.step + 1 == STEPS {
                    "Finish"
                } else {
                    "Next"
                };
                if theme::primary_button(ui, next).clicked() {
                    if self.step + 1 == STEPS {
                        effect = Some(Effect::Done);
                    } else {
                        self.step += 1;
                    }
                }
            });
        });
        effect
    }

    fn step_one(&self, ui: &mut Ui, data: Option<&ViewData>) -> Option<Effect> {
        let colours = theme::of(ui);
        let mut effect = None;
        theme::card(colours).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::strong("It chooses which relays the game can reach."));
            ui.colored_label(
                colours.muted,
                "Pick one Steam relay server and DayShift Resolver blocks the others, so the game \
                 can't be placed on a server you don't want. Every other app that uses Steam \
                 relays this PC hears from is blocked too.",
            );
            ui.add_space(8.0);
            ui.label(theme::strong("The block ends when the PC restarts."));
            ui.colored_label(
                colours.muted,
                "Closing this window keeps the block. Only picking again, removing it, or \
                 restarting the PC clears it.",
            );
        });
        if let Some(data) = data {
            let checking = updates_on(data);
            let mut now = checking;
            ui.add_space(8.0);
            if ui
                .checkbox(&mut now, "Check for updates at launch")
                .changed()
            {
                effect = Some(Effect::Run(if now {
                    "set config check_updates on".to_string()
                } else {
                    "set config check_updates off".to_string()
                }));
            }
            ui.colored_label(
                colours.muted,
                RichText::new("Nothing downloads until you choose to install it.").small(),
            );
        }
        effect
    }

    fn step_two(&self, ui: &mut Ui, setup: Option<&Setup>) -> Option<Effect> {
        let colours = theme::of(ui);
        let mut effect = None;
        ui.label(theme::strong("Match detection is optional."));
        ui.colored_label(
            colours.muted,
            "The game's log lets a pick made mid-match wait for the match to end. Blocking works \
             without it, but a mid-match pick then applies at once.",
        );
        ui.add_space(10.0);
        theme::card(colours).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let found = |yes: bool| if yes { "found" } else { "not found" };
            match setup {
                Some(setup) => {
                    ui.horizontal(|ui| {
                        ui.label(theme::strong("Steam"));
                        ui.colored_label(colours.muted, found(setup.steam));
                    });
                    ui.horizontal(|ui| {
                        ui.label(theme::strong("Game log"));
                        ui.colored_label(colours.muted, found(setup.log_found));
                    });
                    let game = match (setup.game, setup.game_log) {
                        (false, _) => "not running",
                        (true, crate::monitor::GameLog::Writing) => "running, writing its log",
                        (true, crate::monitor::GameLog::Silent) => "running, not writing its log",
                        (true, _) => "running, log not written yet",
                    };
                    ui.horizontal(|ui| {
                        ui.label(theme::strong("Game"));
                        ui.colored_label(colours.muted, game);
                    });
                    if setup.exitlag {
                        ui.horizontal(|ui| {
                            ui.label(theme::strong("ExitLag"));
                            ui.colored_label(colours.muted, "running");
                        });
                    }
                }
                None => {
                    ui.colored_label(colours.muted, "Checking for Steam and the log...");
                }
            }
            ui.add_space(6.0);
            ui.label(theme::strong("Steam launch options"));
            ui.colored_label(
                colours.muted,
                "Right-click Deadlock, Properties, Launch Options:",
            );
            ui.label(RichText::new(guide::LAUNCH_OPTIONS).monospace().size(15.0));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Copy launch options").clicked() {
                    ui.ctx().copy_text(guide::LAUNCH_OPTIONS.to_string());
                }
                if ui.button("Check again").clicked() {
                    effect = Some(Effect::Check);
                }
            });
        });
        ui.add_space(8.0);
        ui.colored_label(
            colours.muted,
            RichText::new(
                "Never edits the game's files or launch options. A game started without \
                 -condebug simply has no match detection.",
            )
            .small(),
        );
        effect
    }

    fn step_three(
        &mut self,
        ui: &mut Ui,
        data: Option<&ViewData>,
        picker: &mut Picker,
    ) -> Option<Effect> {
        let colours = theme::of(ui);
        let mut effect = None;
        ui.label(theme::strong("Pick a server."));
        ui.colored_label(
            colours.muted,
            "Type to search by city, server code or region. Pick the server you want the game to \
             use. You can change it later on Home.",
        );
        ui.add_space(8.0);
        match data {
            Some(data) => {
                theme::card(colours).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(command) = picker.show(ui, Some(data)) {
                        effect = Some(Effect::Run(command));
                    }
                });
                ui.add_space(8.0);
                if data.status.pick.is_empty() {
                    ui.colored_label(
                        colours.muted,
                        "No server picked yet. You can finish without one.",
                    );
                } else {
                    ui.colored_label(
                        colours.muted,
                        format!(
                            "{} is blocked. Press Finish to save this setup.",
                            data.status.pick
                        ),
                    );
                }
            }
            None => {
                ui.colored_label(colours.muted, "Loading the relay list...");
            }
        }
        ui.add_space(4.0);
        ui.colored_label(
            colours.muted,
            RichText::new(
                "A pick applies to the game only after it restarts, because the game measures \
                 relays at startup.",
            )
            .small(),
        );
        effect
    }
}

fn updates_on(data: &ViewData) -> bool {
    data.config
        .iter()
        .find(|row| row.key == "check_updates")
        .is_none_or(|row| row.value == "on")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::GameView;
    use crate::monitor::{GameLog, Hold, Monitor};
    use crate::session::{RelayList, Status};
    use crate::settings::Row;

    #[test]
    fn the_launch_options_are_the_guide_s() {
        assert_eq!(guide::LAUNCH_OPTIONS, "-condebug -lognetapi");
    }

    fn data(check: &str) -> ViewData {
        let status = Status {
            pick: String::new(),
            pick_desc: None,
            backup: None,
            blocked: 0,
            sites_blocked: 0,
            relays: RelayList::Current,
            hold: Hold::Quiet,
            error: None,
            monitor: Monitor::default(),
            pending: None,
            view: GameView::Unknown,
            setup_done: false,
            check_updates: false,
            update: crate::update::State::Idle,
        };
        ViewData {
            servers: Vec::new(),
            view: super::super::rows::build_view(&[], &status),
            status,
            config: vec![Row {
                key: "check_updates",
                title: "Check for updates",
                kind: crate::settings::Kind::Toggle,
                group: crate::settings::Group::App,
                value: check.to_string(),
                allowed: "on or off",
                about: "",
            }],
        }
    }

    #[test]
    fn the_update_switch_follows_the_setting() {
        assert!(updates_on(&data("on")));
        assert!(!updates_on(&data("off")));
    }

    #[test]
    fn setup_defaults_are_safe_without_a_game() {
        let setup = Setup::default();
        assert!(!setup.steam && !setup.log_found && !setup.exitlag);
        assert_eq!(setup.game_log, GameLog::NoGame);
    }
}
