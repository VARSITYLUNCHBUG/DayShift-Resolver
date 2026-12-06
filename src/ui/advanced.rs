//! Advanced: the connection check as finding rows, the diagnostic commands, and the console. It's
//! the only place technical detail is on screen.

use super::notice::Notice;
use super::theme;
use crate::analysis::{Finding, Level};
use crate::command;
use crate::editor::{Action, Editor, Key as EditorKey};
use crate::log;
use crate::monitor::Chip;
use crate::session::{Handle, RelayList, Status};
use eframe::egui::{
    self, Event, EventFilter, FontFamily, FontId, Id, Key, Label, Modifiers, RichText, ScrollArea,
    TextEdit, TextStyle, TextWrapMode, Ui,
};
use std::collections::VecDeque;

/// How much history the console page keeps on screen.
const CONSOLE_LINES: usize = 20_000;
const PROMPT: &str = "resolver>";

/// One run's report: the findings, then the whole text for copying.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReportView {
    pub findings: Vec<Finding>,
    pub text: Vec<String>,
}

impl ReportView {
    pub fn from_output(findings: Vec<Finding>, lines: Vec<String>) -> Self {
        Self {
            findings,
            text: lines,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Rerun,
    Copy,
}

/// One row of the connection details Home leaves to Advanced.
#[derive(Debug, Clone, PartialEq)]
pub struct InfoRow {
    pub label: &'static str,
    pub value: String,
    pub note: &'static str,
    pub tip: String,
}

fn chip<'a>(chips: &'a [Chip], name: &str) -> Option<&'a Chip> {
    chips.iter().find(|chip| chip.name == name)
}

/// Every number and state the app knows, in one place. Nothing here is on Home.
pub fn info_rows(status: &Status) -> Vec<InfoRow> {
    let chips = status.chips();
    let mut rows = Vec::new();
    rows.push(InfoRow {
        label: "Relay list",
        value: match status.relays {
            RelayList::Current => "Up to date".to_string(),
            RelayList::Stale => "Not refreshed".to_string(),
            RelayList::Offline => "Offline".to_string(),
            RelayList::Loading => "Loading".to_string(),
        },
        note: "Steam's list of relay servers",
        tip: "A stale list still blocks every relay it knows about. A failed refresh never lifts \
              a block."
            .to_string(),
    });
    match chip(&chips, "Direct") {
        Some(direct) => rows.push(InfoRow {
            label: "Direct",
            value: direct.value.clone(),
            note: "from this PC, not your game ping",
            tip: direct.tip.clone(),
        }),
        None if status.pick.is_empty() => rows.push(InfoRow {
            label: "Direct",
            value: "No pick".to_string(),
            note: "from this PC, not your game ping",
            tip: "Pick a server to measure a route from this PC.".to_string(),
        }),
        None => {}
    }
    if let Some(game) = chip(&chips, "Game").or_else(|| chip(&chips, "ExitLag")) {
        rows.push(InfoRow {
            label: if game.name == "ExitLag" {
                "ExitLag"
            } else {
                "Game"
            },
            value: game.value.clone(),
            note: if status.monitor.exitlag {
                "from the game's log, through ExitLag"
            } else {
                "from the game's log"
            },
            tip: game.tip.clone(),
        });
    }
    if let Some(hold) = status.hold_chip() {
        rows.push(InfoRow {
            label: "Connection Hold",
            value: hold.value,
            note: "what a pick still needs",
            tip: hold.tip,
        });
    }
    if status.pick.is_empty() {
        rows.push(InfoRow {
            label: "Block",
            value: "Off".to_string(),
            note: "every server is open",
            tip: "Pick a server to block the rest. Nothing is blocked now.".to_string(),
        });
    } else {
        rows.push(InfoRow {
            label: "Backup",
            value: status.backup.clone().unwrap_or_else(|| "None".to_string()),
            note: "kept open for failover",
            tip: "Also open, so the game has a relay to fail over to.".to_string(),
        });
        rows.push(InfoRow {
            label: "Blocked",
            value: format!(
                "{}, {}",
                crate::plural(status.blocked, "relay"),
                crate::plural(status.sites_blocked, "site")
            ),
            note: "outside your pick and backup",
            tip: "Every relay outside your pick and backup is refused.".to_string(),
        });
    }
    rows
}

/// The connection details card: the current notice's full text, then every number.
pub fn details(ui: &mut Ui, status: &Status, notice: Option<&Notice>) {
    let colours = theme::of(ui);
    ui.label(theme::section("Connection details"));
    ui.add_space(4.0);
    theme::card(colours).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(notice) = notice {
            if notice.danger {
                ui.label(egui::RichText::new(&notice.title).color(colours.danger));
            } else {
                ui.label(theme::strong(&notice.title));
            }
            ui.colored_label(colours.muted, &notice.detail);
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
        }
        for row in info_rows(status) {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [110.0, 20.0],
                    Label::new(egui::RichText::new(row.label).color(colours.muted)),
                );
                ui.add_sized([110.0, 20.0], Label::new(theme::strong(&row.value)))
                    .on_hover_text(&row.tip);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.colored_label(colours.muted, egui::RichText::new(row.note).small());
                });
            });
            ui.add_space(2.0);
        }
    });
}

/// Draws the findings. Returns what the user asked for.
pub fn report(ui: &mut Ui, report: Option<&ReportView>, busy: bool) -> Option<Choice> {
    let colours = theme::of(ui);
    let mut choice = None;
    ui.horizontal(|ui| {
        ui.label(theme::section("Connection check"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::pill_button(ui, "Copy").clicked() {
                choice = Some(Choice::Copy);
            }
            if theme::pill_button(ui, "Re-run").clicked() && !busy {
                choice = Some(Choice::Rerun);
            }
        });
    });
    ui.add_space(6.0);
    theme::card(colours).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let Some(report) = report else {
            ui.colored_label(colours.muted, "Reading the game's log...");
            return;
        };
        if report.findings.is_empty() {
            ui.colored_label(
                colours.muted,
                "Nothing stood out. The whole report is below.",
            );
        }
        ui.set_max_width(ui.available_width());
        for finding in &report.findings {
            ui.horizontal_top(|ui| {
                let (text, colour) = match finding.level {
                    Level::Check => ("CHECK", colours.danger),
                    Level::Ok => ("OK", colours.text),
                    Level::Note => ("NOTE", colours.muted),
                };
                ui.add_sized(
                    [48.0, 18.0],
                    Label::new(RichText::new(text).color(colour).small()),
                );
                ui.add(
                    Label::new(RichText::new(&finding.text).color(colours.text))
                        .wrap_mode(TextWrapMode::Wrap),
                );
            });
            ui.add_space(4.0);
        }
    });
    choice
}

/// The diagnostic commands, as buttons. Each one runs as if typed in the console.
pub fn diagnostics(ui: &mut Ui) -> Option<&'static str> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        for (label, command) in [
            ("Routes", "show routes"),
            ("Ping relays", "ping relays"),
            ("Processes", "show processes"),
            ("Data folder", "open folder data"),
            ("Releases", "open link releases"),
        ] {
            if theme::pill_button(ui, label).clicked() {
                chosen = Some(command);
            }
        }
    });
    chosen
}

/// The whole report as selectable text, below the findings. The outer page scrolls; this doesn't.
pub fn report_text(ui: &mut Ui, report: Option<&ReportView>) {
    let colours = theme::of(ui);
    let font = FontId::new(13.0, FontFamily::Monospace);
    if let Some(report) = report {
        for line in &report.text {
            ui.add(
                Label::new(RichText::new(line).font(font.clone()).color(colours.text))
                    .selectable(true)
                    .wrap_mode(TextWrapMode::Wrap),
            );
        }
    }
}

/// The in-app console: the live log above a prompt with completion and history.
#[derive(Default)]
pub struct ConsolePage {
    lines: VecDeque<String>,
    editor: Editor,
}

impl ConsolePage {
    /// Takes new log text, including everything from before the page first opened.
    fn drain(&mut self) {
        let (clear, text) = log::drain();
        if clear {
            self.lines.clear();
        }
        self.lines.extend(text.lines().map(str::to_string));
        while self.lines.len() > CONSOLE_LINES {
            self.lines.pop_front();
        }
    }

    pub fn show(&mut self, ui: &mut Ui, session: &Handle, can_focus: bool) {
        self.drain();
        egui::Panel::bottom("console-prompt").show(ui, |ui| {
            ui.add_space(4.0);
            self.prompt(ui, session, can_focus);
            ui.add_space(2.0);
        });
        let font = FontId::new(13.0, FontFamily::Monospace);
        let height = ui.fonts_mut(|fonts| fonts.row_height(&font));
        ScrollArea::both()
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show_rows(ui, height, self.lines.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for at in range {
                    ui.add(
                        Label::new(RichText::new(&self.lines[at]).monospace())
                            .selectable(true)
                            .wrap_mode(TextWrapMode::Extend),
                    );
                }
            });
    }

    /// Enter, Tab, the arrows and `?`, taken before the text box can see them.
    fn keys(&mut self, ui: &Ui, id: Id, session: &Handle) {
        let before = (self.editor.line().to_string(), self.editor.cursor());
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        for (key, mapped) in [
            (Key::Enter, EditorKey::Enter),
            (Key::ArrowUp, EditorKey::Up),
            (Key::ArrowDown, EditorKey::Down),
            (Key::Escape, EditorKey::Cancel),
        ] {
            if pressed(key) {
                perform(self.editor.key(mapped), session);
            }
        }
        if pressed(Key::Tab) {
            perform(self.editor.tab(&session.servers()), session);
        }
        let question = ui.input_mut(|input| {
            let is_question = |event: &Event| matches!(event, Event::Text(text) if text == "?");
            let asked = input.events.iter().any(is_question);
            input.events.retain(|event| !is_question(event));
            asked
        });
        if question {
            command::help_for(self.editor.line())
                .into_iter()
                .for_each(log::line);
        }
        if before != (self.editor.line().to_string(), self.editor.cursor()) {
            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            let caret = egui::text::CCursor::new(self.editor.cursor());
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(caret)));
            state.store(ui.ctx(), id);
        }
    }

    fn prompt(&mut self, ui: &mut Ui, session: &Handle, can_focus: bool) {
        let id = ui.scope_id().with("console-input");
        if ui.memory(|memory| memory.has_focus(id)) {
            if let Some(state) = TextEdit::load_state(ui.ctx(), id)
                && let Some(range) = state.cursor.char_range()
            {
                let line = self.editor.line().to_string();
                self.editor.set_input(&line, range.primary.index.into());
            }
            self.keys(ui, id, session);
        }
        let mut text = self.editor.line().to_string();
        ui.horizontal(|ui| {
            let name = ui.label(RichText::new(PROMPT).monospace());
            let response = ui
                .add(
                    TextEdit::singleline(&mut text)
                        .id(id)
                        .font(TextStyle::Monospace)
                        .hint_text("Type a command, or help")
                        .lock_focus(true)
                        .return_key(None)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(name.id);
            if can_focus {
                response.request_focus();
            }
            if response.has_focus() {
                // Without this, egui takes focus away on Esc before the line can be cleared.
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        id,
                        EventFilter {
                            tab: true,
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            escape: true,
                        },
                    );
                });
            }
            if response.changed() {
                let caret = TextEdit::load_state(ui.ctx(), id)
                    .and_then(|state| state.cursor.char_range())
                    .map_or(text.len(), |range| range.primary.index.into());
                self.editor.set_input(&text, caret);
            }
        });
    }

    pub fn has_input(&self) -> bool {
        !self.editor.line().is_empty()
    }
}

fn perform(action: Action, session: &Handle) {
    match action {
        Action::None => {}
        Action::Submit(line) => {
            // The result reaches the log, so the reply isn't needed here.
            let _ = session.run(&line);
        }
        Action::ShowCandidates(candidates) => {
            let width = candidates.iter().map(|c| c.text.len()).max().unwrap_or(0);
            for candidate in candidates {
                log!("  {:<width$}  {}", candidate.text, candidate.note);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::GameView;
    use crate::monitor::{Direct, Hold, Monitor};
    use crate::session::Status;

    fn status() -> Status {
        Status {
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
        }
    }

    #[test]
    fn a_report_keeps_its_findings_and_text_together() {
        let view = ReportView::from_output(
            vec![Finding {
                level: Level::Check,
                text: "something".to_string(),
            }],
            vec!["line".to_string()],
        );
        assert_eq!(view.findings.len(), 1);
        assert_eq!(view.text, ["line"]);
    }

    #[test]
    fn the_connection_details_hold_every_number_home_leaves_out() {
        let rows = info_rows(&status());
        let value = |label: &str| {
            rows.iter()
                .find(|row| row.label == label)
                .map(|row| row.value.clone())
        };
        assert_eq!(value("Relay list").as_deref(), Some("Up to date"));
        assert_eq!(value("Direct").as_deref(), Some("No pick"));
        assert_eq!(value("Game").as_deref(), Some("No log"));
        assert_eq!(value("Block").as_deref(), Some("Off"));
        assert_eq!(value("Backup"), None);

        let picked = Status {
            pick: "sgp".to_string(),
            pick_desc: Some("Singapore".to_string()),
            blocked: 200,
            sites_blocked: 40,
            monitor: Monitor {
                direct: Direct::Ms(180),
                ..Monitor::default()
            },
            ..status()
        };
        let rows = info_rows(&picked);
        let value = |label: &str| {
            rows.iter()
                .find(|row| row.label == label)
                .map(|row| row.value.clone())
        };
        assert_eq!(value("Direct").as_deref(), Some("180 ms"));
        assert_eq!(value("Backup").as_deref(), Some("None"));
        assert_eq!(value("Blocked").as_deref(), Some("200 relays, 40 sites"));
        assert_eq!(value("Block"), None);
    }

    #[test]
    fn exitlag_is_named_only_while_it_runs() {
        let picked = Status {
            pick: "sgp".to_string(),
            pick_desc: Some("Singapore".to_string()),
            monitor: Monitor {
                exitlag: true,
                ..Monitor::default()
            },
            ..status()
        };
        let rows = info_rows(&picked);
        assert!(rows.iter().any(|row| row.label == "ExitLag"));
        assert!(rows.iter().all(|row| row.label != "Game"));
        assert!(
            rows.iter()
                .find(|row| row.label == "ExitLag")
                .unwrap()
                .note
                .contains("through ExitLag")
        );
    }

    #[test]
    fn every_relay_list_state_has_a_plain_word() {
        for (relays, word) in [
            (RelayList::Current, "Up to date"),
            (RelayList::Stale, "Not refreshed"),
            (RelayList::Offline, "Offline"),
            (RelayList::Loading, "Loading"),
        ] {
            let rows = info_rows(&Status { relays, ..status() });
            assert_eq!(rows[0].value, word);
        }
    }
}
