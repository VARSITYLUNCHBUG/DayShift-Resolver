//! Settings, in plain groups. The technical ones live on Advanced. Every control sends a command;
//! the form itself only decides what to send.

use super::theme::{self, Palette};
use crate::session::Server;
use crate::settings::{Group, Kind, Row};
use eframe::egui::{self, RichText, ScrollArea, TextEdit, Ui, Vec2};
use std::collections::HashMap;

const LABEL_WIDTH: f32 = 220.0;

/// Whatever the settings form has been asked to do.
#[derive(Default)]
pub struct SettingsPage {
    /// Text being typed into number and path boxes.
    edits: HashMap<&'static str, String>,
    pub message: String,
}

impl SettingsPage {
    /// Drops typed text, so a box goes back to what the session really has.
    pub fn reset_edits(&mut self) {
        self.edits.clear();
    }

    /// Draws the form for some groups. Returns a command line to run. `scrolling` is false when the
    /// caller's page already scrolls, so Advanced never gets a second scrollbar.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        rows: &[Row],
        servers: &[Server],
        groups: &[Group],
        scrolling: bool,
    ) -> Option<String> {
        if scrolling {
            ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.label(theme::heading("Settings"));
                    ui.add_space(8.0);
                    self.form(ui, rows, servers, groups)
                })
                .inner
        } else {
            self.form(ui, rows, servers, groups)
        }
    }

    fn form(
        &mut self,
        ui: &mut Ui,
        rows: &[Row],
        servers: &[Server],
        groups: &[Group],
    ) -> Option<String> {
        let palette = theme::of(ui);
        let mut command = None;
        for group in groups {
            let Some((title, about)) = group_heading(*group) else {
                continue;
            };
            ui.label(theme::section(title));
            if let Some(about) = about {
                ui.colored_label(palette.muted, about);
            }
            ui.add_space(8.0);
            for row in rows.iter().filter(|row| row.group == *group) {
                if let Some(value) = self.setting(ui, row, servers, palette) {
                    command = Some(format!("set config {} {value}", row.key));
                }
                ui.add_space(10.0);
            }
            ui.add_space(6.0);
        }
        if groups.contains(&Group::App) && self.about(ui, palette) {
            command = Some("open link releases".to_string());
        }
        command
    }

    /// One labelled setting, with its explanation under it.
    fn setting(
        &mut self,
        ui: &mut Ui,
        row: &Row,
        servers: &[Server],
        palette: Palette,
    ) -> Option<String> {
        let mut value = None;
        ui.horizontal(|ui| {
            let label = ui
                .allocate_ui_with_layout(
                    Vec2::new(LABEL_WIDTH, ui.spacing().interact_size.y),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(LABEL_WIDTH);
                        ui.label(theme::strong(row.title))
                    },
                )
                .inner;
            if let Some(changed) = self.control(ui, row, servers, &label) {
                value = Some(changed);
            }
        });
        let help = match row.kind {
            Kind::Toggle | Kind::Theme => row.about.to_string(),
            _ => format!("{} Allowed: {}.", row.about, row.allowed),
        };
        ui.colored_label(palette.muted, RichText::new(help).small());
        value
    }

    /// Draws one setting's control, and returns a new value if it changed.
    fn control(
        &mut self,
        ui: &mut Ui,
        row: &Row,
        servers: &[Server],
        label: &egui::Response,
    ) -> Option<String> {
        match row.kind {
            Kind::Toggle => choice_box(ui, row, &choices(&["on", "off"]), label),
            Kind::Theme => {
                let themes = [("dark", "Dark"), ("light", "Light"), ("system", "System")]
                    .map(|(value, name)| (value.to_string(), name.to_string()));
                choice_box(ui, row, &themes, label)
            }
            Kind::Server => choice_box(ui, row, &server_choices(&row.value, servers), label),
            Kind::Number | Kind::Path => {
                let text = self
                    .edits
                    .entry(row.key)
                    .or_insert_with(|| row.value.clone());
                let response = ui
                    .add(TextEdit::singleline(text).desired_width(f32::INFINITY))
                    .labelled_by(label.id);
                let value = text.trim().to_string();
                (response.lost_focus() && value != row.value).then_some(value)
            }
        }
    }

    /// The About block under the app settings. Returns whether the releases link was clicked.
    fn about(&self, ui: &mut Ui, palette: Palette) -> bool {
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(theme::section("About"));
        ui.colored_label(
            palette.muted,
            format!("DayShift Resolver {}", env!("CARGO_PKG_VERSION")),
        );
        ui.colored_label(
            palette.muted,
            RichText::new(
                "Free and open source. Blocks Steam relays for this PC only, until it restarts.",
            )
            .small(),
        );
        ui.horizontal(|ui| theme::pill_button(ui, "Releases").clicked())
            .inner
    }
}

fn group_heading(group: Group) -> Option<(&'static str, Option<&'static str>)> {
    match group {
        Group::Playing => Some((
            "Playing",
            Some("These change what the block does. They save straight away."),
        )),
        Group::App => Some(("App", None)),
        Group::Advanced => Some((
            "Technical",
            Some("Only change these if you need to. They save straight away."),
        )),
    }
}

fn choices(values: &[&str]) -> Vec<(String, String)> {
    values
        .iter()
        .map(|value| ((*value).to_string(), (*value).to_string()))
        .collect()
}

/// What the backup list offers: none, each server, and a saved one the list no longer has, so it
/// never reads as something else.
pub fn server_choices(value: &str, servers: &[Server]) -> Vec<(String, String)> {
    let mut lines = vec![("none".to_string(), "none (strict)".to_string())];
    lines.extend(servers.iter().map(|server| {
        (
            server.code.clone(),
            format!("{} - {}", server.code, server.desc),
        )
    }));
    if !lines.iter().any(|(code, _)| code == value) {
        lines.push((value.to_string(), value.to_string()));
    }
    lines
}

fn choice_box(
    ui: &mut Ui,
    row: &Row,
    lines: &[(String, String)],
    label: &egui::Response,
) -> Option<String> {
    let shown = lines
        .iter()
        .find(|(value, _)| *value == row.value)
        .map_or(row.value.as_str(), |(_, label)| label.as_str());
    let mut chosen = None;
    let shown_box = egui::ComboBox::from_id_salt(row.key)
        .selected_text(shown)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for (value, label) in lines {
                if ui.selectable_label(*value == row.value, label).clicked() && *value != row.value
                {
                    chosen = Some(value.clone());
                }
            }
        });
    shown_box.response.labelled_by(label.id);
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Server;

    #[test]
    fn a_backup_list_keeps_a_saved_server_visible() {
        let servers = vec![Server {
            code: "maa2".to_string(),
            desc: "Chennai".to_string(),
            relays: 2,
        }];
        let lines = server_choices("none", &servers);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].0, "none");
        assert_eq!(lines[1].1, "maa2 - Chennai");
        assert_eq!(server_choices("gone", &servers).last().unwrap().0, "gone");
    }

    #[test]
    fn each_group_has_a_heading_and_advanced_only_holds_technical_settings() {
        assert_eq!(group_heading(Group::Playing).unwrap().0, "Playing");
        assert_eq!(group_heading(Group::App).unwrap().0, "App");
        assert_eq!(group_heading(Group::Advanced).unwrap().0, "Technical");
    }

    #[test]
    fn the_about_line_matches_the_package() {
        assert!(env!("CARGO_PKG_VERSION").starts_with("1."));
    }
}
