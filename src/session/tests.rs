use super::*;
use crate::analysis::RouteState;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Default)]
struct FakeState {
    stamp: Mutex<Option<String>>,
    filters: AtomicUsize,
    unreadable: AtomicBool,
    writes: AtomicUsize,
    fail_apply: AtomicBool,
    watching: AtomicBool,
}

#[derive(Clone, Default)]
struct FakeFirewall(Arc<FakeState>);

impl FakeFirewall {
    fn stamp(&self) -> Option<String> {
        self.0.stamp.lock().unwrap().clone()
    }
}

impl Firewall for FakeFirewall {
    fn applied(&self) -> Result<Option<Applied>, String> {
        if self.0.unreadable.load(Ordering::Relaxed) {
            return Err("unreadable".to_string());
        }
        Ok(self.stamp().map(|stamp| Applied {
            stamp,
            filters: self.0.filters.load(Ordering::Relaxed),
        }))
    }
    fn apply(&self, stamp: &str, blocks: &Blocks) -> Result<(), String> {
        if self.0.fail_apply.load(Ordering::Relaxed) {
            return Err("denied".to_string());
        }
        self.0.filters.store(blocks.len(), Ordering::Relaxed);
        self.0.writes.fetch_add(1, Ordering::Relaxed);
        *self.0.stamp.lock().unwrap() = Some(stamp.to_string());
        Ok(())
    }
    fn clear(&self) -> Result<(), String> {
        if self.0.fail_apply.load(Ordering::Relaxed) {
            return Err("denied".to_string());
        }
        *self.0.stamp.lock().unwrap() = None;
        Ok(())
    }
    fn watch_drops(&self, on: bool) -> Result<(), String> {
        self.0.watching.store(on, Ordering::Relaxed);
        Ok(())
    }
}

#[derive(Clone, Default)]
struct FakeHost {
    visible: Arc<AtomicBool>,
    quit: Arc<AtomicBool>,
}

impl Host for FakeHost {
    fn toggle_console(&self) -> bool {
        !self.visible.fetch_not(Ordering::Relaxed)
    }
    fn quit(&self) {
        self.quit.store(true, Ordering::Relaxed);
    }
    fn changed(&self) {}
}

type TestSession = Session<FakeFirewall, FakeHost>;

fn pops() -> Pops {
    sdr::parse(
        r#"{"pops":{
            "fra":{"desc":"Frankfurt (Germany)","relays":[{"ipv4":"1.1.1.1"},{"ipv4":"1.1.1.2"}]},
            "waw":{"desc":"Warsaw (Poland)","relays":[{"ipv4":"2.2.2.2"}]},
            "jnb":{"desc":"Johannesburg (South Africa)","relays":[{"ipv4":"3.3.3.3"}]}
        }}"#,
    )
    .unwrap()
}

fn session() -> (TestSession, FakeFirewall, FakeHost, Receiver<Wake>) {
    let firewall = FakeFirewall::default();
    let host = FakeHost::default();
    let (wake, wake_rx) = channel();
    let mut session = Session::new(firewall.clone(), host.clone(), wake);
    session.relays(pops());
    (session, firewall, host, wake_rx)
}

/// Runs a command, doing slow work here rather than on another thread.
fn run(session: &mut TestSession, line: &str) -> Reply {
    match session.execute(command::parse(line)?) {
        Step::Done(result) => result,
        Step::Slow(job) => job(),
    }
}

fn writes(firewall: &FakeFirewall) -> usize {
    firewall.0.writes.load(Ordering::Relaxed)
}

#[test]
fn a_pick_applies_once_and_repeats_write_nothing() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    assert_eq!(writes(&firewall), 1);
    assert!(firewall.stamp().unwrap().starts_with("fra "));

    run(&mut session, "set pick fra").unwrap();
    session.relays(pops());
    assert_eq!(writes(&firewall), 1, "same result must not rewrite filters");
}

#[test]
fn changed_relays_rewrite_the_block() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    let mut changed = pops();
    changed.remove("waw");
    session.relays(changed);
    assert_eq!(writes(&firewall), 2);
}

#[test]
fn a_backup_stays_open_and_is_recovered_on_reopen() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra --backup waw").unwrap();
    assert!(firewall.stamp().unwrap().starts_with("fra+waw "));
    let status = session.status();
    assert_eq!(status.backup.as_deref(), Some("waw"));
    assert_eq!((status.blocked, status.sites_blocked), (1, 1));
    assert!(Output::Status(Box::new(status)).render()[0].contains("backup waw, 1 relay blocked"));

    let (wake, _wake_rx) = channel();
    let reopened = Session::new(firewall, FakeHost::default(), wake);
    assert_eq!(reopened.pick, "fra");
    assert_eq!(reopened.backup.as_deref(), Some("waw"));
}

#[test]
fn a_plain_pick_returns_to_strict_blocking() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra --backup waw").unwrap();
    run(&mut session, "set pick fra").unwrap();
    assert_eq!(session.backup, None);
    assert!(firewall.stamp().unwrap().starts_with("fra "));
    assert_eq!(writes(&firewall), 2);
}

#[test]
fn repeating_a_backup_writes_nothing_and_changing_it_does() {
    let (mut session, firewall, _, wake) = session();
    run(&mut session, "set pick fra --backup waw").unwrap();
    assert!(matches!(wake.try_recv(), Ok(Wake::Soon)));
    run(&mut session, "set pick fra --backup waw").unwrap();
    assert_eq!(writes(&firewall), 1);
    assert!(wake.try_recv().is_err());
    run(&mut session, "set pick fra --backup jnb").unwrap();
    assert_eq!(writes(&firewall), 2);
    assert!(matches!(wake.try_recv(), Ok(Wake::Soon)));
}

#[test]
fn an_unknown_backup_errors_and_changes_nothing() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    let before = firewall.stamp();
    let error = run(&mut session, "set pick waw --backup nope").unwrap_err();
    assert!(error.contains("unknown server 'nope'"), "{error}");
    assert_eq!(firewall.stamp(), before);
    assert_eq!(session.pick, "fra");
}

#[test]
fn a_backup_leaving_the_list_keeps_the_block() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra --backup waw").unwrap();
    let before = firewall.stamp();
    let mut without_backup = pops();
    without_backup.remove("waw");
    session.relays(without_backup);
    assert_eq!(firewall.stamp(), before);
    assert_eq!(writes(&firewall), 1);
}

#[test]
fn clear_pick_removes_the_backup_too() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra --backup waw").unwrap();
    run(&mut session, "clear pick").unwrap();
    assert_eq!(firewall.stamp(), None);
    assert_eq!(session.backup, None);
    assert!(session.open_sites().is_empty());
}

#[test]
fn unknown_server_errors_and_changes_nothing() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    let before = firewall.stamp();
    let error = run(&mut session, "set pick nope").unwrap_err();
    assert!(error.contains("unknown server 'nope'"), "{error}");
    assert_eq!(firewall.stamp(), before);
    assert_eq!(session.pick, "fra");
}

#[test]
fn picking_before_relays_load_says_so() {
    let (wake, _wake_rx) = channel();
    let mut session = Session::new(FakeFirewall::default(), FakeHost::default(), wake);
    let error = run(&mut session, "set pick fra").unwrap_err();
    assert!(error.contains("aren't loaded"), "{error}");
}

#[test]
fn clear_pick_removes_the_block() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    run(&mut session, "clear pick").unwrap();
    assert_eq!(firewall.stamp(), None);
    assert_eq!(session.pick, "");
}

#[test]
fn a_failed_fetch_keeps_the_block() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    let before = firewall.stamp();
    // The fetch loop reports failure as Offline, or a list without the pick.
    session.offline = true;
    let mut without_pick = pops();
    without_pick.remove("fra");
    session.relays(without_pick);
    assert_eq!(firewall.stamp(), before);
    assert_eq!(writes(&firewall), 1);
    assert_eq!(session.pick, "fra");
}

#[test]
fn firewall_errors_reach_the_caller_and_the_status() {
    let (mut session, firewall, _, _wake) = session();
    firewall.0.fail_apply.store(true, Ordering::Relaxed);
    assert_eq!(run(&mut session, "set pick fra").unwrap_err(), "denied");
    assert_eq!(session.status().error.as_deref(), Some("denied"));
    firewall.0.fail_apply.store(false, Ordering::Relaxed);
    run(&mut session, "set pick fra").unwrap();
    assert_eq!(session.status().error, None);
}

#[test]
fn reopening_recovers_the_pick_from_the_firewall() {
    let firewall = FakeFirewall::default();
    *firewall.0.stamp.lock().unwrap() = Some("waw 0123".to_string());
    let (wake, _wake_rx) = channel();
    let session = Session::new(firewall, FakeHost::default(), wake);
    assert_eq!(session.pick, "waw");
}

#[test]
fn a_failed_switch_leaves_status_as_it_was() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    firewall.0.fail_apply.store(true, Ordering::Relaxed);
    run(&mut session, "set pick waw").unwrap_err();
    assert_eq!(session.pick, "fra");
    run(&mut session, "clear pick").unwrap_err();
    assert_eq!(session.pick, "fra");
    assert_eq!(session.status().blocked, 2);
}

#[test]
fn removed_filters_are_written_again() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    firewall.0.filters.store(1, Ordering::Relaxed);
    session.relays(pops());
    assert_eq!(writes(&firewall), 2);
}

#[test]
fn an_incomplete_list_never_rewrites_a_block() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    let before = firewall.stamp();
    let mut partial = pops();
    partial.remove("waw");
    session.complete = false;
    session.relays(partial);
    assert_eq!(firewall.stamp(), before);
    let error = run(&mut session, "set pick jnb").unwrap_err();
    assert!(error.contains("still loading"), "{error}");
    assert_eq!(session.pick, "fra");
    run(&mut session, "clear pick").unwrap();
    assert_eq!(firewall.stamp(), None);
    run(&mut session, "set pick jnb").unwrap();
    assert!(
        firewall.stamp().unwrap().starts_with("jnb "),
        "no block to shrink"
    );
}

#[test]
fn a_block_that_cannot_be_read_is_never_lifted() {
    let firewall = FakeFirewall::default();
    *firewall.0.stamp.lock().unwrap() = Some("waw 0123".to_string());
    firewall.0.unreadable.store(true, Ordering::Relaxed);
    let (wake, _wake_rx) = channel();
    let mut session = Session::new(firewall.clone(), FakeHost::default(), wake);
    session.relays(pops());
    assert_eq!(firewall.stamp().as_deref(), Some("waw 0123"));
    assert_eq!(session.status().error.as_deref(), Some("unreadable"));

    firewall.0.unreadable.store(false, Ordering::Relaxed);
    session.relays(pops());
    assert_eq!(session.pick, "waw");
    assert_eq!(session.status().error, None);
}

#[test]
fn status_reports_what_is_blocked() {
    let (mut session, _, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    let status = session.status();
    assert_eq!(status.pick_desc.as_deref(), Some("Frankfurt (Germany)"));
    assert_eq!((status.blocked, status.sites_blocked), (2, 2));
    assert!(Output::Status(Box::new(status)).render()[0].contains("2 relays blocked"));
}

#[test]
fn list_servers_filters_by_code_or_name() {
    let (session, _, _, _wake) = session();
    let codes = |filter| match session.list_servers(filter) {
        Output::Servers(servers) => servers
            .into_iter()
            .map(|server| server.code)
            .collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(codes(None).len(), 3);
    assert_eq!(codes(Some("SOUTH")), ["jnb"]);
    assert_eq!(codes(Some("wa")), ["waw"]);
    assert!(codes(Some("nowhere")).is_empty());
}

#[test]
fn list_relays_can_narrow_to_one_server() {
    let (mut session, _, _, _wake) = session();
    let Output::Lines(all) = run(&mut session, "list relays").unwrap() else {
        panic!();
    };
    assert_eq!(all.len(), 3);
    let Output::Lines(one) = run(&mut session, "list relays fra").unwrap() else {
        panic!();
    };
    assert_eq!(one, ["fra    1.1.1.1 1.1.1.2"]);
    assert!(run(&mut session, "list relays nope").is_err());
}

#[test]
fn diagnostics_need_a_target() {
    let (mut session, _, _, _wake) = session();
    assert!(
        run(&mut session, "show routes")
            .unwrap_err()
            .contains("name a server")
    );
    assert!(
        run(&mut session, "ping relays nope")
            .unwrap_err()
            .contains("unknown")
    );
}

#[test]
fn the_console_toggle_drives_the_report_and_drop_watching() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set config report_on_open on").unwrap();
    run(&mut session, "toggle console").unwrap();
    assert!(session.report.is_some());
    assert!(firewall.0.watching.load(Ordering::Relaxed));
    run(&mut session, "toggle console").unwrap();
    assert!(session.report.is_none());
    assert!(!firewall.0.watching.load(Ordering::Relaxed));
}

#[test]
fn slow_diagnostics_run_off_the_session_thread() {
    let (mut session, _, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    for line in ["show report", "ping relays", "show routes", "analyze log"] {
        let step = session.execute(command::parse(line).unwrap());
        assert!(matches!(step, Step::Slow(_)), "{line}");
    }
    let step = session.execute(command::parse("ping relays nope").unwrap());
    assert!(matches!(step, Step::Done(Err(_))));
}

#[test]
fn report_interval_is_configurable() {
    let (mut session, _, _, _wake) = session();
    let output = run(&mut session, "start report --every 30").unwrap();
    assert_eq!(output, Output::line("report every 30 s".to_string()));
    assert_eq!(
        session.report.as_ref().unwrap().every,
        Duration::from_secs(30)
    );
    run(&mut session, "stop report").unwrap();
    assert!(session.report.is_none());
}

#[test]
fn refresh_and_pick_wake_the_fetch_loop_appropriately() {
    let (mut session, _, _, wake) = session();
    run(&mut session, "refresh relays").unwrap();
    assert!(matches!(wake.try_recv(), Ok(Wake::Now)));
    run(&mut session, "set pick fra").unwrap();
    assert!(matches!(wake.try_recv(), Ok(Wake::Soon)));
    run(&mut session, "set pick fra").unwrap();
    assert!(
        wake.try_recv().is_err(),
        "an unchanged pick needs no refresh"
    );
}

#[test]
fn a_default_backup_applies_to_plain_picks() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set config backup waw").unwrap();
    run(&mut session, "set pick fra").unwrap();
    assert_eq!(session.backup.as_deref(), Some("waw"));
    assert!(firewall.stamp().unwrap().starts_with("fra+waw "));
}

#[test]
fn backup_none_overrides_the_default_for_one_pick() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set config backup waw").unwrap();
    run(&mut session, "set pick fra --backup none").unwrap();
    assert_eq!(session.backup, None);
    assert!(firewall.stamp().unwrap().starts_with("fra "));
}

#[test]
fn a_stale_default_backup_never_stops_a_pick() {
    let (mut session, firewall, _, _wake) = session();
    session.settings.backup = Some("gone".to_string());
    run(&mut session, "set pick fra").unwrap();
    assert_eq!(session.backup, None);
    assert!(firewall.stamp().unwrap().starts_with("fra "));

    session.settings.backup = Some("fra".to_string());
    run(&mut session, "set pick fra").unwrap();
    assert_eq!(session.backup, None, "the pick can't be its own backup");
}

#[test]
fn changing_the_default_backup_writes_no_filters() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    run(&mut session, "set config backup waw").unwrap();
    assert_eq!(writes(&firewall), 1);
    assert_eq!(session.backup, None, "it waits for the next pick");
}

#[test]
fn set_config_validates_and_reports() {
    let (mut session, _, _, _wake) = session();
    let output = run(&mut session, "set config ping_every 30").unwrap();
    assert_eq!(output, Output::line("ping_every = 30".to_string()));
    assert_eq!(session.settings.ping_every, 30);
    assert!(
        run(&mut session, "set config ping_every 999")
            .unwrap_err()
            .contains("0 to 300")
    );
    assert_eq!(session.settings.ping_every, 30);
    assert!(
        run(&mut session, "set config backup nope")
            .unwrap_err()
            .contains("unknown server 'nope'")
    );
    assert_eq!(session.settings.backup, None);
}

#[test]
fn show_config_returns_typed_rows() {
    let (mut session, _, _, _wake) = session();
    let Output::Config(rows) = run(&mut session, "show config").unwrap() else {
        panic!();
    };
    assert!(rows.iter().any(|row| row.key == "hold_in_game"));
    let lines = Output::Config(rows).render();
    assert!(lines.iter().any(|line| line.starts_with("ping_every")));
}

#[test]
fn clear_config_restores_one_or_all() {
    let (mut session, _, _, _wake) = session();
    run(&mut session, "set config ping_every 30").unwrap();
    run(&mut session, "set config report_every 60").unwrap();
    run(&mut session, "clear config ping_every").unwrap();
    assert_eq!(session.settings.ping_every, 5);
    assert_eq!(session.settings.report_every, 60);
    run(&mut session, "clear config").unwrap();
    assert_eq!(session.settings, Settings::default());
}

#[test]
fn settings_changes_reach_what_they_control() {
    let (mut session, _, _, wake) = session();
    let (control, controls) = channel();
    session.control = Some(control);

    run(&mut session, "set config ping_every 30").unwrap();
    assert!(matches!(controls.try_recv(), Ok(Control::PingEvery(30))));

    let log_path = std::env::temp_dir()
        .join("a b")
        .join("console.log")
        .display()
        .to_string();
    run(&mut session, &format!("set config log_path {log_path}")).unwrap();
    assert!(matches!(
        controls.try_recv(),
        Ok(Control::LogPath(Some(path))) if path == log_path
    ));

    run(&mut session, "set config refresh_minutes 0").unwrap();
    assert!(matches!(wake.try_recv(), Ok(Wake::Interval(0))));

    run(&mut session, "set config report_every 42").unwrap();
    run(&mut session, "start report").unwrap();
    assert_eq!(
        session.report.as_ref().unwrap().every,
        Duration::from_secs(42)
    );
    run(&mut session, "set config report_every 7").unwrap();
    assert_eq!(
        session.report.as_ref().unwrap().every,
        Duration::from_secs(7)
    );
}

#[test]
fn the_monitor_follows_the_pick_and_only_hears_changes() {
    let (mut session, _, _, _wake) = session();
    let (control, controls) = channel();
    session.control = Some(control);
    run(&mut session, "set pick fra").unwrap();
    let Ok(Control::Targets { pick, ips }) = controls.try_recv() else {
        panic!("the monitor should hear the pick");
    };
    assert_eq!(pick, "fra");
    assert_eq!(ips.len(), 2);
    run(&mut session, "set pick fra").unwrap();
    session.relays(pops());
    assert!(controls.try_recv().is_err(), "nothing changed");
    run(&mut session, "clear pick").unwrap();
    let Ok(Control::Targets { pick, ips }) = controls.try_recv() else {
        panic!("the monitor should hear the clear");
    };
    assert!(pick.is_empty() && ips.is_empty());
}

#[test]
fn the_console_opens_without_starting_the_report() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "toggle console").unwrap();
    assert!(session.report.is_none());
    assert!(!firewall.0.watching.load(Ordering::Relaxed));
}

fn changed_relays() -> Pops {
    let mut changed = pops();
    changed.remove("waw");
    changed
}

#[test]
fn hold_in_game_delays_a_background_rewrite_until_the_game_closes() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set config hold_in_game on").unwrap();
    run(&mut session, "set pick fra").unwrap();
    session.game_running = || true;
    session.relays(changed_relays());
    assert_eq!(writes(&firewall), 1, "held while the game runs");
    session.game_running = || false;
    session.relays(changed_relays());
    assert_eq!(writes(&firewall), 2, "applied once it's closed");
}

#[test]
fn hold_in_game_never_delays_a_pick() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set config hold_in_game on").unwrap();
    session.game_running = || true;
    run(&mut session, "set pick fra").unwrap();
    run(&mut session, "set pick waw").unwrap();
    assert_eq!(writes(&firewall), 2);
    run(&mut session, "clear pick").unwrap();
    assert_eq!(firewall.stamp(), None);
}

#[test]
fn hold_in_game_still_repairs_missing_filters() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set config hold_in_game on").unwrap();
    run(&mut session, "set pick fra").unwrap();
    session.game_running = || true;
    firewall.clear().unwrap();
    session.relays(pops());
    assert!(firewall.stamp().is_some(), "the block must come back");
}

#[test]
fn hold_in_game_off_ignores_the_game() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    session.game_running = || true;
    session.relays(changed_relays());
    assert_eq!(writes(&firewall), 2);
}

#[test]
fn quit_can_clear_the_block_first() {
    let (mut session, firewall, host, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    run(&mut session, "set config clear_on_exit on").unwrap();
    run(&mut session, "quit").unwrap();
    assert_eq!(firewall.stamp(), None);
    assert!(host.quit.load(Ordering::Relaxed));
}

#[test]
fn quit_leaves_the_block_by_default() {
    let (mut session, firewall, host, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    run(&mut session, "quit").unwrap();
    assert!(firewall.stamp().is_some());
    assert!(host.quit.load(Ordering::Relaxed));
}

#[test]
fn analyze_log_reports_on_the_configured_file() {
    let (mut session, _, _, _wake) = session();
    let path = std::env::temp_dir().join(format!("dl-conn-rs-log-{}.log", std::process::id()));
    std::fs::write(
        &path,
        "11/05 18:46:43 [SteamNetSockets] [#1 SDR server vport 0] Selecting fra#1 (1.1.1.1:1) as primary.  (Ping = 40 = 39+1+0 (front+interior+remote).  Rank=1 Score=1)\n",
    )
    .unwrap();
    session.settings.log_path = Some(path.display().to_string());
    session.pick = "fra".to_string();
    let Output::Report { findings, lines } = run(&mut session, "analyze log").unwrap() else {
        panic!();
    };
    std::fs::remove_file(&path).unwrap();
    let expected = "Primary relay fra#1 is on your pick";
    assert!(
        findings
            .iter()
            .any(|finding| finding.text.contains(expected))
    );
    assert!(lines.join("\n").contains(expected));
}

#[test]
fn analyze_log_explains_a_missing_file() {
    let (mut session, _, _, _wake) = session();
    let missing = std::env::temp_dir().join("dayshift-no-such-console.log");
    session.settings.log_path = Some(missing.display().to_string());
    let error = run(&mut session, "analyze log").unwrap_err();
    assert!(error.contains(&missing.display().to_string()), "{error}");
}

#[test]
fn the_guide_is_a_command() {
    let (mut session, _, _, _wake) = session();
    let output = run(&mut session, "show guide").unwrap();
    assert!(output.render().join("\n").contains("CUSTOM GAME"));
    let Output::Guide(sections) = output else {
        panic!();
    };
    assert!(sections.iter().any(|section| section.title == "KEYS"));
}

fn status_after(session: &mut TestSession, message_fresh: bool) -> RelayList {
    session.offline = !message_fresh;
    session.status().relays
}

#[test]
fn status_says_how_good_the_relay_list_is() {
    let (wake, _wake_rx) = channel();
    let mut session = Session::new(FakeFirewall::default(), FakeHost::default(), wake);
    assert_eq!(status_after(&mut session, true), RelayList::Loading);
    assert_eq!(status_after(&mut session, false), RelayList::Offline);
    session.relays(pops());
    assert_eq!(status_after(&mut session, true), RelayList::Current);
    assert_eq!(status_after(&mut session, false), RelayList::Stale);
}

#[test]
fn apply_pending_switches_mid_match() {
    let (mut session, firewall, _, _wake) = session();
    assert!(run(&mut session, "apply pending").is_err());
    run(&mut session, "set pick fra").unwrap();
    session.monitor_changed(playing(RouteState::InMatch, "fra", true));
    run(&mut session, "set pick waw").unwrap();
    assert!(firewall.stamp().unwrap().starts_with("fra "));
    run(&mut session, "apply pending").unwrap();
    assert!(firewall.stamp().unwrap().starts_with("waw "));
    assert_eq!(session.pending, None);
}

#[test]
fn a_pick_that_fails_to_apply_stays_waiting() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    session.monitor_changed(playing(RouteState::InMatch, "fra", true));
    run(&mut session, "set pick waw").unwrap();
    firewall.0.fail_apply.store(true, Ordering::Relaxed);
    assert_eq!(run(&mut session, "apply pending").unwrap_err(), "denied");
    assert_eq!(session.status().pending.unwrap().server, "waw");
}

#[test]
fn show_setup_says_what_match_detection_has() {
    let (mut session, _, _, _wake) = session();
    session.setup_found = |_| (true, false);
    let Output::Setup(setup) = run(&mut session, "show setup").unwrap() else {
        panic!();
    };
    assert!(setup.steam && !setup.log_found && !setup.game && !setup.done);
    let text = Output::Setup(setup).render().join("\n");
    assert!(text.contains("-condebug -lognetapi"), "{text}");
    assert!(text.contains("game log: not found"), "{text}");
    run(&mut session, "set config setup_done on").unwrap();
    let Output::Setup(setup) = run(&mut session, "show setup").unwrap() else {
        panic!();
    };
    assert!(setup.done);
}

#[test]
fn a_block_already_on_counts_as_set_up() {
    let firewall = FakeFirewall::default();
    *firewall.0.stamp.lock().unwrap() = Some("waw 0123".to_string());
    let (wake, _wake_rx) = channel();
    let session = Session::new(firewall, FakeHost::default(), wake);
    assert!(session.settings.setup_done);
}

#[test]
fn putting_every_setting_back_keeps_setup_done() {
    let (mut session, _, _, _wake) = session();
    run(&mut session, "set config setup_done on").unwrap();
    run(&mut session, "clear config").unwrap();
    assert!(session.settings.setup_done);
}

#[test]
fn about_and_notices_are_built_in() {
    let (mut session, _, _, _wake) = session();
    let about = run(&mut session, "show about").unwrap().render().join("\n");
    assert!(about.contains(env!("CARGO_PKG_VERSION")), "{about}");
    assert!(about.contains("MIT License"), "{about}");
    let notices = run(&mut session, "show notices")
        .unwrap()
        .render()
        .join("\n");
    assert!(notices.contains("windows-sys"), "{notices}");
}

#[test]
fn open_goes_only_to_its_own_targets() {
    let (mut session, _, _, _wake) = session();
    session.open = |target| match target {
        Target::Wiki => Err("no browser".to_string()),
        _ => Ok(()),
    };
    run(&mut session, "open folder data").unwrap();
    assert_eq!(
        run(&mut session, "open link wiki").unwrap_err(),
        "no browser"
    );
}

#[test]
fn changing_the_pick_drops_the_old_direct_figure() {
    let (mut session, _, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    session.monitor.direct = Direct::Ms(40);
    run(&mut session, "set pick fra").unwrap();
    assert_eq!(
        session.monitor.direct,
        Direct::Ms(40),
        "same pick, still true"
    );
    run(&mut session, "set pick waw").unwrap();
    assert_eq!(session.monitor.direct, Direct::Waiting);
    session.monitor.direct = Direct::Ms(40);
    run(&mut session, "clear pick").unwrap();
    assert_eq!(session.monitor.direct, Direct::NoPick);
}

#[test]
fn status_carries_the_counters() {
    let (mut session, _, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    session.monitor.direct = Direct::Ms(40);
    let status = session.status();
    assert_eq!(status.monitor.direct, Direct::Ms(40));
    let lines = Output::Status(Box::new(status)).render();
    assert!(lines.iter().any(|line| line.starts_with("Direct: 40 ms")));
    assert!(lines.iter().any(|line| line.starts_with("Game:")));
}

/// What the monitor reports while the game's log shows a connection on `site`.
fn playing(state: RouteState, site: &str, game: bool) -> Monitor {
    Monitor {
        game,
        game_log: if game {
            GameLog::Writing
        } else {
            GameLog::NoGame
        },
        log_found: true,
        route: Some(analysis::Route {
            site: site.to_string(),
            ms: 120,
            at: "18:46".to_string(),
            state,
        }),
        ..Monitor::default()
    }
}

#[test]
fn a_pick_that_would_cut_the_match_waits_for_it_to_end() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    session.monitor_changed(playing(RouteState::InMatch, "fra", true));
    let Output::Status(status) = run(&mut session, "set pick waw").unwrap() else {
        panic!();
    };
    assert_eq!(writes(&firewall), 1, "the match's relays stay open");
    assert_eq!(session.pick, "fra");
    assert_eq!(status.pending.as_ref().unwrap().server, "waw");
    assert_eq!(status.pending.as_ref().unwrap().desc, "Warsaw (Poland)");
    assert_eq!(status.hold, Hold::Pending);
    assert_eq!(status.hold_chip().unwrap().value, "waw after match");

    session.monitor_changed(playing(RouteState::InMatch, "fra", true));
    assert_eq!(writes(&firewall), 1, "still in the match");
    session.monitor_changed(playing(RouteState::LastMatch, "fra", true));
    assert_eq!(session.pick, "waw");
    assert_eq!(session.pending, None);
    assert!(firewall.stamp().unwrap().starts_with("waw "));
}

#[test]
fn a_pick_that_keeps_the_match_open_applies_at_once() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    session.monitor_changed(playing(RouteState::InMatch, "fra", true));
    run(&mut session, "set pick waw --backup fra").unwrap();
    assert!(firewall.stamp().unwrap().starts_with("waw+fra "));
    assert_eq!(session.pending, None);
}

#[test]
fn now_switches_mid_match() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    session.monitor_changed(playing(RouteState::InMatch, "fra", true));
    run(&mut session, "set pick waw --now").unwrap();
    assert!(firewall.stamp().unwrap().starts_with("waw "));
}

#[test]
fn clearing_never_waits_and_drops_a_waiting_pick() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    session.monitor_changed(playing(RouteState::InMatch, "fra", true));
    run(&mut session, "set pick waw").unwrap();
    run(&mut session, "clear pick").unwrap();
    assert_eq!(firewall.stamp(), None);
    assert_eq!(session.pending, None);
}

#[test]
fn clear_pending_keeps_the_current_pick() {
    let (mut session, firewall, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    session.monitor_changed(playing(RouteState::InMatch, "fra", true));
    run(&mut session, "set pick waw").unwrap();
    let output = run(&mut session, "clear pending").unwrap();
    assert!(output.render()[0].contains("waw won't be picked"));
    session.monitor_changed(playing(RouteState::LastMatch, "fra", true));
    assert_eq!(session.pick, "fra");
    assert_eq!(writes(&firewall), 1);
    let output = run(&mut session, "clear pending").unwrap();
    assert_eq!(output.render(), ["no pick is waiting"]);
}

#[test]
fn picking_the_current_server_again_drops_a_waiting_pick() {
    let (mut session, _, _, _wake) = session();
    run(&mut session, "set pick fra").unwrap();
    session.monitor_changed(playing(RouteState::InMatch, "fra", true));
    run(&mut session, "set pick waw").unwrap();
    run(&mut session, "set pick fra").unwrap();
    assert_eq!(session.pending, None);
}

#[test]
fn only_a_live_match_makes_a_pick_wait() {
    for monitor in [
        playing(RouteState::InLobby, "fra", true),
        playing(RouteState::LastMatch, "fra", true),
        playing(RouteState::InMatch, "fra", false),
        Monitor {
            game_log: GameLog::Silent,
            ..playing(RouteState::InMatch, "fra", true)
        },
        Monitor::default(),
    ] {
        let (mut session, firewall, _, _wake) = session();
        run(&mut session, "set pick fra").unwrap();
        session.monitor_changed(monitor.clone());
        run(&mut session, "set pick waw").unwrap();
        assert!(
            firewall.stamp().unwrap().starts_with("waw "),
            "{monitor:?} should switch at once"
        );
    }
}

#[test]
fn status_says_when_the_game_needs_to_measure_again() {
    let (mut session, _, _, _wake) = session();
    run(&mut session, "set pick waw").unwrap();
    let mut monitor = playing(RouteState::Measured, "fra", true);
    monitor.table = vec![
        analysis::PingEntry {
            site: "fra".to_string(),
            direct: Some(40),
            via: None,
            penalty: 0,
        },
        analysis::PingEntry {
            site: "waw".to_string(),
            direct: None,
            via: Some(60),
            penalty: 0,
        },
    ];
    session.monitor_changed(monitor.clone());
    let status = session.status();
    assert_eq!(status.view, GameView::Stale);
    assert_eq!(status.hold_chip().unwrap().value, "Restart game");
    assert!(
        Output::Status(Box::new(status))
            .render()
            .iter()
            .any(|line| line.starts_with("Connection Hold: Restart game."))
    );

    run(&mut session, "set pick fra").unwrap();
    let status = session.status();
    assert_eq!(status.view, GameView::Ready { ms: 40 });
    assert_eq!(status.hold_chip().unwrap().value, "Ready");
}

#[test]
fn quit_asks_the_host_to_close() {
    let (mut session, _, host, _wake) = session();
    run(&mut session, "quit").unwrap();
    assert!(host.quit.load(Ordering::Relaxed));
}

#[test]
fn completion_servers_follow_the_relay_list() {
    let (session, _, _, _wake) = session();
    let servers = session.servers.lock().unwrap();
    assert_eq!(servers.len(), 3);
    assert!(servers.contains(&("fra".to_string(), "Frankfurt (Germany)".to_string())));
}

#[derive(Clone, Default)]
struct FakeUpdates {
    next: Arc<Mutex<Option<update::Manifest>>>,
    installs: Arc<AtomicUsize>,
}

impl Updates for FakeUpdates {
    fn check(&self) -> Result<update::Manifest, String> {
        self.next
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "no update".to_string())
    }
    fn install(&self, _manifest: &update::Manifest) -> Result<(), String> {
        self.installs.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

fn update_session() -> (TestSession, FakeUpdates, FakeHost) {
    let (mut session, _firewall, host, _wake) = session();
    let updates = FakeUpdates::default();
    *updates.next.lock().unwrap() = Some(update::Manifest {
        product: update::PRODUCT.to_string(),
        version: "9.9.9".to_string(),
        size: 10,
        sha256: "0".repeat(64),
    });
    session.updates = Arc::new(updates.clone());
    (session, updates, host)
}

#[test]
fn an_update_check_reports_a_newer_version_and_installs_it() {
    let (mut session, updates, host) = update_session();
    run(&mut session, "check update").unwrap();
    assert_eq!(session.update_state().available_version(), Some("9.9.9"));
    assert!(session.status().update.available_version() == Some("9.9.9"));

    run(&mut session, "install update").unwrap();
    assert_eq!(updates.installs.load(Ordering::Relaxed), 1);
    assert!(
        host.quit.load(Ordering::Relaxed),
        "the old app closes itself"
    );
}

#[test]
fn an_update_waits_for_a_pending_pick_and_does_nothing() {
    let (mut session, updates, host) = update_session();
    run(&mut session, "check update").unwrap();
    session.pending = Some(("fra".to_string(), None));
    let error = run(&mut session, "install update").unwrap_err();
    assert!(error.contains("pick is waiting"));
    assert_eq!(updates.installs.load(Ordering::Relaxed), 0);
    assert!(!host.quit.load(Ordering::Relaxed));
}

#[test]
fn installing_with_nothing_found_says_so() {
    let (mut session, _updates, host) = update_session();
    let error = run(&mut session, "install update").unwrap_err();
    assert!(error.contains("check update"));
    assert!(!host.quit.load(Ordering::Relaxed));
}

#[test]
fn a_network_log_path_is_refused() {
    let (mut session, _firewall, _host, _wake) = session();
    let error = run(
        &mut session,
        r"set config log_path \\server\share\console.log",
    )
    .unwrap_err();
    assert!(error.contains("local") || error.contains("UNC"), "{error}");
}

#[test]
fn a_local_log_path_is_accepted() {
    let (mut session, _firewall, _host, _wake) = session();
    let path = std::env::temp_dir().join("dayshift-session-test.log");
    run(
        &mut session,
        &format!("set config log_path {}", path.display()),
    )
    .unwrap();
}
