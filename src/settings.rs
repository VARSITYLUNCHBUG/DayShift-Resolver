//! User settings: what each one means, validation, and the file they're kept in.
//!
//! Only settings that change real behaviour belong here. The active pick is not one of them: it
//! lives in WFP. Everything except `load` and `save` is pure.

use crate::diag;
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

/// How a setting's value is edited.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Number,
    Toggle,
    Server,
    Path,
    Theme,
}

/// Which screen lists a setting. Technical settings stay behind Advanced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Playing,
    App,
    Advanced,
}

/// Everything about one setting. Adding one means a field, its default and a row here.
struct Key {
    name: &'static str,
    title: &'static str,
    kind: Kind,
    group: Group,
    allowed: &'static str,
    about: &'static str,
    /// The current value, in the form `set` accepts.
    get: fn(&Settings) -> String,
    /// Validates and stores a trimmed value. On error nothing changes.
    set: fn(&mut Settings, &str) -> Result<(), String>,
    /// Kept by the app for itself: saved, but not listed or put back with the rest.
    hidden: bool,
}

const KEYS: &[Key] = &[
    Key {
        name: "backup",
        title: "Default backup server",
        kind: Kind::Server,
        group: Group::Advanced,
        allowed: "none or a server code",
        about: "Keeps a second server open from the next pick on, so the game can have a failover \
                relay. none means one relay with no failover.",
        get: |settings| or_word(settings.backup.as_ref(), "none"),
        set: |settings, value| {
            let code = value.to_lowercase();
            if code.is_empty() || code.contains(char::is_whitespace) {
                return Err(format!("backup must be none or a server, not '{value}'"));
            }
            settings.backup = (code != "none").then_some(code);
            Ok(())
        },
        hidden: false,
    },
    Key {
        name: "hold_in_game",
        title: "Hold updates while a game runs",
        kind: Kind::Toggle,
        group: Group::Advanced,
        allowed: "on or off",
        about: "Delays background filter rewrites while a game runs, because each one makes \
                Windows re-check live connections. New relays stay unblocked until the game closes.",
        get: |settings| on_off(settings.hold_in_game),
        set: |settings, value| {
            settings.hold_in_game = toggle("hold_in_game", value)?;
            Ok(())
        },
        hidden: false,
    },
    Key {
        name: "clear_on_exit",
        title: "Remove the block when I close",
        kind: Kind::Toggle,
        group: Group::Playing,
        allowed: "on or off",
        about: "Removes the block when DayShift Resolver closes. Off leaves it on until the PC \
                restarts or the next pick.",
        get: |settings| on_off(settings.clear_on_exit),
        set: |settings, value| {
            settings.clear_on_exit = toggle("clear_on_exit", value)?;
            Ok(())
        },
        hidden: false,
    },
    Key {
        name: "theme",
        title: "Theme",
        kind: Kind::Theme,
        group: Group::App,
        allowed: "dark, light or system",
        about: "Dark is warm ink on near-black, Light is ink on cream, and System follows Windows.",
        get: |settings| settings.theme.clone(),
        set: |settings, value| {
            let theme = value.to_lowercase();
            if !["system", "light", "dark"].contains(&theme.as_str()) {
                return Err(format!(
                    "theme must be dark, light or system, not '{value}'"
                ));
            }
            settings.theme = theme;
            Ok(())
        },
        hidden: false,
    },
    Key {
        name: "check_updates",
        title: "Check for updates",
        kind: Kind::Toggle,
        group: Group::App,
        allowed: "on or off",
        about: "Looks for a newer DayShift Resolver once at launch. Nothing downloads until you \
                choose to install it.",
        get: |settings| on_off(settings.check_updates),
        set: |settings, value| {
            settings.check_updates = toggle("check_updates", value)?;
            Ok(())
        },
        hidden: false,
    },
    Key {
        name: "ping_every",
        title: "Direct ping interval (seconds)",
        kind: Kind::Number,
        group: Group::Advanced,
        allowed: "0 to 300",
        about: "How often DayShift Resolver pings the pick for the Direct counter. 0 stops all ping \
                traffic.",
        get: |settings| settings.ping_every.to_string(),
        set: |settings, value| {
            settings.ping_every = number("ping_every", value, "0 to 300", |n| n <= 300)?;
            Ok(())
        },
        hidden: false,
    },
    Key {
        name: "refresh_minutes",
        title: "Relay refresh (minutes)",
        kind: Kind::Number,
        group: Group::Advanced,
        allowed: "0, or 5 to 1440",
        about: "How often the relay list is fetched from Steam. 0 is manual, which also stops \
                DayShift Resolver repairing removed filters on its own.",
        get: |settings| settings.refresh_minutes.to_string(),
        set: |settings, value| {
            settings.refresh_minutes = number("refresh_minutes", value, "0, or 5 to 1440", |n| {
                n == 0 || (5..=1440).contains(&n)
            })?;
            Ok(())
        },
        hidden: false,
    },
    Key {
        name: "report_every",
        title: "Report interval (seconds)",
        kind: Kind::Number,
        group: Group::Advanced,
        allowed: "1 to 3600",
        about: "How often the console report repeats while it's running.",
        get: |settings| settings.report_every.to_string(),
        set: |settings, value| {
            settings.report_every = number("report_every", value, "1 to 3600", |n| {
                (1..=3600).contains(&n)
            })?;
            Ok(())
        },
        hidden: false,
    },
    Key {
        name: "report_on_open",
        title: "Start the report with the console",
        kind: Kind::Toggle,
        group: Group::Advanced,
        allowed: "on or off",
        about: "Starts the report and the blocked traffic watcher when the console opens. Off \
                keeps the console quiet until you run start report.",
        get: |settings| on_off(settings.report_on_open),
        set: |settings, value| {
            settings.report_on_open = toggle("report_on_open", value)?;
            Ok(())
        },
        hidden: false,
    },
    Key {
        name: "log_path",
        title: "Game log path",
        kind: Kind::Path,
        group: Group::Advanced,
        allowed: "auto or a file path",
        about: "The console.log for the report and the route counter. auto finds Deadlock's log. \
                Set a path to read another game's log.",
        get: |settings| or_word(settings.log_path.as_ref(), "auto"),
        set: |settings, value| {
            let path = value.trim_matches('"');
            if path.is_empty() {
                return Err("log_path must be auto or a file path".to_string());
            }
            settings.log_path = (!path.eq_ignore_ascii_case("auto")).then(|| path.to_string());
            Ok(())
        },
        hidden: false,
    },
    Key {
        name: "setup_done",
        title: "First run finished",
        kind: Kind::Toggle,
        group: Group::App,
        allowed: "on or off",
        about: "Whether the first run screen has been finished or skipped.",
        get: |settings| on_off(settings.setup_done),
        set: |settings, value| {
            settings.setup_done = toggle("setup_done", value)?;
            Ok(())
        },
        hidden: true,
    },
];

/// One setting, as a UI or the console shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: &'static str,
    pub title: &'static str,
    pub kind: Kind,
    pub group: Group,
    pub value: String,
    pub allowed: &'static str,
    pub about: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// `None` means strict blocking: one relay and no failover.
    pub backup: Option<String>,
    pub ping_every: u32,
    pub refresh_minutes: u32,
    pub hold_in_game: bool,
    pub report_every: u32,
    pub report_on_open: bool,
    pub clear_on_exit: bool,
    /// `None` finds Deadlock's log automatically.
    pub log_path: Option<String>,
    pub theme: String,
    /// Whether the first run screen has been finished or skipped.
    pub setup_done: bool,
    /// Whether to look for a newer version once at launch.
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            backup: None,
            ping_every: 5,
            refresh_minutes: 5,
            hold_in_game: false,
            report_every: 5,
            report_on_open: false,
            clear_on_exit: false,
            log_path: None,
            theme: "system".to_string(),
            setup_done: false,
            check_updates: true,
        }
    }
}

fn on_off(value: bool) -> String {
    if value { "on" } else { "off" }.to_string()
}

fn or_word(value: Option<&String>, word: &str) -> String {
    value.cloned().unwrap_or_else(|| word.to_string())
}

fn toggle(key: &str, value: &str) -> Result<bool, String> {
    match value.to_lowercase().as_str() {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("{key} must be on or off, not '{value}'")),
    }
}

fn number(
    key: &str,
    value: &str,
    allowed: &str,
    valid: impl Fn(u32) -> bool,
) -> Result<u32, String> {
    value
        .parse()
        .ok()
        .filter(|number| valid(*number))
        .ok_or_else(|| format!("{key} must be {allowed}, not '{value}'"))
}

impl Settings {
    /// Validates and stores one value. On error nothing changes. Whether a backup names a real
    /// server depends on the relay list, so the session checks that.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        (find(key).ok_or_else(|| unknown(key))?.set)(self, value.trim())
    }

    /// Puts one setting back to its default.
    pub fn reset(&mut self, key: &str) -> Result<(), String> {
        let default = (find(key).ok_or_else(|| unknown(key))?.get)(&Self::default());
        self.set(key, &default)
    }

    pub fn rows(&self) -> Vec<Row> {
        KEYS.iter()
            .filter(|key| !key.hidden)
            .map(|key| Row {
                key: key.name,
                title: key.title,
                kind: key.kind,
                group: key.group,
                value: (key.get)(self),
                allowed: key.allowed,
                about: key.about,
            })
            .collect()
    }

    /// Reads settings text. A bad line keeps that setting's default and adds a note, so a damaged
    /// file can't stop the app or change a block.
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut settings = Self::default();
        let mut notes = Vec::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                notes.push(format!("settings: ignored '{line}'"));
                continue;
            };
            if let Err(error) = settings.set(key.trim(), value) {
                notes.push(format!("settings: {error}, using the default"));
            }
        }
        (settings, notes)
    }

    pub fn to_text(&self) -> String {
        let mut text =
            String::from("; DayShift Resolver settings. Change these in the app with F2.\r\n");
        for key in KEYS {
            let _ = write!(text, "{}={}\r\n", key.name, (key.get)(self));
        }
        text
    }
}

fn unknown(key: &str) -> String {
    format!("unknown setting '{key}'. Try 'show config'")
}

fn find(key: &str) -> Option<&'static Key> {
    KEYS.iter().find(|known| known.name == key)
}

pub fn is_key(key: &str) -> bool {
    find(key).is_some()
}

/// The settings a user can see: names and titles.
pub fn names() -> impl Iterator<Item = (&'static str, &'static str)> {
    KEYS.iter()
        .filter(|key| !key.hidden)
        .map(|key| (key.name, key.title))
}

/// How a setting's value is edited, if the key exists.
pub fn kind(key: &str) -> Option<Kind> {
    find(key).map(|known| known.kind)
}

/// Where settings are kept. `None` if Windows doesn't say, and then they last only this session.
pub fn default_path() -> Option<PathBuf> {
    diag::data_dir().map(|folder| folder.join("settings.ini"))
}

/// A missing file is normal and gives the defaults.
pub fn load(path: &Path) -> (Settings, Vec<String>) {
    if let Err(error) = diag::local_path(path) {
        return (
            Settings::default(),
            vec![format!("settings: can't read the file: {error}")],
        );
    }
    match fs::read_to_string(path) {
        Ok(text) => Settings::parse(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            (Settings::default(), Vec::new())
        }
        Err(error) => (
            Settings::default(),
            vec![format!(
                "settings: can't read the file, using defaults: {error}"
            )],
        ),
    }
}

/// Writes through a temporary file, so a crash can't leave half a settings file behind. Both paths
/// are checked for links first: this process runs as administrator, so following one could write
/// somewhere the user didn't choose.
pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    let path = diag::local_path(path)?;
    let temporary = path.with_extension("ini.tmp");
    let temporary = diag::local_path(&temporary)?;
    let write = || -> std::io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&temporary)?;
        if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "the settings file is a link",
            ));
        }
        file.write_all(settings.to_text().as_bytes())?;
        fs::rename(&temporary, &path)
    };
    write().map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(key: &str, value: &str) -> Result<Settings, String> {
        let mut settings = Settings::default();
        settings.set(key, value).map(|()| settings)
    }

    #[test]
    fn defaults_match_what_the_app_did_before_settings_existed() {
        let settings = Settings::default();
        assert_eq!(settings.backup, None);
        assert_eq!(settings.refresh_minutes, 5);
        assert_eq!(settings.report_every, 5);
        assert!(!settings.report_on_open);
        assert!(!settings.clear_on_exit);
        assert!(!settings.hold_in_game);
        assert!(!settings.setup_done);
        assert!(settings.check_updates);
    }

    #[test]
    fn settings_are_split_between_the_two_screens() {
        let rows = Settings::default().rows();
        let of = |group| -> Vec<&str> {
            rows.iter()
                .filter(|row| row.group == group)
                .map(|row| row.key)
                .collect()
        };
        assert_eq!(of(Group::Playing), ["clear_on_exit"]);
        assert_eq!(of(Group::App), ["theme", "check_updates"]);
        assert_eq!(
            of(Group::Advanced),
            [
                "backup",
                "hold_in_game",
                "ping_every",
                "refresh_minutes",
                "report_every",
                "report_on_open",
                "log_path"
            ]
        );
    }

    #[test]
    fn accepts_values_at_the_edges_of_each_range() {
        assert_eq!(set("ping_every", "0").unwrap().ping_every, 0);
        assert_eq!(set("ping_every", "300").unwrap().ping_every, 300);
        assert_eq!(set("refresh_minutes", "0").unwrap().refresh_minutes, 0);
        assert_eq!(set("refresh_minutes", "5").unwrap().refresh_minutes, 5);
        assert_eq!(
            set("refresh_minutes", "1440").unwrap().refresh_minutes,
            1440
        );
        assert_eq!(set("report_every", "1").unwrap().report_every, 1);
        assert_eq!(set("report_every", "3600").unwrap().report_every, 3600);
    }

    #[test]
    fn rejects_values_outside_each_range_with_a_clear_error() {
        for (key, value, expected) in [
            ("ping_every", "301", "0 to 300"),
            ("ping_every", "soon", "'soon'"),
            ("ping_every", "-1", "0 to 300"),
            ("refresh_minutes", "4", "0, or 5 to 1440"),
            ("refresh_minutes", "1441", "0, or 5 to 1440"),
            ("report_every", "0", "1 to 3600"),
            ("report_on_open", "maybe", "on or off"),
            ("hold_in_game", "1", "on or off"),
            ("theme", "blue", "dark, light or system"),
            ("clear_on_exit", "", "on or off"),
            ("backup", "two words", "none or a server"),
            ("log_path", "\"\"", "auto or a file path"),
            ("nope", "1", "unknown setting 'nope'"),
        ] {
            let error = set(key, value).unwrap_err();
            assert!(error.contains(expected), "{key}={value}: {error}");
        }
    }

    #[test]
    fn a_rejected_value_changes_nothing() {
        let mut settings = Settings::default();
        settings.set("ping_every", "10").unwrap();
        assert!(settings.set("ping_every", "999").is_err());
        assert_eq!(settings.ping_every, 10);
    }

    #[test]
    fn backup_and_log_path_have_a_none_form() {
        assert_eq!(
            set("backup", "MAA2").unwrap().backup.as_deref(),
            Some("maa2")
        );
        assert_eq!(set("backup", "none").unwrap().backup, None);
        assert_eq!(set("log_path", "AUTO").unwrap().log_path, None);
    }

    #[test]
    fn a_log_path_keeps_its_case_and_spaces() {
        let path = r#""D:\Steam Games\Game\console.log""#;
        assert_eq!(
            set("log_path", path).unwrap().log_path.as_deref(),
            Some(r"D:\Steam Games\Game\console.log")
        );
    }

    #[test]
    fn saved_text_reads_back_the_same() {
        let mut settings = Settings::default();
        settings.set("backup", "maa2").unwrap();
        settings.set("ping_every", "30").unwrap();
        settings.set("refresh_minutes", "0").unwrap();
        settings.set("hold_in_game", "on").unwrap();
        settings.set("report_on_open", "on").unwrap();
        settings.set("clear_on_exit", "on").unwrap();
        settings.set("log_path", r"D:\a b\console.log").unwrap();
        settings.set("theme", "dark").unwrap();
        let (read, notes) = Settings::parse(&settings.to_text());
        assert_eq!(read, settings);
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn a_damaged_file_keeps_defaults_and_says_so() {
        let (read, notes) =
            Settings::parse("ping_every=banana\nnonsense\nreport_every=30\nmystery=1\n");
        assert_eq!(read.ping_every, 5);
        assert_eq!(read.report_every, 30);
        assert_eq!(notes.len(), 3, "{notes:?}");
    }

    #[test]
    fn reset_restores_the_default() {
        let mut settings = Settings::default();
        settings.set("ping_every", "60").unwrap();
        settings.set("backup", "maa2").unwrap();
        settings.reset("ping_every").unwrap();
        settings.reset("backup").unwrap();
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn every_key_has_a_row_with_its_explanation() {
        let rows = Settings::default().rows();
        assert_eq!(rows.len(), KEYS.iter().filter(|key| !key.hidden).count());
        for row in rows {
            assert!(!row.value.is_empty(), "{}", row.key);
            assert!(!row.about.is_empty(), "{}", row.key);
            assert!(!row.title.is_empty(), "{}", row.key);
        }
    }

    #[test]
    fn setup_done_is_saved_but_not_listed() {
        let settings = set("setup_done", "on").unwrap();
        assert!(Settings::parse(&settings.to_text()).0.setup_done);
        assert!(settings.rows().iter().all(|row| row.key != "setup_done"));
        assert!(names().all(|(name, _)| name != "setup_done"));
    }

    #[test]
    fn load_and_save_round_trip_through_a_real_file() {
        let folder = std::env::temp_dir().join(format!("dl-conn-rs-test-{}", std::process::id()));
        let path = folder.join("nested").join("settings.ini");
        let (missing, notes) = load(&path);
        assert_eq!(missing, Settings::default());
        assert!(notes.is_empty());
        let mut settings = Settings::default();
        settings.set("ping_every", "42").unwrap();
        save(&path, &settings).unwrap();
        assert_eq!(load(&path).0, settings);
        fs::remove_dir_all(&folder).unwrap();
    }
}
