//! Home: one headline, the server picker and the one notice that matters. Every measurement and
//! technical detail lives on Advanced, so a player who only wants to block a server isn't asked to
//! read it.

use super::app::ViewData;
use super::notice::{self, Action};
use super::picker::Picker;
use super::theme::{self, Palette};
use crate::monitor::{Hold, Tone};
use crate::session::{RelayList, Status};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, RichText, Sense, Stroke, Ui,
    Vec2,
};

/// Something Home asks the app to do. It never changes the session itself.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Run(String),
    SetUpLog,
    ShowUpdate,
}

/// The city or place in a relay description, so a headline can say "Frankfurt" instead of
/// "Datapacket Frankfurt (Germany)". The full description stays in the picker.
pub fn place(desc: &str) -> &str {
    let before = desc.split(" (").next().unwrap_or(desc);
    if let Some((first, _)) = before.split_once(" - ") {
        return first.trim();
    }
    before.split_whitespace().last().unwrap_or(before)
}

/// What Home shows above everything else.
pub fn headline(status: &Status) -> String {
    if status.pick.is_empty() {
        "All servers are open".to_string()
    } else {
        let name = status.pick_desc.as_deref().unwrap_or(&status.pick);
        format!("Locked to {}", place(name))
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

/// One figure on Home: the Direct ping, or the game's last ping from its log.
#[derive(Debug, Clone, PartialEq)]
pub struct Ping {
    pub label: &'static str,
    pub value: String,
    pub caption: String,
    pub tip: String,
    pub warn: bool,
}

/// The ping strip Home shows once a server is picked. The game's figure only appears when its log
/// has been found, because without a log there is nothing to read. The time is always shown, so
/// nobody mistakes the game's last measurement for a live counter.
pub fn pings(status: &Status) -> Vec<Ping> {
    if status.pick.is_empty() {
        return Vec::new();
    }
    let chips = status.chips();
    let mut pings = Vec::new();
    if let Some(direct) = chips.iter().find(|chip| chip.name == "Direct") {
        pings.push(Ping {
            label: "Direct",
            value: direct.value.clone(),
            caption: "this PC, not your game ping".to_string(),
            tip: direct.tip.clone(),
            warn: direct.tone == Tone::Warn,
        });
    }
    if status.monitor.log_found
        && let Some(game) = chips
            .iter()
            .find(|chip| chip.name == "Game" || chip.name == "ExitLag")
    {
        let caption = match &status.monitor.route {
            Some(route) => format!("from the game's log, {}", route.at),
            None => "from the game's log".to_string(),
        };
        pings.push(Ping {
            label: game.name,
            value: game.value.clone(),
            caption,
            tip: game.tip.clone(),
            warn: game.tone == Tone::Warn,
        });
    }
    pings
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
                    "Every other Steam relay is blocked."
                },
            );
            ui.add_space(12.0);

            theme::card(colours).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let mut label = None;
                ui.horizontal(|ui| {
                    label = Some(ui.label(theme::strong("Server")));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !status.pick.is_empty()
                            && theme::pill_button(ui, "Clear block").clicked()
                        {
                            effect = Some(Effect::Run("clear pick".to_string()));
                        }
                    });
                });
                ui.add_space(2.0);
                let label = label.expect("the label is drawn above");
                if let Some(command) = picker.show_labeled(ui, Some(data), Some(&label)) {
                    effect = Some(Effect::Run(command));
                }
            });
            ui.add_space(8.0);

            if let Some(notice) = notice::choose(status, status.update.available_version()) {
                theme::card(colours).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let title = RichText::new(&notice.title).size(16.0);
                    if notice.danger {
                        ui.label(title.color(colours.danger));
                    } else {
                        ui.label(title.family(egui::FontFamily::Name(theme::STRONG.into())));
                    }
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
                ui.add_space(10.0);
            } else if status.hold == Hold::InMatch {
                ui.colored_label(
                    colours.muted,
                    "In a match. A new server waits until the match ends.",
                );
                ui.add_space(8.0);
            }

            let pings = pings(status);
            if !pings.is_empty() {
                theme::card(colours).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let count = pings.len();
                    ui.columns(count, |columns| {
                        for (column, ping) in columns.iter_mut().zip(&pings) {
                            column.label(RichText::new(ping.label).color(colours.muted).small());
                            let value = RichText::new(&ping.value)
                                .family(egui::FontFamily::Name(theme::STRONG.into()))
                                .size(24.0)
                                .color(if ping.warn {
                                    colours.danger
                                } else {
                                    colours.text
                                });
                            column.label(value).on_hover_text(&ping.tip);
                            column.label(RichText::new(&ping.caption).color(colours.muted).small());
                        }
                    });
                });
                ui.add_space(10.0);
            }

            ui.colored_label(
                colours.muted,
                RichText::new(
                    "Start Deadlock after picking. If it's already running, restart it so it \
                     measures the new server.",
                )
                .small(),
            );
            ui.add_space(6.0);
            ui.colored_label(
                colours.muted,
                RichText::new(
                    "Closing the window keeps the block. It ends when you pick again or restart \
                     the PC.",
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
    fn home_shows_direct_and_the_game_ping_only_when_there_is_a_log() {
        assert!(pings(&status()).is_empty(), "nothing to ping yet");
        let picked = Status {
            pick: "sgp".to_string(),
            pick_desc: Some("Singapore".to_string()),
            monitor: Monitor {
                direct: Direct::Ms(180),
                ..Monitor::default()
            },
            ..status()
        };
        let shown = pings(&picked);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].label, "Direct");
        assert_eq!(shown[0].value, "180 ms");
        assert!(shown[0].caption.contains("not your game ping"));
        assert_eq!(shown[0].tip, direct_tip(&picked));

        let measured = Status {
            monitor: Monitor {
                log_found: true,
                route: Some(crate::analysis::Route {
                    site: "sgp".to_string(),
                    ms: 121,
                    at: "18:46".to_string(),
                    state: crate::analysis::RouteState::Measured,
                }),
                ..picked.monitor.clone()
            },
            ..picked.clone()
        };
        let shown = pings(&measured);
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[1].label, "Game");
        assert_eq!(shown[1].value, "121 ms");
        assert!(shown[1].caption.contains("18:46"));
        assert!(shown[1].caption.contains("game's log"));
    }

    #[test]
    fn the_game_ping_is_named_exitlag_while_it_runs() {
        let picked = Status {
            pick: "sgp".to_string(),
            pick_desc: Some("Singapore".to_string()),
            monitor: Monitor {
                exitlag: true,
                log_found: true,
                route: Some(crate::analysis::Route {
                    site: "sgp".to_string(),
                    ms: 119,
                    at: "18:46".to_string(),
                    state: crate::analysis::RouteState::Measured,
                }),
                ..Monitor::default()
            },
            ..status()
        };
        let shown = pings(&picked);
        assert_eq!(shown[1].label, "ExitLag");
        assert!(shown[1].caption.contains("game's log"));
    }

    fn direct_tip(status: &Status) -> String {
        status
            .chips()
            .into_iter()
            .find(|chip| chip.name == "Direct")
            .unwrap()
            .tip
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
    fn the_headline_uses_the_city_not_the_provider() {
        assert_eq!(place("Datapacket Frankfurt (Germany)"), "Frankfurt");
        assert_eq!(place("Alibaba Cloud Shanghai (China)"), "Shanghai");
        assert_eq!(place("Stockholm - Kista (Sweden)"), "Stockholm");
        assert_eq!(place("Johannesburg (South Africa)"), "Johannesburg");
        assert_eq!(place("Singapore"), "Singapore");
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
}
