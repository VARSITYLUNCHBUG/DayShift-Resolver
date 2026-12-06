//! The searchable server dropdown: a text box over a popup of rows grouped by region. What's listed
//! is decided in `rows`. Choosing a row hands back a command line and does nothing itself.

use super::app::ViewData;
use super::rows::{self, Row};
use super::theme;
use eframe::egui::{
    self, Align2, CornerRadius, Frame, Id, Key, Margin, Modifiers, PopupCloseBehavior, Pos2,
    Response, Role, ScrollArea, Sense, Stroke, TextEdit, TextStyle, Ui, Vec2, WidgetInfo,
};

const ROW_HEIGHT: f32 = 26.0;
const HEADER_HEIGHT: f32 = 24.0;
const LIST_PAD: f32 = 8.0;
const INDENT: f32 = 14.0;
const CHEVRON_WIDTH: f32 = 26.0;
const CONTROL_HEIGHT: f32 = 38.0;
const LIST_MARGIN: f32 = 24.0;

#[derive(Default)]
pub struct Picker {
    open: bool,
    query: String,
    highlight: Option<usize>,
    /// The code the dropdown last showed, so choosing it again doesn't issue a command.
    selected: String,
    /// Scroll the highlighted row into view on the next frame.
    reveal: bool,
    /// Whether the window was active last frame, so only leaving it closes the list.
    was_active: bool,
}

impl Picker {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Takes the session's pick, unless someone is using the list.
    pub fn sync(&mut self, pick: &str) {
        if !self.open {
            pick.clone_into(&mut self.selected);
        }
    }

    fn open_list(&mut self, rows: &[Row]) {
        self.open = true;
        self.query.clear();
        self.highlight = rows::position(rows, &self.selected);
        self.reveal = true;
    }

    fn close(&mut self, ui: &Ui, id: Id) {
        self.open = false;
        self.query.clear();
        self.highlight = None;
        ui.memory_mut(|memory| memory.surrender_focus(id));
    }

    /// Closes the list and returns the command for this server, if it changes anything.
    fn choose(&mut self, ui: &Ui, id: Id, code: &str) -> Option<String> {
        self.close(ui, id);
        if self.selected == code {
            return None;
        }
        code.clone_into(&mut self.selected);
        Some(if code.is_empty() {
            "clear pick".to_string()
        } else {
            format!("set pick {code}")
        })
    }

    /// Arrow keys, Enter and Esc, taken before the text box can see them.
    fn keys(&mut self, ui: &Ui, id: Id, rows: &[Row]) -> Option<String> {
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        if pressed(Key::Escape) {
            self.close(ui, id);
            return None;
        }
        if pressed(Key::ArrowDown) {
            self.highlight = rows::step(rows, self.highlight, true);
            self.reveal = true;
        }
        if pressed(Key::ArrowUp) {
            self.highlight = rows::step(rows, self.highlight, false);
            self.reveal = true;
        }
        if pressed(Key::Enter) {
            let code = self
                .highlight
                .and_then(|at| rows.get(at))
                .or_else(|| rows.iter().find(|row| !row.is_header()))
                .and_then(|row| row.code.clone());
            return code.and_then(|code| self.choose(ui, id, &code));
        }
        None
    }

    /// Draws the box and, while open, the list. Returns a command line to run.
    pub fn show(&mut self, ui: &mut Ui, data: Option<&ViewData>) -> Option<String> {
        self.show_labeled(ui, data, None)
    }

    /// The same, with the visible label drawn by the caller so a card can own it.
    pub fn show_labeled(
        &mut self,
        ui: &mut Ui,
        data: Option<&ViewData>,
        label: Option<&egui::Response>,
    ) -> Option<String> {
        let id = ui.scope_id().with("server-picker");
        let colours = theme::of(ui);
        let Some(data) = data else {
            let name = match label {
                Some(label) => label.id,
                None => ui.label("Server").id,
            };
            let mut loading = "Loading the relay list...".to_string();
            Frame::new()
                .fill(colours.ground)
                .stroke(Stroke::new(1.0, colours.line))
                .corner_radius(CornerRadius::same(14))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.horizontal(|ui| {
                        let width = ui.available_width() - CHEVRON_WIDTH - 8.0;
                        ui.add_enabled(
                            false,
                            TextEdit::singleline(&mut loading)
                                .frame(Frame::NONE.inner_margin(Margin::symmetric(20, 0)))
                                .align(Align2::LEFT_CENTER)
                                .desired_width(width),
                        )
                        .labelled_by(name);
                        ui.add_enabled_ui(false, |ui| {
                            self.chevron(ui, colours);
                        });
                        ui.add_space(8.0);
                    });
                });
            return None;
        };
        let query = if self.open { self.query.as_str() } else { "" };
        let mut rows = rows::build_rows(&data.servers, &data.status, query);
        let mut command = None;
        if self.open {
            command = self.keys(ui, id, &rows);
        }

        let full = rows::build_rows(&data.servers, &data.status, "");
        let current = rows::position(&full, &self.selected)
            .map_or_else(String::new, |at| full[at].label.clone());
        let mut text = if self.open {
            self.query.clone()
        } else {
            current.clone()
        };

        let focused = ui.memory(|memory| memory.has_focus(id));
        let border = if self.open || focused {
            colours.strong_line
        } else {
            colours.line
        };
        let shown = Frame::new()
            .fill(colours.ground)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(CornerRadius::same(14))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.horizontal(|ui| {
                    let name = match label {
                        Some(label) => label.id,
                        None => ui.label("Server").id,
                    };
                    let width = ui.available_width() - CHEVRON_WIDTH - 8.0;
                    let edit = ui
                        .add_sized(
                            [width, CONTROL_HEIGHT],
                            TextEdit::singleline(&mut text)
                                .id(id)
                                .frame(Frame::NONE.inner_margin(Margin::symmetric(20, 0)))
                                .align(Align2::LEFT_CENTER)
                                .desired_width(f32::INFINITY),
                        )
                        .labelled_by(name);
                    if text.is_empty() && !current.is_empty() {
                        ui.painter().text(
                            edit.rect.left_center() + Vec2::new(20.0, 0.0),
                            Align2::LEFT_CENTER,
                            current.as_str(),
                            TextStyle::Body.resolve(ui.style()),
                            colours.muted,
                        );
                    }
                    let chevron = self.chevron(ui, colours);
                    ui.add_space(8.0);
                    (edit, chevron)
                })
                .inner
            });
        let row = shown.response;
        let (edit, chevron) = shown.inner;

        // Text can arrive with no focus, from dictation or a screen reader, so this opens the list too.
        if edit.changed() {
            self.open = true;
            self.query.clone_from(&text);
            rows = rows::build_rows(&data.servers, &data.status, &self.query);
            self.highlight = rows::first_match(&rows, &self.query);
            self.reveal = true;
        }
        if chevron.clicked() {
            if self.open {
                self.close(ui, id);
            } else {
                self.open_list(&full);
                rows = full;
                ui.memory_mut(|memory| memory.request_focus(id));
            }
        } else if !self.open && edit.has_focus() {
            self.open_list(&full);
            rows = full;
        }
        let window_inactive = ui.input(|input| input.viewport().focused) == Some(false);
        if self.open && window_inactive && self.was_active {
            self.close(ui, id);
        }
        self.was_active = !window_inactive;
        if self.open {
            // Clicking the list or its scrollbar shouldn't stop typing from reaching the box.
            ui.memory_mut(|memory| memory.request_focus(id));
            let (over_popup, chosen) = self.popup(ui, &row, &rows);
            if let Some(code) = chosen {
                command = self.choose(ui, id, &code);
            } else if clicked_away(ui, &row, over_popup) {
                self.close(ui, id);
            }
        }
        command
    }

    /// The chevron inside the row, so the whole control reads as one box.
    fn chevron(&self, ui: &mut Ui, colours: theme::Palette) -> Response {
        let size = Vec2::new(CHEVRON_WIDTH, CONTROL_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| {
            WidgetInfo::labeled(Role::Button, ui.is_enabled(), "Open the server list")
        });
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.hovered() {
            ui.painter().rect_filled(
                rect.shrink2(Vec2::new(5.0, 7.0)),
                CornerRadius::same(8),
                colours.raised,
            );
        }
        let color = if ui.is_enabled() {
            colours.text
        } else {
            colours.muted
        };
        let center = rect.center();
        let (x, y) = if self.open { (5.0, -3.0) } else { (5.0, 3.0) };
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(center.x - x, center.y - y),
                Pos2::new(center.x + x, center.y - y),
                Pos2::new(center.x, center.y + y),
            ],
            color,
            Stroke::NONE,
        ));
        response
    }

    /// Draws the list under the row. Returns whether the pointer is over it, and any row clicked.
    fn popup(&mut self, ui: &Ui, row: &Response, rows: &[Row]) -> (bool, Option<String>) {
        let width = row.rect.width();
        let room = ui.ctx().content_rect().bottom() - row.rect.bottom() - LIST_MARGIN;
        let mut chosen = None;
        let shown = egui::Popup::from_response(row)
            .open(true)
            .close_behavior(PopupCloseBehavior::IgnoreClicks)
            .width(width)
            .show(|ui| {
                ui.set_width(width - 2.0 * ui.spacing().window_margin.leftf());
                if rows.is_empty() {
                    let muted = theme::of(ui).muted;
                    ui.colored_label(muted, "No matching servers");
                    return;
                }
                ScrollArea::vertical()
                    .max_height(room.max(HEADER_HEIGHT))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (index, row) in rows.iter().enumerate() {
                            if let Some(code) = self.row(ui, index, row) {
                                chosen = Some(code);
                            }
                        }
                    });
            });
        self.reveal = false;
        let over = shown.is_some_and(|inner| {
            ui.input(|input| input.pointer.interact_pos())
                .is_some_and(|at| inner.response.rect.contains(at))
        });
        (over, chosen)
    }

    /// Draws one row, and returns its code if it was clicked.
    fn row(&mut self, ui: &mut Ui, index: usize, row: &Row) -> Option<String> {
        let colours = theme::of(ui);
        let width = ui.available_width();
        let font = TextStyle::Body.resolve(ui.style());
        if row.is_header() {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(width, HEADER_HEIGHT), Sense::hover());
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &row.label));
            ui.painter().text(
                rect.left_center() + Vec2::new(LIST_PAD + 4.0, 0.0),
                Align2::LEFT_CENTER,
                &row.label,
                TextStyle::Small.resolve(ui.style()),
                colours.muted,
            );
            return None;
        }
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::click());
        let inner = rect.shrink2(Vec2::new(LIST_PAD, 0.0));
        let highlighted = self.highlight == Some(index);
        response.widget_info(|| {
            WidgetInfo::selected(Role::ListBoxOption, true, highlighted, &row.label)
        });
        if response.hovered() && ui.input(|input| input.pointer.delta() != Vec2::ZERO) {
            self.highlight = Some(index);
        }
        if highlighted {
            ui.painter().rect_filled(inner, 8.0, colours.raised);
        }
        if highlighted && self.reveal {
            ui.scroll_to_rect(rect, None);
        }
        let text = colours.text;
        ui.painter().text(
            inner.left_center() + Vec2::new(INDENT, 0.0),
            Align2::LEFT_CENTER,
            &row.label,
            font,
            text,
        );
        response.clicked().then(|| row.code.clone()).flatten()
    }
}

fn clicked_away(ui: &Ui, row: &Response, over: bool) -> bool {
    !over && !row.hovered() && ui.input(|input| input.pointer.any_pressed())
}
