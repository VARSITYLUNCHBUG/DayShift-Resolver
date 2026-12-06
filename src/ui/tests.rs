//! Drives the real UI code in-process with a fake firewall and no network. No real window, mouse or
//! focus is involved, so nothing on the PC can disturb these.

use super::app::{App, Page};
use super::theme;
use crate::sdr::{self, Blocks, Pops};
use crate::session::{self, Firewall};
use crate::wfp::Applied;
use eframe::egui::{self, Key, Theme};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RELAYS: &str = r#"{"pops":{
    "ams":{"desc":"Amsterdam (Netherlands)","relays":[{"ipv4":"1.1.1.1"}]},
    "fra":{"desc":"Frankfurt (Germany)","relays":[{"ipv4":"2.2.2.2"}]},
    "dfra":{"desc":"Datapacket Frankfurt (Germany)","relays":[{"ipv4":"2.2.2.3"}]},
    "jnb":{"desc":"Johannesburg (South Africa)","relays":[{"ipv4":"3.3.3.3"}]},
    "sgp":{"desc":"Singapore","relays":[{"ipv4":"4.4.4.4"}]},
    "iad":{"desc":"Sterling (Virginia)","relays":[{"ipv4":"5.5.5.5"}]}
}}"#;
const NO_BLOCK: &str = "No block - all servers";

#[derive(Clone, Default)]
struct FakeFirewall(Arc<Mutex<Option<String>>>);

impl FakeFirewall {
    fn stamp(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
}

impl Firewall for FakeFirewall {
    fn applied(&self) -> Result<Option<Applied>, String> {
        Ok(self.stamp().map(|stamp| Applied { stamp, filters: 0 }))
    }
    fn apply(&self, stamp: &str, _blocks: &Blocks) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(stamp.to_string());
        Ok(())
    }
    fn clear(&self) -> Result<(), String> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
    fn watch_drops(&self, _on: bool) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Clone, Default)]
struct BrokenFirewall;

impl Firewall for BrokenFirewall {
    fn applied(&self) -> Result<Option<Applied>, String> {
        Err("access denied".to_string())
    }
    fn apply(&self, _stamp: &str, _blocks: &Blocks) -> Result<(), String> {
        Err("access denied".to_string())
    }
    fn clear(&self) -> Result<(), String> {
        Err("access denied".to_string())
    }
    fn watch_drops(&self, _on: bool) -> Result<(), String> {
        Ok(())
    }
}

fn harness(firewall: FakeFirewall) -> Harness<'static, App> {
    harness_with(firewall, false)
}

/// `fresh` starts the first run what it is on a new PC.
fn harness_with(firewall: FakeFirewall, fresh: bool) -> Harness<'static, App> {
    harness_generic(
        firewall,
        fresh,
        Some(sdr::parse(RELAYS).unwrap()),
        egui::vec2(760.0, 760.0),
    )
}

fn harness_generic<F: Firewall + 'static>(
    firewall: F,
    fresh: bool,
    relays: Option<Pops>,
    size: egui::Vec2,
) -> Harness<'static, App> {
    let ctx = egui::Context::default();
    let app = App::start(ctx, |host| {
        if fresh {
            session::spawn_offline_fresh(firewall, host)
        } else {
            session::spawn_offline(firewall, host)
        }
    });
    if let Some(relays) = relays {
        app.session().inject_relays(relays);
    }
    let mut harness = Harness::builder()
        .with_size(size)
        .with_context_setup(theme::install)
        .build_ui_state(|ui, app: &mut App| app.show(ui), app);
    wait(&mut harness, |app| app.is_loaded());
    harness
}

/// Sets the theme through the session, as the settings form would, and waits for it.
fn set_theme(harness: &mut Harness<'static, App>, theme_name: &str) {
    let _ = harness
        .state()
        .session()
        .run(&format!("set config theme {theme_name}"));
    wait(harness, |app| {
        app.data().is_some_and(|data| {
            data.config
                .iter()
                .any(|row| row.key == "theme" && row.value == theme_name)
        })
    });
}

/// The same as `harness_generic`, with the renderer the screenshot test needs.
fn wgpu_harness<F: Firewall + 'static>(
    firewall: F,
    fresh: bool,
    relays: Option<Pops>,
    size: egui::Vec2,
) -> Harness<'static, App> {
    let ctx = egui::Context::default();
    let app = App::start(ctx, |host| {
        if fresh {
            session::spawn_offline_fresh(firewall, host)
        } else {
            session::spawn_offline(firewall, host)
        }
    });
    if let Some(relays) = relays {
        app.session().inject_relays(relays);
    }
    let mut harness = Harness::builder()
        .with_size(size)
        .with_context_setup(theme::install)
        .wgpu()
        .build_ui_state(|ui, app: &mut App| app.show(ui), app);
    wait(&mut harness, |app| app.is_loaded());
    harness
}

/// Steps the UI until background work finishes.
fn wait(harness: &mut Harness<'static, App>, done: impl Fn(&App) -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done(harness.state()) {
        assert!(Instant::now() < until, "timed out waiting for the UI");
        harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    harness.step();
    harness.step();
}

fn press(harness: &mut Harness<'static, App>, key: Key) {
    harness.key_press(key);
    harness.step();
    harness.step();
}

fn pick(app: &App) -> String {
    app.data()
        .map_or_else(String::new, |data| data.status.pick.clone())
}

/// Clicks the box and types into it.
fn search(harness: &mut Harness<'static, App>, text: &str) {
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Open the server list")
        .click();
    harness.step();
    harness.step();
    harness.step();
    harness.event(egui::Event::Text(text.to_string()));
    harness.step();
    harness.step();
}

#[test]
fn an_idle_window_stops_repainting_on_every_page() {
    let mut harness = harness(FakeFirewall::default());
    harness.run();
    harness.key_press(Key::F1);
    wait(&mut harness, |app| app.guide_ready());
    harness.run();
    harness.key_press(Key::F2);
    harness.run();
    harness.key_press(Key::F3);
    wait(&mut harness, |app| app.report_ready());
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    harness.event(egui::Event::Text("`".to_string()));
    wait(&mut harness, |app| app.console_open());
    harness.run();
}

#[test]
fn the_first_run_is_three_skippable_steps() {
    let mut harness = harness_with(FakeFirewall::default(), true);
    assert_eq!(harness.state().page(), Page::Welcome);
    harness.get_by_label("Set up in three short steps");
    harness.get_by_label("Check for updates at launch");
    harness.get_by_label("Next").click();
    harness.run();
    harness.get_by_label("Steam launch options");
    harness.get_by_label("Copy launch options");
    harness.get_by_label("Check again");
    harness.get_by_label("Next").click();
    harness.run();
    search(&mut harness, "sgp");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "sgp");
    harness.get_by_label("Finish").click();
    wait(&mut harness, |app| {
        app.page() == Page::Home && app.data().is_some_and(|data| data.status.setup_done)
    });
    assert!(harness.state().welcome_step() == 2);
}

#[test]
fn skipping_the_first_run_never_asks_again() {
    let mut harness = harness_with(FakeFirewall::default(), true);
    harness.get_by_label("Skip setup").click();
    wait(&mut harness, |app| app.page() == Page::Home);
    assert!(
        harness
            .state()
            .data()
            .is_some_and(|data| data.status.setup_done)
    );
}

#[test]
fn the_dropdown_opens_with_sections_and_no_block_first() {
    let mut harness = harness(FakeFirewall::default());
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Open the server list")
        .click();
    harness.step();
    harness.step();
    harness.get_by_label(NO_BLOCK);
    harness.get_by_label("Africa");
    harness.get_by_label("Europe");
    harness.get_by_label("Johannesburg (South Africa) - jnb");
}

#[test]
fn typing_filters_the_list() {
    let mut harness = harness(FakeFirewall::default());
    search(&mut harness, "frank");
    harness.get_by_label("Frankfurt (Germany) - fra");
    harness.get_by_label("Europe");
    assert!(harness.query_by_label("Singapore - sgp").is_none());
    assert!(harness.query_by_label("Africa").is_none());
    assert!(harness.query_by_label(NO_BLOCK).is_none());
}

#[test]
fn a_search_can_match_a_region_or_a_code() {
    let mut harness = harness(FakeFirewall::default());
    search(&mut harness, "africa");
    harness.get_by_label("Johannesburg (South Africa) - jnb");
    assert!(harness.query_by_label("Singapore - sgp").is_none());
}

#[test]
fn a_search_with_no_match_says_so_and_enter_does_nothing() {
    let mut harness = harness(FakeFirewall::default());
    search(&mut harness, "zzzz");
    harness.get_by_label("No matching servers");
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::Escape);
    harness.step();
    assert_eq!(pick(harness.state()), "");
}

#[test]
fn enter_picks_the_first_match_and_blocks_for_real() {
    let firewall = FakeFirewall::default();
    let mut harness = harness(firewall.clone());
    search(&mut harness, "sterl");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "iad");
    assert!(firewall.stamp().unwrap().starts_with("iad "));
    assert!(
        harness.query_by_label("Singapore - sgp").is_none(),
        "list closed"
    );
}

#[test]
fn escape_cancels_a_search_without_changing_the_pick() {
    let firewall = FakeFirewall::default();
    let mut harness = harness(firewall.clone());
    search(&mut harness, "sterl");
    press(&mut harness, Key::Escape);
    harness.step();
    assert!(
        harness
            .query_by_label("Sterling (Virginia) - iad")
            .is_none()
    );
    assert_eq!(pick(harness.state()), "");
    assert_eq!(firewall.stamp(), None);
}

#[test]
fn arrow_keys_skip_headers() {
    let mut harness = harness(FakeFirewall::default());
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Open the server list")
        .click();
    harness.step();
    harness.step();
    // From No block, down lands on the first real site under Africa, not on the header.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "jnb");
}

#[test]
fn clicking_a_header_picks_nothing_and_clicking_a_server_does() {
    let firewall = FakeFirewall::default();
    let mut harness = harness(firewall.clone());
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Open the server list")
        .click();
    harness.step();
    harness.step();
    harness.get_by_label("Africa").click();
    harness.step();
    harness.step();
    assert_eq!(firewall.stamp(), None);
    harness.get_by_label("Singapore - sgp").click();
    harness.step();
    wait(&mut harness, |app| pick(app) == "sgp");
    assert!(firewall.stamp().unwrap().starts_with("sgp "));
}

#[test]
fn choosing_the_current_pick_issues_nothing() {
    let firewall = FakeFirewall::default();
    let mut harness = harness(firewall.clone());
    search(&mut harness, "sgp");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "sgp");
    let stamp = firewall.stamp();
    search(&mut harness, "sgp");
    press(&mut harness, Key::Enter);
    harness.step();
    assert_eq!(firewall.stamp(), stamp);
}

#[test]
fn no_block_clears_a_pick() {
    let firewall = FakeFirewall::default();
    let mut harness = harness(firewall.clone());
    search(&mut harness, "sgp");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "sgp");
    search(&mut harness, "no block");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app).is_empty());
    assert_eq!(firewall.stamp(), None);
}

#[test]
fn the_clear_block_button_removes_the_pick() {
    let firewall = FakeFirewall::default();
    let mut harness = harness(firewall.clone());
    search(&mut harness, "sgp");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "sgp");
    harness.get_by_label("Clear block").click();
    wait(&mut harness, |app| pick(app).is_empty());
    assert_eq!(firewall.stamp(), None);
}

#[test]
fn f_keys_switch_pages_and_esc_returns_home() {
    let mut harness = harness(FakeFirewall::default());
    assert_eq!(harness.state().page(), Page::Home);
    press(&mut harness, Key::F1);
    assert_eq!(harness.state().page(), Page::Help);
    press(&mut harness, Key::F2);
    assert_eq!(harness.state().page(), Page::Settings);
    press(&mut harness, Key::F3);
    assert_eq!(harness.state().page(), Page::Advanced);
    press(&mut harness, Key::Escape);
    assert_eq!(harness.state().page(), Page::Home);
}

#[test]
fn backtick_opens_and_closes_the_console() {
    let mut harness = harness(FakeFirewall::default());
    harness.event(egui::Event::Text("`".to_string()));
    wait(&mut harness, |app| app.console_open());
    assert_eq!(harness.state().page(), Page::Advanced);
    harness.event(egui::Event::Text("`".to_string()));
    wait(&mut harness, |app| !app.console_open());
    assert_eq!(harness.state().page(), Page::Advanced);
}

#[test]
fn the_console_runs_a_typed_command() {
    let firewall = FakeFirewall::default();
    let mut harness = harness(firewall.clone());
    harness.event(egui::Event::Text("`".to_string()));
    wait(&mut harness, |app| app.console_open());
    harness.step();
    harness.step();
    harness.event(egui::Event::Text("set pick fra".to_string()));
    harness.step();
    harness.step();
    harness.key_press(Key::Enter);
    wait(&mut harness, |app| pick(app) == "fra");
    assert!(firewall.stamp().unwrap().starts_with("fra "));
}

#[test]
fn esc_in_the_console_clears_a_typed_line_first() {
    let mut harness = harness(FakeFirewall::default());
    harness.event(egui::Event::Text("`".to_string()));
    wait(&mut harness, |app| app.console_open());
    harness.step();
    harness.step();
    harness.event(egui::Event::Text("set".to_string()));
    harness.step();
    harness.step();
    press(&mut harness, Key::Escape);
    assert_eq!(harness.state().page(), Page::Advanced);
    assert!(harness.state().console_open());
    press(&mut harness, Key::Escape);
    wait(&mut harness, |app| {
        app.page() == Page::Home && !app.console_open()
    });
}

fn open_console(harness: &mut Harness<'static, App>) {
    harness.event(egui::Event::Text("`".to_string()));
    wait(harness, |app| app.console_open());
    harness.step();
    harness.step();
}

fn prompt_text(harness: &Harness<'static, App>) -> String {
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "resolver>")
        .value()
        .unwrap_or_default()
}

#[test]
fn tab_and_history_work_in_the_console() {
    let mut harness = harness(FakeFirewall::default());
    open_console(&mut harness);
    harness.event(egui::Event::Text("list se".to_string()));
    harness.step();
    harness.step();
    press(&mut harness, Key::Tab);
    harness.step();
    assert_eq!(prompt_text(&harness), "list servers ");
    press(&mut harness, Key::Enter);
    harness.step();
    assert_eq!(prompt_text(&harness), "");
    press(&mut harness, Key::ArrowUp);
    harness.step();
    assert_eq!(prompt_text(&harness), "list servers");
    assert!(harness.state().console_open(), "keys stay in the prompt");
}

#[test]
fn a_question_mark_never_types() {
    let mut harness = harness(FakeFirewall::default());
    open_console(&mut harness);
    harness.event(egui::Event::Text("set pick".to_string()));
    harness.step();
    harness.step();
    harness.event(egui::Event::Text("?".to_string()));
    harness.step();
    harness.step();
    harness.step();
    // What it explains is tested in command.rs. The log is shared between tests, so it can't be read here.
    assert_eq!(prompt_text(&harness), "set pick");
}

#[test]
fn text_set_from_outside_opens_the_search() {
    let firewall = FakeFirewall::default();
    let mut harness = harness(firewall.clone());
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Server")
        .set_text_value_accesskit("sterl");
    harness.step();
    harness.step();
    harness.step();
    harness.get_by_label("Sterling (Virginia) - iad");
    assert!(harness.query_by_label("Singapore - sgp").is_none());
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "iad");
    assert!(firewall.stamp().unwrap().starts_with("iad "));
}

#[test]
fn leaving_the_console_by_f_key_stops_its_report() {
    let mut harness = harness(FakeFirewall::default());
    harness.event(egui::Event::Text("`".to_string()));
    wait(&mut harness, |app| app.console_open());
    press(&mut harness, Key::F1);
    wait(&mut harness, |app| {
        app.page() == Page::Help && !app.console_open()
    });
    harness.event(egui::Event::Text("`".to_string()));
    wait(&mut harness, |app| app.console_open());
}

#[test]
fn help_shows_the_guide() {
    let mut harness = harness(FakeFirewall::default());
    press(&mut harness, Key::F1);
    let until = Instant::now() + Duration::from_secs(5);
    while harness
        .query_by_label_contains("STEP 3: TEST IN A CUSTOM GAME")
        .is_none()
    {
        assert!(Instant::now() < until);
        harness.step();
    }
}

#[test]
fn the_report_explains_a_missing_log() {
    let folder = data_folder("report");
    let mut harness = harness(FakeFirewall::default());
    let missing = folder.join("nothing.log").display().to_string();
    let reply = harness
        .state()
        .session()
        .query(&format!("set config log_path {missing}"))
        .recv()
        .unwrap();
    assert!(reply.is_ok());
    press(&mut harness, Key::F3);
    wait(&mut harness, |app| app.report_text().contains("No log at"));
    assert!(harness.state().report_text().contains("nothing.log"));
}

/// Replaces the text in a labelled box through the real form, as typing would.
fn type_into(harness: &mut Harness<'static, App>, label: &str, text: &str) {
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, label)
        .focus();
    harness.step();
    harness.step();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.event(egui::Event::Text(text.to_string()));
    harness.step();
    harness.step();
    harness.key_press(Key::Enter);
    harness.step();
    harness.step();
}

fn setting(app: &App, key: &str) -> String {
    app.data()
        .and_then(|data| data.config.iter().find(|row| row.key == key))
        .map_or_else(String::new, |row| row.value.clone())
}

#[test]
fn settings_save_good_values_and_explain_bad_ones() {
    let mut harness = harness(FakeFirewall::default());
    press(&mut harness, Key::F3);
    wait(&mut harness, |app| app.is_loaded());
    harness.step();
    let label = "Direct ping interval (seconds)";
    type_into(&mut harness, label, "30");
    wait(&mut harness, |app| setting(app, "ping_every") == "30");
    let until = Instant::now() + Duration::from_secs(5);
    while harness
        .query_by_label_contains("Saved: ping_every = 30")
        .is_none()
    {
        assert!(Instant::now() < until);
        harness.step();
    }

    type_into(&mut harness, label, "999");
    let until = Instant::now() + Duration::from_secs(5);
    while harness
        .query_by_label_contains("Not changed: ping_every must be 0 to 300")
        .is_none()
    {
        assert!(Instant::now() < until);
        harness.step();
    }
    assert_eq!(setting(harness.state(), "ping_every"), "30");
    harness.step();
    let field = harness.get_by_role_and_label(egui::accesskit::Role::TextInput, label);
    assert_eq!(field.value().as_deref(), Some("30"), "the box goes back");
}

#[test]
fn the_settings_form_shows_the_plain_groups() {
    let mut harness = harness(FakeFirewall::default());
    press(&mut harness, Key::F2);
    harness.step();
    harness.get_by_label("Playing");
    harness.get_by_label("App");
    for title in [
        "Remove the block when I close",
        "Theme",
        "Check for updates",
    ] {
        assert!(
            harness.query_all_by_label(title).next().is_some(),
            "{title}"
        );
    }
    assert!(harness.query_all_by_label("About").next().is_some());
    for hidden in [
        "Default backup server",
        "Hold updates while a game runs",
        "Direct ping interval (seconds)",
    ] {
        assert!(
            harness.query_all_by_label(hidden).next().is_none(),
            "{hidden} should wait behind Advanced"
        );
    }
}

#[test]
fn advanced_shows_the_technical_settings() {
    let mut harness = harness(FakeFirewall::default());
    press(&mut harness, Key::F3);
    harness.step();
    harness.step();
    for title in [
        "Default backup server",
        "Hold updates while a game runs",
        "Direct ping interval (seconds)",
        "Relay refresh (minutes)",
        "Report interval (seconds)",
        "Start the report with the console",
        "Game log path",
    ] {
        assert!(
            harness.query_all_by_label(title).next().is_some(),
            "{title}"
        );
    }
}

#[test]
fn the_theme_setting_changes_the_window() {
    let mut harness = harness(FakeFirewall::default());
    let ctx_dark = |harness: &Harness<'static, App>| harness.ctx.theme() == Theme::Dark;
    harness.state().session().run("set config theme light");
    wait(&mut harness, |app| {
        app.data().is_some_and(|data| {
            data.config
                .iter()
                .any(|row| row.key == "theme" && row.value == "light")
        })
    });
    harness.step();
    assert!(!ctx_dark(&harness));
    harness.state().session().run("set config theme dark");
    wait(&mut harness, |app| {
        app.data().is_some_and(|data| {
            data.config
                .iter()
                .any(|row| row.key == "theme" && row.value == "dark")
        })
    });
    harness.step();
    assert!(ctx_dark(&harness));
}

#[test]
fn it_works_with_no_exitlag_no_steam_and_no_log() {
    let mut harness = harness(FakeFirewall::default());
    assert!(
        harness.query_by_label("Direct").is_none(),
        "Home leaves the numbers to Advanced"
    );
    press(&mut harness, Key::F3);
    wait(&mut harness, |app| app.is_loaded());
    harness.step();
    harness.get_by_label("Direct");
    harness.get_by_label("Game");
    harness.get_by_label("Connection Hold");
    harness.get_by_label("Block");
    assert_eq!(harness.query_all_by_label("No log").count(), 2);
    assert!(harness.query_by_label_contains("ExitLag").is_none());
    press(&mut harness, Key::Escape);
    search(&mut harness, "sgp");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "sgp");
    press(&mut harness, Key::F1);
    let until = Instant::now() + Duration::from_secs(5);
    while harness.query_by_label_contains("STEP 1").is_none() {
        assert!(Instant::now() < until);
        harness.step();
    }
}

fn data_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("dl-conn-rs-ui-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Saves a picture of every screen and state in both modes, for looking at by eye. It needs a GPU or
/// the Windows software renderer, so it only runs when asked for.
#[test]
#[ignore = "writes screenshots; set DL_CONN_RS_SHOTS to a folder and run by hand"]
fn screenshots() {
    let folder = PathBuf::from(std::env::var_os("DL_CONN_RS_SHOTS").expect("DL_CONN_RS_SHOTS"));
    std::fs::create_dir_all(&folder).unwrap();
    for theme_name in ["light", "dark"] {
        let mut harness = wgpu_harness(
            FakeFirewall::default(),
            false,
            Some(sdr::parse(RELAYS).unwrap()),
            egui::vec2(760.0, 760.0),
        );
        set_theme(&mut harness, theme_name);
        let shot = |harness: &mut Harness<'static, App>, name: &str| {
            for _ in 0..4 {
                harness.step();
                std::thread::sleep(Duration::from_millis(60));
            }
            let image = harness.render().unwrap();
            image
                .save(folder.join(format!("{theme_name}-{name}.png")))
                .unwrap();
        };
        shot(&mut harness, "home");
        search(&mut harness, "");
        shot(&mut harness, "list");
        harness.event(egui::Event::Text("frank".to_string()));
        harness.step();
        shot(&mut harness, "search");
        press(&mut harness, Key::Enter);
        wait(&mut harness, |app| !pick(app).is_empty());
        shot(&mut harness, "picked");

        let site = pick(harness.state());
        let mut ready = game_state(
            Some((crate::analysis::RouteState::Measured, &site)),
            &format!("{site}=121"),
        );
        ready.exitlag = true;
        ready.direct = crate::monitor::Direct::Ms(351);
        harness.state().session().inject_monitor(ready);
        wait(&mut harness, |app| hold(app).as_deref() == Some("Ready"));
        shot(&mut harness, "ready");

        harness
            .state()
            .session()
            .inject_monitor(game_state(None, &format!("sgp=119,{site}=")));
        wait(&mut harness, |app| {
            hold(app).as_deref() == Some("Restart game")
        });
        shot(&mut harness, "restart");

        harness.state().session().inject_monitor(game_state(
            Some((crate::analysis::RouteState::InMatch, &site)),
            &format!("{site}=121"),
        ));
        wait(&mut harness, |app| hold(app).as_deref() == Some("In match"));
        shot(&mut harness, "in-match");

        search(&mut harness, "jnb");
        press(&mut harness, Key::Enter);
        wait(&mut harness, |app| {
            hold(app).as_deref() == Some("jnb after match")
        });
        shot(&mut harness, "pending");
        let _ = harness.state().session().run("clear pending");
        wait(&mut harness, |app| {
            app.data().is_some_and(|data| data.status.pending.is_none())
        });

        harness
            .state()
            .session()
            .inject_update(crate::update::State::Available(crate::update::Manifest {
                product: crate::update::PRODUCT.to_string(),
                version: "1.0.1".to_string(),
                size: 8_000_000,
                sha256: "0".repeat(64),
            }));
        wait(&mut harness, |app| {
            app.data()
                .is_some_and(|data| data.status.update.available_version() == Some("1.0.1"))
        });
        shot(&mut harness, "update");

        let mut without_pick = sdr::parse(RELAYS).unwrap();
        without_pick.remove(&site);
        harness.state().session().inject_relays(without_pick);
        wait(&mut harness, |app| {
            app.data()
                .is_some_and(|data| data.status.pick_desc.is_none())
        });
        shot(&mut harness, "pick-gone");

        press(&mut harness, Key::F1);
        std::thread::sleep(Duration::from_millis(100));
        shot(&mut harness, "help");
        press(&mut harness, Key::F2);
        shot(&mut harness, "settings");
        press(&mut harness, Key::F3);
        std::thread::sleep(Duration::from_millis(300));
        shot(&mut harness, "advanced");
        press(&mut harness, Key::Escape);
        harness.event(egui::Event::Text("`".to_string()));
        wait(&mut harness, |app| app.console_open());
        harness.event(egui::Event::Text("help".to_string()));
        harness.step();
        harness.key_press(Key::Enter);
        std::thread::sleep(Duration::from_millis(200));
        shot(&mut harness, "console");

        // The first run, which a profile that has been used doesn't show.
        let mut fresh = wgpu_harness(
            FakeFirewall::default(),
            true,
            Some(sdr::parse(RELAYS).unwrap()),
            egui::vec2(760.0, 760.0),
        );
        set_theme(&mut fresh, theme_name);
        shot(&mut fresh, "welcome-one");
        fresh.get_by_label("Next").click();
        fresh.run();
        shot(&mut fresh, "welcome-two");
        fresh.get_by_label("Next").click();
        fresh.run();
        shot(&mut fresh, "welcome-three");

        // Steam unreachable.
        let mut offline = wgpu_harness(
            FakeFirewall::default(),
            false,
            None,
            egui::vec2(760.0, 760.0),
        );
        offline.state().session().inject_offline();
        wait(&mut offline, |app| {
            app.data()
                .is_some_and(|data| data.status.relays == crate::session::RelayList::Offline)
        });
        set_theme(&mut offline, theme_name);
        shot(&mut offline, "offline");

        // A firewall that can't be read.
        let mut error = wgpu_harness(
            BrokenFirewall,
            false,
            Some(sdr::parse(RELAYS).unwrap()),
            egui::vec2(760.0, 760.0),
        );
        wait(&mut error, |app| {
            app.data().is_some_and(|data| data.status.error.is_some())
        });
        set_theme(&mut error, theme_name);
        shot(&mut error, "error");

        // The smallest allowed window, with a pick.
        let mut narrow = wgpu_harness(
            FakeFirewall::default(),
            false,
            Some(sdr::parse(RELAYS).unwrap()),
            egui::vec2(600.0, 540.0),
        );
        set_theme(&mut narrow, theme_name);
        search(&mut narrow, "sgp");
        press(&mut narrow, Key::Enter);
        wait(&mut narrow, |app| pick(app) == "sgp");
        shot(&mut narrow, "narrow");
    }
}

/// What the monitor reports while the game runs, with its log showing `route` and `table`.
fn game_state(
    route: Option<(crate::analysis::RouteState, &str)>,
    table: &str,
) -> crate::monitor::Monitor {
    let table = table
        .split(',')
        .filter_map(|entry| {
            let (site, ms) = entry.split_once('=')?;
            Some(crate::analysis::PingEntry {
                site: site.to_string(),
                direct: ms.parse().ok(),
                via: None,
                penalty: 0,
            })
        })
        .collect();
    crate::monitor::Monitor {
        game: true,
        game_log: crate::monitor::GameLog::Writing,
        log_found: true,
        route: route.map(|(state, site)| crate::analysis::Route {
            site: site.to_string(),
            ms: 120,
            at: "18:46".to_string(),
            state,
        }),
        table,
        ..crate::monitor::Monitor::default()
    }
}

/// The Connection Hold row's value.
fn hold(app: &App) -> Option<String> {
    let data = app.data()?;
    let chip = data
        .view
        .chips
        .iter()
        .find(|chip| chip.name == crate::monitor::HOLD)?;
    Some(chip.value.clone())
}

#[test]
fn home_shows_direct_and_the_games_ping_once_picked() {
    let mut harness = harness(FakeFirewall::default());
    assert!(harness.query_by_label("Direct").is_none());
    search(&mut harness, "sgp");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "sgp");
    let mut monitor = game_state(
        Some((crate::analysis::RouteState::Measured, "sgp")),
        "sgp=121",
    );
    monitor.direct = crate::monitor::Direct::Ms(180);
    harness.state().session().inject_monitor(monitor);
    wait(&mut harness, |app| hold(app).as_deref() == Some("Ready"));
    harness.get_by_label("Direct");
    harness.get_by_label("180 ms");
    harness.get_by_label("Game");
    harness.get_by_label("120 ms");
    assert!(
        harness
            .query_by_label_contains("not your game ping")
            .is_some()
    );
    assert!(
        harness
            .query_by_label_contains("from the game's log")
            .is_some()
    );
}

#[test]
fn home_leaves_the_game_ping_out_when_there_is_no_log() {
    let mut harness = harness(FakeFirewall::default());
    search(&mut harness, "sgp");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "sgp");
    harness.get_by_label("Direct");
    assert!(harness.query_by_label("Game").is_none());
}

#[test]
fn the_header_says_when_the_game_measured_before_the_pick() {
    let mut harness = harness(FakeFirewall::default());
    search(&mut harness, "jnb");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "jnb");
    harness
        .state()
        .session()
        .inject_monitor(game_state(None, "sgp=119,jnb="));
    wait(&mut harness, |app| {
        hold(app).as_deref() == Some("Restart game")
    });
    press(&mut harness, Key::F3);
    harness.step();
    harness.step();
    let restart = harness
        .query_all_by_label("Restart game")
        .next()
        .expect("the hold row on Advanced");
    restart.hover();
    for _ in 0..20 {
        harness.step();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(
        harness
            .query_all_by_label_contains("only measures when it starts")
            .next()
            .is_some(),
        "the value explains itself on hover"
    );

    harness
        .state()
        .session()
        .inject_monitor(game_state(None, "jnb=4,sgp="));
    wait(&mut harness, |app| hold(app).as_deref() == Some("Ready"));
}

#[test]
fn a_pick_mid_match_waits_and_can_be_switched_or_cancelled() {
    let firewall = FakeFirewall::default();
    let mut harness = harness(firewall.clone());
    search(&mut harness, "sgp");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "sgp");
    let session = harness.state().session().clone();
    session.inject_monitor(game_state(
        Some((crate::analysis::RouteState::InMatch, "sgp")),
        "sgp=119",
    ));
    wait(&mut harness, |app| hold(app).as_deref() == Some("In match"));
    search(&mut harness, "jnb");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| {
        hold(app).as_deref() == Some("jnb after match")
    });
    assert_eq!(pick(harness.state()), "sgp", "the match isn't cut");
    assert!(firewall.stamp().unwrap().starts_with("sgp "));
    assert!(
        harness
            .query_by_label_contains("starts after this match")
            .is_some()
    );

    session.inject_monitor(game_state(
        Some((crate::analysis::RouteState::LastMatch, "sgp")),
        "sgp=119",
    ));
    wait(&mut harness, |app| pick(app) == "jnb");
    assert!(firewall.stamp().unwrap().starts_with("jnb "));
}

#[test]
fn a_pending_pick_can_be_cancelled_from_home() {
    let firewall = FakeFirewall::default();
    let mut harness = harness(firewall.clone());
    search(&mut harness, "sgp");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| pick(app) == "sgp");
    let session = harness.state().session().clone();
    session.inject_monitor(game_state(
        Some((crate::analysis::RouteState::InMatch, "sgp")),
        "sgp=119",
    ));
    wait(&mut harness, |app| hold(app).as_deref() == Some("In match"));
    search(&mut harness, "jnb");
    press(&mut harness, Key::Enter);
    wait(&mut harness, |app| {
        hold(app).as_deref() == Some("jnb after match")
    });
    harness.get_by_label("Cancel switch").click();
    wait(&mut harness, |app| {
        app.data().is_some_and(|data| data.status.pending.is_none())
    });
    assert_eq!(pick(harness.state()), "sgp");
}
