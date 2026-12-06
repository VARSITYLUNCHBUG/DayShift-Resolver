//! Home: the headline, the server picker, the one notice and the pings. It reads a `ViewData` and
//! hands back commands or page moves; it holds no state of its own.

use super::app::ViewData;
use super::notice::{self, Action};
use super::picker::Picker;
use super::theme::{self, Palette};
use crate::monitor::{Chip, Hold};
use crate::session::{RelayList, Status};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Label, Layout, Margin, Pos2, RichText, Sense,
    Stroke, Ui, Vec2,
};

/// Something Home asks the app to do. It never changes the session itself.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Run(String),
    SetUpLog,
    ShowUpdate,
}

/// What Home shows above everything else.
pub fn headline(status: &Status) -> String {
    if status.pick.is_empty() {
        "All servers are open".to_string()
    } else {
        let name = status.pick_desc.as_deref().unwrap_or(&status.pick);
        format!("Locked to {name}")
    }
}

/// The pill beside the logo.
pub fn status_label(status: &Status) -> &'static str {
    if status.error.is_some() {
        "Block error"
    } else if status.relays == RelayList::Offline {
        "Offline"
    } else if status.pick.is_empty() {
        "All servers open"
    } else {
        "Block on"
    }
}

/// One row of the ping panel.
#[derive(Debug, Clone, PartialEq)]
pub struct PingRow {
    pub label: String,
    pub value: String,
    /// Always says where the figure came from.
    pub note: &'static str,
    /// What the value means, on hover.
    pub tip: String,
}

fn chip<'a>(rows: &'a [Chip], name: &str) -> Option<&'a Chip> {
    rows.iter().find(|chip| chip.name == name)
}

/// The pings Home lists, in order. Direct is always labelled as not the game's figure.
pub fn ping_rows(status: &Status) -> Vec<PingRow> {
    let chips = status.chips();
    let mut rows = Vec::new();
    match chip(&chips, "Direct") {
        Some(direct) => rows.push(PingRow {
            label: "Direct".to_string(),
            value: direct.value.clone(),
            note: "from this PC, not your game ping",
            tip: direct.tip.clone(),
        }),
        None if status.pick.is_empty() => rows.push(PingRow {
            label: "Direct".to_string(),
            value: "No pick".to_string(),
            note: "from this PC, not your game ping",
            tip: "Pick a server to measure a route from this PC.".to_string(),
        }),
        None => {}
    }
    if let Some(game) = chip(&chips, "Game").or_else(|| chip(&chips, "ExitLag")) {
        rows.push(PingRow {
            label: game.name.to_string(),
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
        rows.push(PingRow {
            label: hold.name.to_string(),
            value: hold.value,
            note: "what a pick still needs",
            tip: hold.tip,
        });
    }
    rows.push(PingRow {
        label: "Backup".to_string(),
        value: status.backup.clone().unwrap_or_else(|| "None".to_string()),
        note: "kept open for failover",
        tip: "Also open, so the game has a relay to fail over to.".to_string(),
    });
    rows
}

pub fn show(ui: &mut Ui, data: Option<&ViewData>, picker: &mut Picker) -> Option<Effect> {
    let colours = theme::of(ui);
    let mut effect = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            let Some(data) = data else {
                ui.label("Loading...");
                return;
            };
            let status = &data.status;
            ui.add_space(6.0);
            ui.label(theme::heading(headline(status)));
            ui.colored_label(
                colours.muted,
                if status.pick.is_empty() {
                    "Pick a server below to block every other Steam relay."
                } else {
                    "Every other Steam relay is blocked until the PC restarts."
                },
            );
            ui.add_space(14.0);

            theme::card(colours).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(theme::strong("Pick a server"));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !status.pick.is_empty()
                            && theme::pill_button(ui, "Clear block").clicked()
                        {
                            effect = Some(Effect::Run("clear pick".to_string()));
                        }
                    });
                });
                ui.add_space(2.0);
                if let Some(command) = picker.show(ui, Some(data)) {
                    effect = Some(Effect::Run(command));
                }
            });
            ui.add_space(12.0);

            if let Some(notice) = notice::choose(status, status.update.available_version()) {
                theme::card(colours).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let title = if notice.danger {
                        RichText::new(&notice.title).color(colours.danger)
                    } else {
                        theme::strong(&notice.title)
                    };
                    ui.label(title);
                    ui.colored_label(colours.muted, &notice.body);
                    if !notice.actions.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            for (index, action) in notice.actions.iter().enumerate() {
                                let chosen = if index == 0 {
                                    theme::primary_button(ui, action.label())
                                } else {
                                    theme::pill_button(ui, action.label())
                                };
                                if chosen.clicked() {
                                    effect = Some(match action {
                                        Action::SetUpLog => Effect::SetUpLog,
                                        Action::ShowUpdate => Effect::ShowUpdate,
                                        other => Effect::Run(
                                            other.command().unwrap_or_default().to_string(),
                                        ),
                                    });
                                }
                            }
                        });
                    }
                });
                ui.add_space(12.0);
            }

            theme::card(colours).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for row in ping_rows(status) {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [90.0, 20.0],
                            Label::new(RichText::new(&row.label).color(colours.muted)),
                        );
                        ui.add_sized([110.0, 20.0], Label::new(theme::strong(&row.value)))
                            .on_hover_text(&row.tip);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.colored_label(colours.muted, RichText::new(row.note).small());
                        });
                    });
                    ui.add_space(2.0);
                }
            });
            ui.add_space(12.0);
            ui.colored_label(
                colours.muted,
                RichText::new(
                    "Blocks last until you pick again or restart the PC. Closing this window keeps \
                     them.",
                )
                .small(),
            );
            if matches!(status.hold, Hold::Ready { .. }) {
                ui.add_space(18.0);
                ready_sticker(ui, colours);
            }
        });
    effect
}

/// The three skewed stripes that stand for the app.
fn stripes(ui: &mut Ui, colours: Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(30.0, 22.0), Sense::hover());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, "DayShift Resolver")
    });
    let paint = |offset: f32, colour: Color32| {
        let left = rect.left() + offset;
        let top = rect.top() + 2.0;
        let bottom = rect.bottom() - 2.0;
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(left + 4.0, top),
                Pos2::new(left + 7.0, top),
                Pos2::new(left + 3.0, bottom),
                Pos2::new(left, bottom),
            ],
            colour,
            Stroke::NONE,
        ));
    };
    paint(0.0, colours.brand);
    paint(7.0, colours.text);
    paint(14.0, colours.brand);
    response
}

/// The wordmark and its stripes.
pub fn logo(ui: &mut Ui, colours: Palette) {
    ui.horizontal(|ui| {
        stripes(ui, colours);
        ui.add_space(2.0);
        ui.label(theme::logo_text("DAYSHIFT"));
        ui.label(theme::logo_text("RESOLVER"));
    });
}

/// The status pill for the header.
pub fn status_pill(ui: &mut Ui, status: &Status) {
    let colours = theme::of(ui);
    let label = status_label(status);
    let dot = !status.pick.is_empty() && status.error.is_none();
    egui::Frame::new()
        .fill(colours.raised)
        .stroke(Stroke::new(1.0, colours.line))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(11, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if dot {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
                    ui.painter()
                        .circle_filled(rect.center(), 3.5, colours.brand);
                }
                ui.label(RichText::new(label).color(colours.text).small());
            });
        });
}

/// One tilted sticker once the game has measured the pick. It's painted, not animated.
fn ready_sticker(ui: &mut Ui, colours: Palette) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(110.0, 48.0), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, "Ready"));
    let angle = -0.06f32;
    let center = rect.center();
    let turn = |offset: Vec2| {
        let (sin, cos) = angle.sin_cos();
        center
            + Vec2::new(
                offset.x * cos - offset.y * sin,
                offset.x * sin + offset.y * cos,
            )
    };
    let (half, tall) = (52.0, 19.0);
    let sticker = vec![
        turn(Vec2::new(-half, -tall)),
        turn(Vec2::new(half, -tall)),
        turn(Vec2::new(half, tall)),
        turn(Vec2::new(-half, tall)),
    ];
    ui.painter().add(egui::Shape::convex_polygon(
        sticker,
        colours.brand,
        Stroke::NONE,
    ));
    let font = FontId::new(20.0, egui::FontFamily::Name(theme::HEADING.into()));
    let galley = ui
        .painter()
        .layout_no_wrap("Ready".to_string(), font, colours.on_brand);
    let at = center - galley.size() / 2.0;
    ui.painter().add(egui::epaint::TextShape {
        pos: at,
        galley,
        underline: Stroke::NONE,
        fallback_color: colours.on_brand,
        override_text_color: None,
        opacity_factor: 1.0,
        angle,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::GameView;
    use crate::monitor::{Direct, Monitor};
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
    fn the_headline_says_what_is_blocked() {
        assert_eq!(headline(&status()), "All servers are open");
        let picked = Status {
            pick: "sgp".to_string(),
            pick_desc: Some("Singapore".to_string()),
            ..status()
        };
        assert_eq!(headline(&picked), "Locked to Singapore");
        let gone = Status {
            pick: "gone".to_string(),
            ..status()
        };
        assert_eq!(headline(&gone), "Locked to gone");
    }

    #[test]
    fn the_status_pill_covers_errors_and_the_offline_case() {
        assert_eq!(status_label(&status()), "All servers open");
        let picked = Status {
            pick: "sgp".to_string(),
            ..status()
        };
        assert_eq!(status_label(&picked), "Block on");
        assert_eq!(
            status_label(&Status {
                relays: RelayList::Offline,
                ..status()
            }),
            "Offline"
        );
        assert_eq!(
            status_label(&Status {
                error: Some("denied".to_string()),
                ..status()
            }),
            "Block error"
        );
    }

    #[test]
    fn direct_is_always_labelled_as_not_the_game_ping() {
        let rows = ping_rows(&status());
        let direct = rows.iter().find(|row| row.label == "Direct").unwrap();
        assert_eq!(direct.value, "No pick");
        assert!(direct.note.contains("not your game ping"));
        let picked = Status {
            pick: "sgp".to_string(),
            monitor: Monitor {
                direct: Direct::Ms(180),
                ..Monitor::default()
            },
            ..status()
        };
        let rows = ping_rows(&picked);
        let direct = rows.iter().find(|row| row.label == "Direct").unwrap();
        assert_eq!(direct.value, "180 ms");
        assert!(direct.note.contains("not your game ping"));
    }

    #[test]
    fn the_game_figure_is_labelled_exitlag_only_when_it_runs() {
        let picked = Status {
            pick: "sgp".to_string(),
            pick_desc: Some("Singapore".to_string()),
            ..status()
        };
        let rows = ping_rows(&picked);
        assert!(rows.iter().all(|row| row.label != "ExitLag"));
        let boosted = Status {
            monitor: Monitor {
                exitlag: true,
                ..Monitor::default()
            },
            ..picked
        };
        let rows = ping_rows(&boosted);
        let game = rows.iter().find(|row| row.label == "ExitLag").unwrap();
        assert!(game.note.contains("through ExitLag"));
    }

    #[test]
    fn a_backup_with_none_set_says_none() {
        let rows = ping_rows(&status());
        let backup = rows.iter().find(|row| row.label == "Backup").unwrap();
        assert_eq!(backup.value, "None");
    }
}
