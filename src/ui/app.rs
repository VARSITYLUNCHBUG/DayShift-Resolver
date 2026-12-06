//! The window: a header, a small set of screens and the console behind Advanced. It holds no logic
//! of its own: every action is a command line sent to the session, and everything shown comes from
//! querying it.

use super::advanced::{self, ConsolePage, ReportView};
use super::help;
use super::home::{self, Effect};
use super::notice;
use super::picker::Picker;
use super::rows::{self, View};
use super::settings::SettingsPage;
use super::theme;
use super::welcome::{self, WelcomePage};
use crate::guide;
use crate::log;
use crate::session::{Handle, Host, Output, Reply, Server, Setup, Status};
use crate::settings::{Group, Row};
use eframe::egui::{self, Context, Key, Modifiers, Ui, ViewportCommand};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Page {
    /// The first run, before anything else.
    Welcome,
    Home,
    Help,
    Settings,
    Advanced,
}

const TABS: [(Page, &str); 4] = [
    (Page::Home, "Home"),
    (Page::Help, "Help  F1"),
    (Page::Settings, "Settings  F2"),
    (Page::Advanced, "Advanced  F3"),
];

const DRAW_HIDDEN_OVERRIDE: &str = "DL_CONN_RS_DRAW_HIDDEN";

/// Everything the top of the window and Home show, from one round of queries.
#[derive(Debug, PartialEq)]
pub struct ViewData {
    pub servers: Vec<Server>,
    pub status: Status,
    pub config: Vec<Row>,
    pub view: View,
}

/// Results handed back to the UI thread, which never waits on the session.
pub enum Update {
    View(Box<ViewData>),
    Guide(Vec<guide::Section>),
    Report(Box<ReportView>),
    Setup(Setup),
    Applied(String),
    Console(bool),
    Quit,
}

/// What the session needs from this front-end.
pub struct UiHost {
    changed: Sender<()>,
    updates: Sender<Update>,
    console: Arc<AtomicBool>,
    ctx: Context,
}

impl UiHost {
    fn send(&self, update: Update) {
        let _ = self.updates.send(update);
        self.ctx.request_repaint();
    }
}

impl Host for UiHost {
    fn toggle_console(&self) -> bool {
        let visible = !self.console.fetch_not(Ordering::AcqRel);
        self.send(Update::Console(visible));
        visible
    }

    fn quit(&self) {
        self.send(Update::Quit);
    }

    fn changed(&self) {
        let _ = self.changed.send(());
    }
}

pub struct App {
    session: Handle,
    updates: Receiver<Update>,
    sender: Sender<Update>,
    ctx: Context,
    page: Page,
    picker: Picker,
    data: Option<Box<ViewData>>,
    guide: Vec<guide::Section>,
    report: Option<ReportView>,
    report_busy: bool,
    setup: Option<Setup>,
    settings: SettingsPage,
    console: ConsolePage,
    console_open: bool,
    welcome: WelcomePage,
    welcome_active: bool,
    /// Whether the first run has been looked at, so it isn't opened twice.
    welcome_checked: bool,
    /// Whether an update's leftover exe has been removed.
    cleaned_old: bool,
    /// Whether this launch has already asked about an update.
    update_checked: bool,
    theme: String,
    closing: bool,
    /// How many frames were drawn, because a window at rest should draw almost none.
    frames: u64,
    /// Handle input even when hidden, for test scripts, which may not have the window in view.
    draw_hidden: bool,
}

impl App {
    /// Starts a session through `start` and connects the window to it.
    pub fn start(ctx: Context, start: impl FnOnce(UiHost) -> Handle) -> Self {
        let (changed, changes) = channel();
        let (sender, updates) = channel();
        let console = Arc::new(AtomicBool::new(false));
        let session = start(UiHost {
            changed,
            updates: sender.clone(),
            console: console.clone(),
            ctx: ctx.clone(),
        });
        let (repaint, view_session, view_sender) = (ctx.clone(), session.clone(), sender.clone());
        thread::spawn(move || view_loop(&view_session, &changes, &view_sender, &repaint));
        let wake = ctx.clone();
        let console_visible = console.clone();
        // New log text only needs drawing while the console is on screen.
        log::set_wake(Box::new(move || {
            if console_visible.load(Ordering::Acquire) {
                wake.request_repaint();
            }
        }));
        Self {
            session,
            updates,
            sender,
            ctx,
            page: Page::Home,
            picker: Picker::default(),
            data: None,
            guide: Vec::new(),
            report: None,
            report_busy: false,
            setup: None,
            settings: SettingsPage::default(),
            console: ConsolePage::default(),
            console_open: false,
            welcome: WelcomePage::default(),
            welcome_active: false,
            welcome_checked: false,
            cleaned_old: false,
            update_checked: false,
            theme: String::new(),
            closing: false,
            frames: 0,
            draw_hidden: std::env::var_os(DRAW_HIDDEN_OVERRIDE).is_some(),
        }
    }

    /// Runs a command for typed data on a short-lived thread, and hands the result back.
    fn fetch(&self, line: &'static str, finish: fn(Reply) -> Update) {
        let (session, sender, ctx) = (self.session.clone(), self.sender.clone(), self.ctx.clone());
        thread::spawn(move || {
            let reply = session
                .query(line)
                .recv()
                .unwrap_or_else(|_| Err("The session has closed.".to_string()));
            let _ = sender.send(finish(reply));
            ctx.request_repaint();
        });
    }

    /// Runs a command as the user would, and shows how it went on the settings page.
    fn apply(&self, line: String) {
        let (session, sender, ctx) = (self.session.clone(), self.sender.clone(), self.ctx.clone());
        thread::spawn(move || {
            let message = applied_message(session.run(&line).recv().ok());
            let _ = sender.send(Update::Applied(message));
            ctx.request_repaint();
        });
    }

    fn run(&self, line: &str) {
        // The UI reacts to the "changed" signal rather than to individual replies.
        let _ = self.session.run(line);
    }

    fn fetch_guide(&self) {
        self.fetch("show guide", |reply| match reply {
            Ok(Output::Guide(sections)) => Update::Guide(sections),
            Ok(other) => Update::Guide(vec![guide::Section {
                title: String::new(),
                lines: other.render(),
            }]),
            Err(error) => Update::Guide(vec![guide::Section {
                title: String::new(),
                lines: vec![error],
            }]),
        });
    }

    fn fetch_report(&mut self) {
        if self.report_busy {
            return;
        }
        self.report_busy = true;
        self.report = Some(ReportView {
            findings: Vec::new(),
            text: vec!["Reading the game's log...".to_string()],
        });
        self.fetch("analyze log", |reply| match reply {
            Ok(Output::Report { findings, lines }) => {
                Update::Report(Box::new(ReportView::from_output(findings, lines)))
            }
            Ok(other) => Update::Report(Box::new(ReportView {
                findings: Vec::new(),
                text: other.render(),
            })),
            Err(error) => Update::Report(Box::new(ReportView {
                findings: Vec::new(),
                text: vec![error],
            })),
        });
    }

    fn fetch_setup(&self) {
        self.fetch("show setup", |reply| match reply {
            Ok(Output::Setup(setup)) => Update::Setup(setup),
            _ => Update::Setup(Setup::default()),
        });
    }

    fn take_updates(&mut self, ctx: &Context) {
        while let Ok(update) = self.updates.try_recv() {
            match update {
                Update::View(data) => self.take_view(ctx, data),
                Update::Guide(sections) => self.guide = sections,
                Update::Report(report) => {
                    self.report = Some(*report);
                    self.report_busy = false;
                }
                Update::Setup(setup) => self.setup = Some(setup),
                Update::Applied(message) => {
                    self.settings.message = message;
                    self.settings.reset_edits();
                }
                Update::Console(true) => {
                    self.console_open = true;
                    self.page = Page::Advanced;
                }
                Update::Console(false) => {
                    self.console_open = false;
                }
                Update::Quit => {
                    self.closing = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    fn take_view(&mut self, ctx: &Context, data: Box<ViewData>) {
        self.picker.sync(&data.status.pick);
        if self.data.as_ref().map(|old| &old.view.title) != Some(&data.view.title) {
            ctx.send_viewport_cmd(ViewportCommand::Title(data.view.title.clone()));
        }
        let theme = data
            .config
            .iter()
            .find(|row| row.key == "theme")
            .map(|row| row.value.as_str());
        if let Some(theme) = theme
            && theme != self.theme
        {
            self.theme = theme.to_string();
            theme::apply(ctx, theme);
        }
        if !self.welcome_checked {
            self.welcome_checked = true;
            let done = data.status.setup_done;
            if !done && data.status.pick.is_empty() {
                self.welcome_active = true;
                self.page = Page::Welcome;
                self.fetch_setup();
            }
        }
        if !self.update_checked && data.status.check_updates && self.welcome_checked {
            self.update_checked = true;
            self.run("check update");
        }
        self.data = Some(data);
    }

    /// Moves to a screen. The console has its own command, because its report starts and stops with
    /// it. Opening Advanced by tab or F3 closes the console first.
    fn open(&mut self, page: Page) {
        if page == self.page && page != Page::Advanced {
            return;
        }
        if self.console_open && page != Page::Advanced {
            self.run("toggle console");
            self.console_open = false;
        }
        if self.page == Page::Advanced && page == Page::Advanced && self.console_open {
            self.run("toggle console");
            self.console_open = false;
        }
        match page {
            Page::Advanced if self.report.is_none() => self.fetch_report(),
            Page::Help if self.guide.is_empty() => self.fetch_guide(),
            Page::Home if self.welcome_active => {
                self.page = Page::Welcome;
                self.settings.reset_edits();
                return;
            }
            _ => {}
        }
        self.settings.reset_edits();
        self.page = page;
    }

    /// Filtered first, so these keys work whichever control has focus, and never type into one.
    fn hotkeys(&mut self, ctx: &Context) {
        let pressed = |key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        if pressed(Key::F1) {
            self.open(Page::Help);
        }
        if pressed(Key::F2) {
            self.open(Page::Settings);
        }
        if pressed(Key::F3) {
            self.open(Page::Advanced);
        }
        let backtick = ctx.input_mut(|input| {
            let text = |event: &egui::Event| {
                matches!(event, egui::Event::Text(text) if text == "`" || text == "~")
            };
            let typed = input.events.iter().any(text);
            input.events.retain(|event| !text(event));
            typed | input.consume_key(Modifiers::NONE, Key::Backtick)
        });
        if backtick {
            self.toggle_console_key();
        }
        // An open list and a half-typed command both use Esc for themselves.
        let esc_is_free = !self.picker.is_open()
            && !(self.console_open && self.console.has_input())
            && self.page != Page::Home
            && self.page != Page::Welcome;
        if esc_is_free && pressed(Key::Escape) {
            self.open(Page::Home);
        }
    }

    fn toggle_console_key(&mut self) {
        if self.page == Page::Advanced && self.console_open {
            self.run("toggle console");
        } else {
            if self.page != Page::Advanced {
                self.page = Page::Advanced;
            }
            self.run("toggle console");
        }
    }

    /// Closing is a command, so a setting can act on it before the window goes.
    fn handle_close(&mut self, ctx: &Context) {
        if !self.closing && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.run("quit");
        }
    }

    fn tabs(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (page, label) in TABS {
                let active =
                    self.page == page || (page == Page::Home && self.page == Page::Welcome);
                if theme::tab(ui, active, label).clicked() && self.page != page {
                    self.open(page);
                }
            }
        });
    }

    fn header(&mut self, ui: &mut Ui) {
        let colours = theme::of(ui);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            home::logo(ui, colours);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(version) = self
                    .data
                    .as_ref()
                    .and_then(|data| data.status.update.available_version())
                {
                    egui::Frame::new()
                        .fill(colours.raised)
                        .stroke(egui::Stroke::new(1.0, colours.strong_line))
                        .corner_radius(egui::CornerRadius::same(14))
                        .inner_margin(egui::Margin::symmetric(11, 5))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(format!("Update {version}"))
                                    .color(colours.brand)
                                    .small(),
                            );
                        });
                    ui.add_space(4.0);
                }
                if let Some(data) = &self.data {
                    home::status_pill(ui, &data.status);
                }
            });
        });
        ui.add_space(6.0);
        self.tabs(ui);
        ui.add_space(2.0);
    }

    fn body(&mut self, ui: &mut Ui) {
        match self.page {
            Page::Welcome => {
                let effect = self.welcome.show(
                    ui,
                    self.data.as_deref(),
                    self.setup.as_ref(),
                    &mut self.picker,
                );
                self.welcome_effect(effect);
            }
            Page::Home => {
                let effect = home::show(ui, self.data.as_deref(), &mut self.picker);
                self.home_effect(effect);
            }
            Page::Help => help::show(ui, &self.guide),
            Page::Settings => {
                if let Some(data) = &self.data {
                    let (config, servers) = (data.config.clone(), data.servers.clone());
                    let line = self.settings.show(
                        ui,
                        &config,
                        &servers,
                        &[Group::Playing, Group::App],
                        true,
                    );
                    if let Some(line) = line {
                        self.apply(line);
                    }
                }
                if !self.settings.message.is_empty() {
                    let colours = theme::of(ui);
                    ui.add_space(6.0);
                    ui.colored_label(colours.muted, self.settings.message.as_str());
                }
            }
            Page::Advanced => self.advanced(ui),
        }
    }

    fn advanced(&mut self, ui: &mut Ui) {
        let colours = theme::of(ui);
        if self.console_open {
            egui::Panel::bottom("advanced-console")
                .resizable(true)
                .default_size(250.0)
                .show(ui, |ui| {
                    let can_focus = !self.picker.is_open();
                    self.console.show(ui, &self.session, can_focus);
                });
        }
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.label(theme::heading("Advanced"));
                ui.add_space(8.0);
                if let Some(data) = &self.data {
                    let notice =
                        notice::choose(&data.status, data.status.update.available_version());
                    advanced::details(ui, &data.status, notice.as_ref());
                    ui.add_space(14.0);
                }
                let choice = advanced::report(ui, self.report.as_ref(), self.report_busy);
                match choice {
                    Some(advanced::Choice::Rerun) => self.fetch_report(),
                    Some(advanced::Choice::Copy) => {
                        if let Some(report) = &self.report {
                            ui.ctx().copy_text(report.text.join("\r\n"));
                        }
                    }
                    None => {}
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if let Some(command) = advanced::diagnostics(ui) {
                        self.run(command);
                    }
                    if !self.console_open {
                        if theme::pill_button(ui, "Console  `").clicked() {
                            self.run("toggle console");
                        }
                    } else if theme::pill_button(ui, "Hide console").clicked() {
                        self.run("toggle console");
                    }
                });
                ui.add_space(10.0);
                ui.label(theme::section("Full report"));
                ui.add_space(4.0);
                advanced::report_text(ui, self.report.as_ref());
                ui.add_space(12.0);
                ui.separator();
                if let Some(data) = &self.data {
                    let (config, servers) = (data.config.clone(), data.servers.clone());
                    let line = self
                        .settings
                        .show(ui, &config, &servers, &[Group::Advanced], false);
                    if let Some(line) = line {
                        self.apply(line);
                    }
                }
                if self.data.is_none() {
                    ui.label("Loading...");
                }
                ui.add_space(8.0);
                ui.colored_label(colours.muted, self.settings.message.as_str());
            });
    }

    fn home_effect(&mut self, effect: Option<Effect>) {
        match effect {
            Some(Effect::Run(line)) => self.run(&line),
            Some(Effect::SetUpLog) => self.open(Page::Help),
            Some(Effect::ShowUpdate) => self.open(Page::Advanced),
            None => {}
        }
    }

    fn welcome_effect(&mut self, effect: Option<welcome::Effect>) {
        match effect {
            Some(welcome::Effect::Run(line)) => self.run(&line),
            Some(welcome::Effect::Check) => self.fetch_setup(),
            Some(welcome::Effect::Done) => {
                self.welcome_active = false;
                self.run("set config setup_done on");
                self.page = Page::Home;
            }
            None => {}
        }
    }

    /// What must keep working while the window is minimized or covered, when no UI pass runs: closing
    /// from the taskbar, and the title staying true.
    fn background(&mut self, ctx: &Context) {
        self.take_updates(ctx);
        self.handle_close(ctx);
        if self.draw_hidden && ctx.input(|input| input.viewport().visible()) == Some(false) {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        }
    }

    /// Draws everything. Separate from `eframe::App` so tests can drive it without a window.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.ctx != ctx {
            // A test harness makes its own context. Adopt it so a theme change reaches the window.
            self.ctx = ctx.clone();
            if !self.theme.is_empty() {
                theme::apply(&ctx, &self.theme);
            }
        }
        self.background(&ctx);
        self.hotkeys(&ctx);
        egui::Panel::top("header").show(ui, |ui| self.header(ui));
        egui::CentralPanel::default().show(ui, |ui| self.body(ui));
    }

    #[cfg(test)]
    pub fn page(&self) -> Page {
        self.page
    }

    #[cfg(test)]
    pub fn is_loaded(&self) -> bool {
        self.data.is_some()
    }

    #[cfg(test)]
    pub fn data(&self) -> Option<&ViewData> {
        self.data.as_deref()
    }

    #[cfg(test)]
    pub fn report_text(&self) -> String {
        self.report
            .as_ref()
            .map(|report| report.text.join("\n"))
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub fn report_ready(&self) -> bool {
        !self.report_busy
    }

    #[cfg(test)]
    pub fn guide_ready(&self) -> bool {
        !self.guide.is_empty()
    }

    #[cfg(test)]
    pub fn console_open(&self) -> bool {
        self.console_open
    }

    #[cfg(test)]
    pub fn welcome_step(&self) -> usize {
        self.welcome.step()
    }

    #[cfg(test)]
    pub fn session(&self) -> &Handle {
        &self.session
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.background(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if !self.cleaned_old {
            // A finished update leaves the old exe beside this one, which can only go once the
            // process that ran it has exited.
            self.cleaned_old = crate::update_win::cleanup_old();
        }
        self.frames += 1;
        self.show(ui);
    }

    fn on_exit(&mut self) {
        log!("closing after drawing {} frames", self.frames);
    }
}

fn applied_message(reply: Option<Reply>) -> String {
    match reply {
        Some(Ok(output)) => format!("Saved: {}", output.render().join(" ")),
        Some(Err(error)) => format!("Not changed: {error}"),
        None => "The session has closed.".to_string(),
    }
}

/// Refreshes the view whenever the session reports a change. It's a separate thread so the UI thread
/// never waits on the session, and repaints are only asked for when something really changed.
fn view_loop(session: &Handle, changes: &Receiver<()>, updates: &Sender<Update>, ctx: &Context) {
    while changes.recv().is_ok() {
        while changes.try_recv().is_ok() {}
        let servers = session.query("list servers").recv();
        let status = session.query("show status").recv();
        let config = session.query("show config").recv();
        if let (
            Ok(Ok(Output::Servers(servers))),
            Ok(Ok(Output::Status(status))),
            Ok(Ok(Output::Config(config))),
        ) = (servers, status, config)
        {
            let view = rows::build_view(&servers, &status);
            let data = ViewData {
                servers,
                status: *status,
                config,
                view,
            };
            if updates.send(Update::View(Box::new(data))).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applied_messages_say_what_happened() {
        assert_eq!(
            applied_message(Some(Ok(Output::Lines(vec!["ping_every = 30".to_string()])))),
            "Saved: ping_every = 30"
        );
        assert_eq!(
            applied_message(Some(Err("ping_every must be 0 to 300".to_string()))),
            "Not changed: ping_every must be 0 to 300"
        );
        assert!(applied_message(None).contains("closed"));
    }
}
