//! Advanced: the connection check as finding rows, the diagnostic commands, and the console. It's
//! the only place technical detail is on screen.

use super::theme;
use crate::analysis::{Finding, Level};
use crate::command;
use crate::editor::{Action, Editor, Key as EditorKey};
use crate::log;
use crate::session::Handle;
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

/// Draws the findings. Returns what the user asked for.
pub fn report(ui: &mut Ui, report: Option<&ReportView>, busy: bool) -> Option<Choice> {
    let colours = theme::of(ui);
    let mut choice = None;
    ui.horizontal(|ui| {
        ui.label(theme::heading("Connection check"));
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
        ScrollArea::vertical()
            .max_height(190.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 14.0);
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

/// The whole report as selectable text, below the findings.
pub fn report_text(ui: &mut Ui, report: Option<&ReportView>) {
    let colours = theme::of(ui);
    let font = FontId::new(13.0, FontFamily::Monospace);
    ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        if let Some(report) = report {
            for line in &report.text {
                ui.add(
                    Label::new(RichText::new(line).font(font.clone()).color(colours.text))
                        .selectable(true)
                        .wrap_mode(TextWrapMode::Extend),
                );
            }
        }
    });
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
}
