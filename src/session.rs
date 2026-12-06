//! The app's core: owns the firewall, relays and pick, and runs commands one at a time.
//!
//! Front-ends only send command lines to a [`Handle`]. The session knows nothing about windows; a
//! [`Host`] gives it the few things it needs from whichever front-end started it.

use crate::analysis::{self, GameView};
use crate::command::{self, Command, ServerName, Target};
use crate::diag;
use crate::fetch::{self, Wake};
use crate::guide;
use crate::log;
use crate::monitor::{self, Chip, Control, Direct, GameLog, Hold, Monitor};
use crate::sdr::{self, Blocks, Pops};
use crate::settings::{self, Row, Settings};
use crate::update::{self, State};
use crate::update_win::{self, Updates};
use crate::wfp::{Applied, Engine};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// What the session blocks with. The real one is the WFP [`Engine`].
pub trait Firewall: Send + 'static {
    /// The block in place. An error means it couldn't be read, which never means there is none.
    fn applied(&self) -> Result<Option<Applied>, String>;
    fn apply(&self, stamp: &str, blocks: &Blocks) -> Result<(), String>;
    fn clear(&self) -> Result<(), String>;
    fn watch_drops(&self, on: bool) -> Result<(), String>;
}

impl Firewall for Engine {
    fn applied(&self) -> Result<Option<Applied>, String> {
        Engine::applied(self)
    }
    fn apply(&self, stamp: &str, blocks: &Blocks) -> Result<(), String> {
        Engine::apply(self, stamp, blocks)
    }
    fn clear(&self) -> Result<(), String> {
        Engine::clear(self)
    }
    fn watch_drops(&self, on: bool) -> Result<(), String> {
        Engine::watch_drops(self, on)
    }
}

/// What a command needs from the front-end that started the session.
pub trait Host: Send + 'static {
    /// Shows or hides the console, returning whether it's now visible.
    fn toggle_console(&self) -> bool;
    fn quit(&self);
    /// State a front-end might display has changed, so it should query again.
    fn changed(&self);
}

#[derive(Debug, Clone, PartialEq)]
pub struct Server {
    pub code: String,
    pub desc: String,
    pub relays: usize,
}

/// How good the relay list is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RelayList {
    #[default]
    Loading,
    Current,
    /// Loaded earlier, and the latest refresh didn't fully succeed.
    Stale,
    /// Nothing has loaded and the last attempt failed.
    Offline,
}

/// A pick waiting for the match to end.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    pub server: String,
    pub desc: String,
    pub backup: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    /// Empty when nothing is picked.
    pub pick: String,
    /// `None` until the pick is found in a loaded relay list.
    pub pick_desc: Option<String>,
    pub backup: Option<String>,
    pub blocked: usize,
    pub sites_blocked: usize,
    pub relays: RelayList,
    /// Why the firewall couldn't be read or written, if it couldn't.
    pub error: Option<String>,
    pub monitor: Monitor,
    /// A pick waiting for the match to end, so switching doesn't cut it.
    pub pending: Option<Pending>,
    /// Whether the game's ping table matches the block.
    pub view: GameView,
    /// What a switch still needs.
    pub hold: Hold,
    /// Whether the first run is finished or skipped.
    pub setup_done: bool,
    /// Whether to look for an update once at launch.
    pub check_updates: bool,
    /// What the last update check or install did.
    pub update: State,
}

impl Status {
    /// Whether a pick waits for a match, and what a switch still needs.
    pub fn hold_chip(&self) -> Option<Chip> {
        let pending = self.pending.as_ref().map(|pending| pending.server.as_str());
        monitor::hold_chip(&self.pick, pending, self.view, &self.monitor)
    }

    /// The counters and the hold, in the order the window shows them.
    pub fn chips(&self) -> Vec<Chip> {
        let mut chips: Vec<Chip> = monitor::direct_chip(&self.pick, &self.monitor)
            .into_iter()
            .collect();
        chips.push(monitor::route_chip(&self.pick, &self.monitor));
        chips.extend(self.hold_chip());
        chips
    }
}

/// A command's result as data, so a UI never has to parse text.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    Lines(Vec<String>),
    Servers(Vec<Server>),
    Status(Box<Status>),
    Config(Vec<Row>),
    /// The game log report: what it found, and the whole text.
    Report {
        findings: Vec<analysis::Finding>,
        lines: Vec<String>,
    },
    Guide(Vec<guide::Section>),
    Setup(Setup),
    About(About),
    Update(State),
}

/// What match detection has and still needs.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Setup {
    pub steam: bool,
    pub log_found: bool,
    /// A game is running.
    pub game: bool,
    pub game_log: GameLog,
    pub exitlag: bool,
    /// The first run screen has been finished or skipped, or a block was already on.
    pub done: bool,
}

impl Setup {
    fn render(&self) -> Vec<String> {
        let found = |yes| if yes { "found" } else { "not found" };
        let game = match (self.game, self.game_log) {
            (false, _) => "not running",
            (true, GameLog::Writing) => "running and writing its log",
            (true, GameLog::Silent) => "running without writing its log",
            (true, _) => "running, log not written yet",
        };
        vec![
            format!("first run: {}", if self.done { "done" } else { "not done" }),
            format!("launch options: {}", guide::LAUNCH_OPTIONS),
            format!("Steam: {}", found(self.steam)),
            format!("game log: {}", found(self.log_found)),
            format!("game: {game}"),
            format!(
                "ExitLag: {}",
                if self.exitlag {
                    "running"
                } else {
                    "not running"
                }
            ),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct About {
    pub version: &'static str,
    pub repository: &'static str,
    pub licence: &'static str,
}

const ABOUT: About = About {
    version: env!("CARGO_PKG_VERSION"),
    repository: env!("CARGO_PKG_REPOSITORY"),
    licence: include_str!("../LICENSE"),
};

/// Built in, because an update replaces only the exe.
const NOTICES: &str = include_str!("../assets/THIRD_PARTY_NOTICES.txt");

impl About {
    fn render(&self) -> Vec<String> {
        let mut lines = vec![
            format!("DayShift Resolver {}", self.version),
            self.repository.to_string(),
            String::new(),
        ];
        lines.extend(self.licence.lines().map(str::to_string));
        lines.push(String::new());
        lines.push("'show notices' prints the licences of the code it's built from.".to_string());
        lines
    }
}

impl Output {
    fn line(text: String) -> Self {
        Self::Lines(vec![text])
    }

    /// The same result as log lines.
    pub fn render(&self) -> Vec<String> {
        match self {
            Self::Lines(lines) => lines.clone(),
            Self::Servers(servers) => {
                let mut rows: Vec<String> = servers
                    .iter()
                    .map(|server| {
                        let relays = server.relays;
                        format!("{:<6} {relays:>3} relays  {}", server.code, server.desc)
                    })
                    .collect();
                if rows.is_empty() {
                    rows.push("no servers".to_string());
                }
                rows
            }
            Self::Status(status) => {
                let pick = match (status.pick.as_str(), &status.pick_desc) {
                    ("", _) => "pick: none, all servers open".to_string(),
                    (pick, Some(desc)) => format!(
                        "pick: {pick} {desc}{}, {} blocked across {}",
                        status
                            .backup
                            .as_ref()
                            .map_or(String::new(), |backup| format!(", backup {backup}")),
                        crate::plural(status.blocked, "relay"),
                        crate::plural(status.sites_blocked, "site")
                    ),
                    (pick, None) => format!("pick: {pick}, not in the loaded relay list"),
                };
                let mut lines = vec![pick];
                match status.relays {
                    RelayList::Current => {}
                    RelayList::Loading => lines.push("relays: not loaded yet".to_string()),
                    RelayList::Stale => {
                        lines.push("relays: couldn't refresh, using the last list".to_string());
                    }
                    RelayList::Offline => {
                        lines.push("relays: not loaded yet".to_string());
                        lines.push("network: offline, retrying".to_string());
                    }
                }
                if let Some(error) = &status.error {
                    lines.push(format!("error: {error}"));
                }
                lines.extend(status.chips().iter().map(Chip::line));
                lines
            }
            Self::Config(rows) => rows
                .iter()
                .flat_map(|row| {
                    [
                        format!("{:<16} {}  ({})", row.key, row.value, row.allowed),
                        format!("    {}", row.about),
                    ]
                })
                .collect(),
            Self::Report { lines, .. } => lines.clone(),
            Self::Guide(_) => guide::lines(),
            Self::Setup(setup) => setup.render(),
            Self::About(about) => about.render(),
            Self::Update(state) => state.render(),
        }
    }
}

pub type Reply = Result<Output, String>;

/// How a command is answered.
enum Step {
    Done(Reply),
    /// Work that can take a while. It runs off the session's thread, so it never delays a pick.
    Slow(Box<dyn FnOnce() -> Reply + Send>),
}

impl Step {
    fn slow(job: impl FnOnce() -> Reply + Send + 'static) -> Self {
        Self::Slow(Box::new(job))
    }
}

fn print(result: &Reply) {
    match result {
        Ok(output) => output.render().into_iter().for_each(log::line),
        Err(error) => log!("error: {error}"),
    }
}

enum Message {
    Request {
        line: String,
        silent: bool,
        reply: Sender<Reply>,
    },
    /// A relay list, and whether every app's config is in it yet.
    Relays {
        pops: Pops,
        complete: bool,
        fresh: bool,
    },
    Offline,
    Monitor(Monitor),
    #[cfg(test)]
    Update(State),
}

/// How front-ends reach the session. Cheap to clone.
#[derive(Clone)]
pub struct Handle {
    tx: Sender<Message>,
    servers: Arc<Mutex<Vec<ServerName>>>,
}

impl Handle {
    /// Runs a command as the user would: echoed to the log along with its result.
    pub fn run(&self, line: &str) -> Receiver<Reply> {
        self.send(line, false)
    }

    /// Runs a command for its data, without logging. For a UI keeping itself up to date.
    pub fn query(&self, line: &str) -> Receiver<Reply> {
        self.send(line, true)
    }

    /// Hands the session a relay list, as a fetch would.
    #[cfg(test)]
    pub fn inject_relays(&self, pops: Pops) {
        let _ = self.tx.send(Message::Relays {
            pops,
            complete: true,
            fresh: true,
        });
    }

    /// Hands the session a counter update, as the monitor thread would.
    #[cfg(test)]
    pub fn inject_monitor(&self, state: Monitor) {
        let _ = self.tx.send(Message::Monitor(state));
    }

    /// Hands the session an update state, as an update check would.
    #[cfg(test)]
    pub fn inject_update(&self, state: State) {
        let _ = self.tx.send(Message::Update(state));
    }

    /// Tells the session Steam couldn't be reached.
    #[cfg(test)]
    pub fn inject_offline(&self) {
        let _ = self.tx.send(Message::Offline);
    }

    /// The known servers for completion. Available immediately, even during a slow command.
    pub fn servers(&self) -> Vec<ServerName> {
        self.servers.lock().unwrap().clone()
    }

    fn send(&self, line: &str, silent: bool) -> Receiver<Reply> {
        let (reply, receiver) = channel();
        let _ = self.tx.send(Message::Request {
            line: line.to_string(),
            silent,
            reply,
        });
        receiver
    }
}

pub fn spawn(firewall: impl Firewall, host: impl Host) -> Handle {
    let (tx, rx) = channel();
    let settings_path = settings::default_path();
    let (settings, notes) = settings_path
        .as_deref()
        .map_or_else(Default::default, settings::load);
    notes.into_iter().for_each(log::line);
    let fetch_tx = tx.clone();
    let wake = fetch::spawn(settings.refresh_minutes, move |relays| {
        let message = relays.map_or(Message::Offline, |relays| Message::Relays {
            pops: relays.pops,
            complete: relays.complete,
            fresh: relays.fresh,
        });
        fetch_tx.send(message).is_ok()
    });
    let monitor_tx = tx.clone();
    let control = monitor::spawn(
        settings.ping_every,
        settings.log_path.clone(),
        move |state| monitor_tx.send(Message::Monitor(state)).is_ok(),
    );
    let mut session = Session::new(firewall, host, wake);
    session.settings = settings;
    session.settings_path = settings_path;
    session.control = Some(control);
    session.adopt_pick();
    let handle = Handle {
        tx,
        servers: session.servers.clone(),
    };
    thread::spawn(move || session.run(&rx));
    handle
}

/// A session with no fetching and no monitor, so UI tests need no network and send no pings. The
/// first run is already done, because every other test starts from Home.
#[cfg(test)]
pub fn spawn_offline(firewall: impl Firewall, host: impl Host) -> Handle {
    offline(firewall, host, true)
}

/// A session that has never been set up, for the first-run tests.
#[cfg(test)]
pub fn spawn_offline_fresh(firewall: impl Firewall, host: impl Host) -> Handle {
    offline(firewall, host, false)
}

#[cfg(test)]
fn offline(firewall: impl Firewall, host: impl Host, setup_done: bool) -> Handle {
    let (tx, rx) = channel();
    let (wake, wake_rx) = channel();
    let mut session = Session::new(firewall, host, wake);
    // Nothing outside the test: no Steam, and nothing opened.
    session.setup_found = |configured| {
        let log = configured.is_some_and(|path| std::path::Path::new(path).is_file());
        (false, log)
    };
    session.open = |_| Ok(());
    session.settings.setup_done = setup_done;
    session.settings.check_updates = false;
    let handle = Handle {
        tx,
        servers: session.servers.clone(),
    };
    thread::spawn(move || {
        let _keep_open = wake_rx;
        session.run(&rx);
    });
    handle
}

struct Report {
    every: Duration,
    next: Instant,
    /// A round is still being gathered, so the next one waits.
    busy: Arc<AtomicBool>,
}

struct Session<F, H> {
    firewall: F,
    host: Arc<Mutex<H>>,
    updates: Arc<dyn Updates>,
    update: Arc<Mutex<State>>,
    pops: Pops,
    /// Whether `pops` has every app's relays. An incomplete list never rewrites a block.
    complete: bool,
    setup_found: fn(Option<&str>) -> (bool, bool),
    open: fn(Target) -> Result<(), String>,
    /// The block couldn't be read, so nothing may be lifted until it has been.
    unread: bool,
    pick: String,
    backup: Option<String>,
    /// A pick and backup waiting for the match to end. Memory only: the active pick lives in WFP.
    pending: Option<(String, Option<String>)>,
    offline: bool,
    error: Option<String>,
    report: Option<Report>,
    wake: Sender<Wake>,
    servers: Arc<Mutex<Vec<ServerName>>>,
    settings: Settings,
    /// `None` keeps settings for this session only.
    settings_path: Option<PathBuf>,
    control: Option<Sender<Control>>,
    monitor: Monitor,
    sent_targets: Option<(String, Vec<Ipv4Addr>)>,
    game_running: fn() -> bool,
}

impl<F: Firewall, H: Host> Session<F, H> {
    /// Recovers the pick from the firewall, so reopening mid-session picks up where it left off.
    fn new(firewall: F, host: H, wake: Sender<Wake>) -> Self {
        let mut session = Self {
            firewall,
            host: Arc::new(Mutex::new(host)),
            updates: Arc::new(update_win::Client),
            update: Arc::default(),
            pops: Pops::new(),
            complete: true,
            setup_found: diag::setup_found,
            open: diag::open,
            unread: true,
            pick: String::new(),
            backup: None,
            pending: None,
            offline: false,
            error: None,
            report: None,
            wake,
            servers: Arc::default(),
            settings: Settings::default(),
            settings_path: None,
            control: None,
            monitor: Monitor::default(),
            sent_targets: None,
            game_running: diag::game_running,
        };
        session.recover();
        session
    }

    fn host(&self) -> std::sync::MutexGuard<'_, H> {
        self.host.lock().unwrap()
    }

    /// Takes the pick from the block in place, if it can be read.
    fn recover(&mut self) {
        match self.firewall.applied() {
            Ok(applied) => {
                let stamp = applied.map_or_else(String::new, |applied| applied.stamp);
                (self.pick, self.backup) = sdr::sites_in_stamp(&stamp);
                self.unread = false;
                self.error = None;
                self.adopt_pick();
            }
            Err(error) => {
                log!("the block couldn't be read: {error}");
                self.error = Some(error);
            }
        }
    }

    /// Someone with a block already on has set the app up, so the first run screen isn't for them.
    fn adopt_pick(&mut self) {
        if !self.pick.is_empty() && !self.settings.setup_done {
            self.settings.setup_done = true;
            if let Err(error) = self.save_settings() {
                log!("{error}");
            }
        }
    }

    fn run(mut self, rx: &Receiver<Message>) {
        log!("start: active {:?}", self.open_sites().join(" + "));
        self.sync_monitor();
        self.host().changed();
        loop {
            let wait = self.report.as_ref().map_or(Duration::MAX, |report| {
                report.next.saturating_duration_since(Instant::now())
            });
            match rx.recv_timeout(wait) {
                Ok(Message::Request {
                    line,
                    silent,
                    reply,
                }) => self.request(&line, silent, &reply),
                Ok(Message::Relays {
                    pops,
                    complete,
                    fresh,
                }) => {
                    self.complete = complete;
                    self.relays(pops);
                    self.offline = !fresh;
                    self.host().changed();
                }
                Ok(Message::Offline) => {
                    self.offline = true;
                    self.host().changed();
                }
                Ok(Message::Monitor(state)) => {
                    if state != self.monitor {
                        self.monitor_changed(state);
                        self.host().changed();
                    }
                }
                #[cfg(test)]
                Ok(Message::Update(state)) => {
                    self.set_update(state);
                    self.host().changed();
                }
                Err(RecvTimeoutError::Timeout) => self.report_tick(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn request(&mut self, line: &str, silent: bool, reply: &Sender<Reply>) {
        if !silent {
            log!("> {line}");
        }
        let step = match command::parse(line) {
            Ok(command) => self.execute(command),
            Err(error) => Step::Done(Err(error)),
        };
        match step {
            Step::Done(result) => {
                if !silent {
                    print(&result);
                    // Even a failure counts: a dropdown may need to snap back to what's really
                    // active.
                    self.host().changed();
                }
                let _ = reply.send(result);
            }
            Step::Slow(job) => {
                let reply = reply.clone();
                thread::spawn(move || {
                    let result = job();
                    if !silent {
                        print(&result);
                    }
                    let _ = reply.send(result);
                });
            }
        }
    }

    fn relays(&mut self, pops: Pops) {
        if pops != self.pops {
            let relays: usize = pops.values().map(|pop| pop.ips.len()).sum();
            log!("relays: {} sites, {relays} addresses", pops.len());
        }
        *self.servers.lock().unwrap() = pops
            .iter()
            .map(|(code, pop)| (code.clone(), pop.desc.clone()))
            .collect();
        self.pops = pops;
        self.offline = false;
        if self.unread {
            self.recover();
        }
        if self.unread {
            // Reconciling with an unknown pick could lift a block that is on.
        } else if self.holding() {
            log!("relay list changed, holding the filter update while a game runs");
        } else if let Err(error) = self.reconcile() {
            // Runs even when nothing changed, which restores filters removed behind our back; an
            // unchanged stamp means no write.
            log!("apply failed: {error}");
        }
        self.sync_monitor();
    }

    /// Whether a background relay update should wait for the game to close. Only the same pick
    /// with new relay data waits. Missing filters are always repaired.
    fn holding(&self) -> bool {
        if !self.settings.hold_in_game {
            return false;
        }
        let open = self.open_sites();
        if open.is_empty() || !open.iter().all(|site| self.pops.contains_key(*site)) {
            return false;
        }
        let Ok(Some(current)) = self.firewall.applied() else {
            return false;
        };
        if sdr::filters_in_stamp(&current.stamp).is_some_and(|wrote| wrote != current.filters) {
            return false;
        }
        current.stamp != sdr::stamp(&open, &sdr::blocklist(&self.pops, &open))
            && sdr::sites_in_stamp(&current.stamp) == (self.pick.clone(), self.backup.clone())
            && (self.game_running)()
    }

    /// Takes the monitor's new state, and applies a waiting pick once the match has ended.
    fn monitor_changed(&mut self, state: Monitor) {
        self.monitor = state;
        if self.in_match().is_none()
            && let Some((server, backup)) = self.pending.take()
        {
            log!("match ended, switching to {server}");
            if let Err(error) = self.apply_pick(server, backup) {
                log!("switch failed: {error}");
            }
        }
    }

    /// The site of the match being played, if the game's log shows one. A hideout lobby isn't a
    /// match, and neither is anything once the game has closed.
    fn in_match(&self) -> Option<&str> {
        monitor::match_site(&self.monitor)
    }

    fn cant_see_matches(&self) -> bool {
        !self.monitor.log_found || self.monitor.game_log == GameLog::Silent
    }

    /// Tells the monitor which relays to ping, when that has changed.
    fn sync_monitor(&mut self) {
        let Some(control) = &self.control else {
            return;
        };
        let ips = self
            .pops
            .get(&self.pick)
            .map_or_else(Vec::new, |pop| pop.ips.iter().copied().collect());
        let targets = (self.pick.clone(), ips);
        if self.sent_targets.as_ref() != Some(&targets) {
            let _ = control.send(Control::Targets {
                pick: targets.0.clone(),
                ips: targets.1.clone(),
            });
            self.sent_targets = Some(targets);
        }
    }

    fn execute(&mut self, command: Command) -> Step {
        Step::Done(match command {
            Command::Help { topic } => command::help(topic.as_deref()).map(Output::Lines),
            Command::ListServers { filter } => Ok(self.list_servers(filter.as_deref())),
            Command::ListRelays { server } => self.list_relays(server.as_deref()),
            Command::ShowStatus => Ok(Output::Status(Box::new(self.status()))),
            Command::SetPick {
                server,
                backup,
                now,
            } => self.set_pick(server, backup, now),
            Command::ClearPick => self.clear_pick(),
            Command::ClearPending => Ok(Output::line(match self.pending.take() {
                Some((server, _)) => format!("{server} won't be picked when the match ends"),
                None => "no pick is waiting".to_string(),
            })),
            Command::ApplyPending => self.apply_pending(),
            Command::RefreshRelays => {
                let _ = self.wake.send(Wake::Now);
                Ok(Output::line("refreshing relays".to_string()))
            }
            Command::ShowRoutes { server } => match self.targets(server.as_deref()) {
                Ok(ips) => return Step::slow(move || Ok(Output::Lines(diag::routes(&ips)))),
                Err(error) => Err(error),
            },
            Command::PingRelays { server } => match self.targets(server.as_deref()) {
                Ok(ips) => return Step::slow(move || Ok(Output::Lines(diag::pings(&ips)))),
                Err(error) => Err(error),
            },
            Command::ShowProcesses => Ok(Output::line(diag::processes())),
            Command::ShowReport => {
                let report = self.gather_report();
                return Step::slow(move || Ok(Output::Lines(report())));
            }
            Command::StartReport { every } => self.start_report(every),
            Command::StopReport => {
                self.stop_report();
                Ok(Output::line("report stopped".to_string()))
            }
            Command::ToggleConsole => {
                if !self.host().toggle_console() {
                    self.stop_report();
                    Ok(Output::Lines(Vec::new()))
                } else if self.settings.report_on_open {
                    self.start_report(None)
                } else {
                    Ok(Output::Lines(Vec::new()))
                }
            }
            Command::ClearScreen => {
                log::clear();
                Ok(Output::Lines(Vec::new()))
            }
            Command::ShowConfig => Ok(Output::Config(self.settings.rows())),
            Command::SetConfig { key, value } => self.set_config(&key, &value),
            Command::ClearConfig { key } => self.clear_config(key.as_deref()),
            Command::AnalyzeLog => return self.analyze_log(),
            Command::ShowGuide => Ok(Output::Guide(guide::sections())),
            Command::ShowSetup => return self.show_setup(),
            Command::ShowAbout => Ok(Output::About(ABOUT)),
            Command::ShowNotices => {
                Ok(Output::Lines(NOTICES.lines().map(str::to_string).collect()))
            }
            Command::CheckUpdate => return self.check_update(),
            Command::ShowUpdate => Ok(Output::Update(self.update_state())),
            Command::InstallUpdate => return self.install_update(),
            Command::Open(target) => {
                (self.open)(target).map(|()| Output::line("opened".to_string()))
            }
            Command::Quit => {
                if self.settings.clear_on_exit
                    && !self.pick.is_empty()
                    && let Err(error) = self.clear_pick()
                {
                    log!("clear on exit failed: {error}");
                }
                self.host().quit();
                Ok(Output::Lines(Vec::new()))
            }
        })
    }

    fn update_state(&self) -> State {
        self.update.lock().unwrap().clone()
    }

    fn set_update(&self, state: State) {
        *self.update.lock().unwrap() = state;
    }

    /// Fetches and checks the signed manifest off the session's thread.
    fn check_update(&mut self) -> Step {
        self.set_update(State::Checking);
        let (updates, state, host) = (self.updates.clone(), self.update.clone(), self.host.clone());
        Step::slow(move || {
            let next = match updates.check() {
                Ok(manifest) => match update::newer(env!("CARGO_PKG_VERSION"), &manifest.version) {
                    Ok(true) => State::Available(manifest),
                    Ok(false) => State::UpToDate,
                    Err(error) => State::Failed(error),
                },
                Err(error) => State::Failed(error),
            };
            let shown = next.clone();
            *state.lock().unwrap() = next;
            host.lock().unwrap().changed();
            Ok(Output::Update(shown))
        })
    }

    /// Downloads and installs the waiting update. Refuses while a match could be cut, because the
    /// app closes to let the new exe start.
    fn install_update(&mut self) -> Step {
        let Some(manifest) = self.update_state().available().cloned() else {
            return Step::Done(Err(
                "no update is ready. Run 'check update' first.".to_string()
            ));
        };
        let reason = if self.in_match().is_some() {
            Some("a match is running, so the update waits until it ends")
        } else if self.pending.is_some() {
            Some("a pick is waiting, so the update waits until it applies")
        } else if self.monitor.game && self.cant_see_matches() {
            Some("the game is running and its log can't be seen, so a match could be cut")
        } else {
            None
        };
        if let Some(reason) = reason {
            return Step::Done(Err(reason.to_string()));
        }
        self.set_update(State::Installing);
        let (updates, state, host) = (self.updates.clone(), self.update.clone(), self.host.clone());
        Step::slow(move || match updates.install(&manifest) {
            Ok(()) => {
                // The new exe is running. Close without the quit command, so clear_on_exit can't
                // lift the block.
                host.lock().unwrap().quit();
                Ok(Output::line(
                    "installing. DayShift Resolver restarts itself.".to_string(),
                ))
            }
            Err(error) => {
                *state.lock().unwrap() = State::Failed(error.clone());
                host.lock().unwrap().changed();
                Err(error)
            }
        })
    }

    fn apply_pending(&mut self) -> Reply {
        let Some((server, backup)) = self.pending.clone() else {
            return Err("no pick is waiting".to_string());
        };
        // It stays waiting if the switch fails.
        let result = self.apply_pick(server.clone(), backup.clone());
        if result.is_err() {
            self.pending = Some((server, backup));
        }
        result
    }

    /// Looking for Steam and the log reads the registry and Steam's files.
    fn show_setup(&self) -> Step {
        // The monitor looks again too, so what it says about the log is as fresh as this.
        self.send_control(Control::Recheck);
        let find = self.setup_found;
        let log_path = self.settings.log_path.clone();
        let mut setup = Setup {
            game: self.monitor.game,
            game_log: self.monitor.game_log,
            exitlag: self.monitor.exitlag,
            done: self.settings.setup_done || !self.pick.is_empty(),
            ..Setup::default()
        };
        Step::slow(move || {
            (setup.steam, setup.log_found) = find(log_path.as_deref());
            Ok(Output::Setup(setup))
        })
    }

    fn set_config(&mut self, key: &str, value: &str) -> Reply {
        if key == "backup" && !value.trim().eq_ignore_ascii_case("none") && !self.pops.is_empty() {
            self.known(&value.trim().to_lowercase())?;
        }
        if key == "log_path" {
            diag::validate_log_path(value)?;
        }
        self.settings.set(key, value)?;
        self.apply_setting(key);
        self.save_settings()?;
        let shown = self.settings.rows().into_iter().find(|row| row.key == key);
        Ok(Output::line(format!(
            "{key} = {}",
            shown.map_or(String::new(), |row| row.value)
        )))
    }

    fn clear_config(&mut self, key: Option<&str>) -> Reply {
        let keys: Vec<&str> = match key {
            Some(key) => vec![key],
            None => settings::names().map(|(name, _)| name).collect(),
        };
        for key in &keys {
            self.settings.reset(key)?;
            self.apply_setting(key);
        }
        self.save_settings()?;
        Ok(Output::line(match key {
            Some(key) => format!("{key} is back to its default"),
            None => "all settings are back to their defaults".to_string(),
        }))
    }

    /// A changed setting takes effect now, except that a default backup waits for the next pick so
    /// that changing it doesn't rewrite filters.
    fn apply_setting(&mut self, key: &str) {
        match key {
            "ping_every" => self.send_control(Control::PingEvery(self.settings.ping_every)),
            "log_path" => self.send_control(Control::LogPath(self.settings.log_path.clone())),
            "refresh_minutes" => {
                let _ = self
                    .wake
                    .send(Wake::Interval(self.settings.refresh_minutes));
            }
            "report_every" => {
                if let Some(report) = &mut self.report {
                    report.every = Duration::from_secs(u64::from(self.settings.report_every));
                }
            }
            _ => {}
        }
    }

    fn send_control(&self, message: Control) {
        if let Some(control) = &self.control {
            let _ = control.send(message);
        }
    }

    fn save_settings(&self) -> Result<(), String> {
        let Some(path) = &self.settings_path else {
            return Ok(());
        };
        settings::save(path, &self.settings)
            .map_err(|error| format!("applied for now, but it couldn't be saved: {error}"))
    }

    /// Reads and reports on the game's log, which can be large.
    fn analyze_log(&self) -> Step {
        let log_path = self.settings.log_path.clone();
        let pick = self.pick.clone();
        let backup = self.backup.clone();
        let exitlag = self.monitor.exitlag;
        let direct = self.monitor.direct.clone();
        Step::slow(move || {
            let (text, mut context) = diag::read_log(log_path.as_deref())?;
            context.pick = pick;
            context.backup = backup;
            context.exitlag = exitlag;
            if let Direct::Ms(ms) = direct {
                context.direct_ms = Some(ms);
            }
            let parsed = analysis::parse(&text);
            Ok(Output::Report {
                findings: analysis::findings(&parsed, &context),
                lines: analysis::report(&parsed, &context),
            })
        })
    }

    fn list_servers(&self, filter: Option<&str>) -> Output {
        let filter = filter.unwrap_or_default().to_lowercase();
        Output::Servers(
            self.pops
                .iter()
                .filter(|(code, pop)| {
                    code.contains(&filter) || pop.desc.to_lowercase().contains(&filter)
                })
                .map(|(code, pop)| Server {
                    code: code.clone(),
                    desc: pop.desc.clone(),
                    relays: pop.ips.len(),
                })
                .collect(),
        )
    }

    fn list_relays(&self, server: Option<&str>) -> Reply {
        if let Some(server) = server {
            self.known(server)?;
        }
        let lines = self
            .pops
            .iter()
            .filter(|(code, _)| server.is_none_or(|server| server == code.as_str()))
            .map(|(code, pop)| {
                let ips: Vec<String> = pop.ips.iter().map(ToString::to_string).collect();
                format!("{code:<6} {}", ips.join(" "))
            })
            .collect();
        Ok(Output::Lines(lines))
    }

    fn status(&self) -> Status {
        let blocks = sdr::blocklist(&self.pops, &self.open_sites());
        let relays = match (self.pops.is_empty(), self.offline) {
            (true, false) => RelayList::Loading,
            (true, true) => RelayList::Offline,
            (false, false) => RelayList::Current,
            (false, true) => RelayList::Stale,
        };
        let view = analysis::game_view(&self.monitor.table, &self.open_sites());
        let pending = self.pending.as_ref().map(|(server, backup)| Pending {
            server: server.clone(),
            desc: self
                .pops
                .get(server)
                .map_or_else(|| server.clone(), |pop| pop.desc.clone()),
            backup: backup.clone(),
        });
        Status {
            pick: self.pick.clone(),
            pick_desc: self.pops.get(&self.pick).map(|pop| pop.desc.clone()),
            backup: self.backup.clone(),
            blocked: blocks.values().map(Vec::len).sum(),
            sites_blocked: blocks.len(),
            relays,
            error: self.error.clone(),
            monitor: self.monitor.clone(),
            hold: monitor::hold(&self.pick, pending.is_some(), view, &self.monitor),
            pending,
            view,
            setup_done: self.settings.setup_done,
            check_updates: self.settings.check_updates,
            update: self.update_state(),
        }
    }

    /// A pick states the whole intent: its backup, or `none` for no backup, or the default backup
    /// if it names neither. A default that can't be used falls back to strict with a note, because
    /// a stale setting must never stop a pick.
    ///
    /// Mid-match, a pick that would close the match's relay site waits for the match to end,
    /// because the block would cut the connection. `now` switches anyway.
    fn set_pick(&mut self, server: String, backup: Option<String>, now: bool) -> Reply {
        self.known(&server)?;
        let backup = match backup.as_deref() {
            Some("none") => None,
            Some(named) => {
                self.known(named)?;
                backup
            }
            None => self.default_backup(&server),
        };
        if !now
            && let Some(site) = self.in_match()
            && site != server
            && backup.as_deref() != Some(site)
        {
            log!("in a match on {site}, so {server} waits for it to end");
            self.pending = Some((server, backup));
            return Ok(Output::Status(Box::new(self.status())));
        }
        if !now && self.monitor.game && self.cant_see_matches() {
            log!(
                "the game isn't writing its log, so a match can't be seen and {server} applies at once"
            );
        }
        self.apply_pick(server, backup)
    }

    /// Makes a resolved pick and backup active.
    fn apply_pick(&mut self, server: String, backup: Option<String>) -> Reply {
        self.pending = None;
        let changed = server != self.pick || backup != self.backup;
        if changed && !self.complete && !matches!(self.firewall.applied(), Ok(None)) {
            return Err("the relay list is still loading, try again in a moment".to_string());
        }
        let previous = (
            self.pick.clone(),
            self.backup.clone(),
            self.monitor.direct.clone(),
        );
        if server != self.pick {
            // A figure for the last pick would be wrong until the monitor measures this one.
            self.monitor.direct = Direct::Waiting;
        }
        self.pick = server;
        self.backup = backup;
        if let Err(error) = self.reconcile() {
            // The filters didn't change, so neither does what status says.
            (self.pick, self.backup, self.monitor.direct) = previous;
            return Err(error);
        }
        self.unread = false;
        self.sync_monitor();
        if changed {
            let _ = self.wake.send(Wake::Soon);
        }
        Ok(Output::Status(Box::new(self.status())))
    }

    fn default_backup(&self, server: &str) -> Option<String> {
        let backup = self.settings.backup.as_ref()?;
        if backup == server {
            log!("default backup {backup} is the pick, so this pick is strict");
            None
        } else if self.pops.contains_key(backup) {
            Some(backup.clone())
        } else {
            log!("default backup {backup} isn't in the relay list, so this pick is strict");
            None
        }
    }

    /// Only opens relays, so it never waits for a match.
    fn clear_pick(&mut self) -> Reply {
        self.pending = None;
        let previous = (
            std::mem::take(&mut self.pick),
            self.backup.take(),
            std::mem::replace(&mut self.monitor.direct, Direct::NoPick),
        );
        if let Err(error) = self.reconcile() {
            (self.pick, self.backup, self.monitor.direct) = previous;
            return Err(error);
        }
        self.unread = false;
        self.sync_monitor();
        Ok(Output::Status(Box::new(self.status())))
    }

    fn open_sites(&self) -> Vec<&str> {
        sdr::open_sites(&self.pick, self.backup.as_deref())
    }

    /// The relays a diagnostic command should look at: the named server's, or the pick's.
    fn targets(&self, server: Option<&str>) -> Result<Vec<Ipv4Addr>, String> {
        let code = match server {
            Some(server) => server,
            None if self.pick.is_empty() => {
                return Err("nothing is picked, so name a server".to_string());
            }
            None => self.pick.as_str(),
        };
        self.known(code)?;
        Ok(self.pops[code].ips.iter().copied().collect())
    }

    fn known(&self, server: &str) -> Result<(), String> {
        if self.pops.contains_key(server) {
            Ok(())
        } else if self.pops.is_empty() {
            Err("relays aren't loaded yet, try again in a moment".to_string())
        } else {
            Err(format!("unknown server '{server}'. Try 'list servers'"))
        }
    }

    /// Makes the firewall match the pick. Filter writes make Windows re-check every live flow, so
    /// this only writes when the stamp differs. Data problems leave the current block in place.
    fn reconcile(&mut self) -> Result<(), String> {
        let result = self.write_block();
        self.error = result.as_ref().err().cloned();
        result
    }

    fn write_block(&self) -> Result<(), String> {
        let open = self.open_sites();
        if open.is_empty() {
            return self.firewall.clear();
        }
        if !open.iter().all(|site| self.pops.contains_key(*site)) {
            if !self.pops.is_empty() {
                log!(
                    "{:?} not all in config; keeping current block",
                    open.join(" + ")
                );
            }
            return Ok(());
        }
        let blocks = sdr::blocklist(&self.pops, &open);
        let stamp = sdr::stamp(&open, &blocks);
        let sites = (self.pick.clone(), self.backup.clone());
        match self.firewall.applied()? {
            Some(current) if current.stamp == stamp && current.filters == blocks.len() => Ok(()),
            // A list that lacks an app's relays could shrink the block, so it waits.
            Some(current) if !self.complete && sdr::sites_in_stamp(&current.stamp) == sites => {
                log!("relay list incomplete; keeping current block");
                Ok(())
            }
            _ => {
                log!("apply: {stamp}, {} site filters", blocks.len());
                self.firewall.apply(&stamp, &blocks)
            }
        }
    }

    fn start_report(&mut self, every: Option<u64>) -> Reply {
        let secs = every.unwrap_or(u64::from(self.settings.report_every));
        if let Err(error) = self.firewall.watch_drops(true) {
            log!("drop watcher: {error}");
        }
        self.report = Some(Report {
            every: Duration::from_secs(secs),
            next: Instant::now(),
            busy: Arc::default(),
        });
        Ok(Output::line(format!("report every {secs} s")))
    }

    fn stop_report(&mut self) {
        self.report = None;
        if let Err(error) = self.firewall.watch_drops(false) {
            log!("drop watcher: {error}");
        }
    }

    /// A report as of now, to be gathered on another thread because it pings the open relays.
    fn gather_report(&self) -> impl FnOnce() -> Vec<String> + Send + 'static {
        let (pops, pick, backup) = (self.pops.clone(), self.pick.clone(), self.backup.clone());
        move || diag::report(&pops, &sdr::open_sites(&pick, backup.as_deref()))
    }

    fn report_tick(&mut self) {
        let gather = self.gather_report();
        if let Some(report) = &mut self.report {
            report.next = Instant::now() + report.every;
            if !report.busy.swap(true, Ordering::AcqRel) {
                let busy = report.busy.clone();
                thread::spawn(move || {
                    gather().into_iter().for_each(log::line);
                    busy.store(false, Ordering::Release);
                });
            }
        }
    }
}

#[cfg(test)]
mod tests;
