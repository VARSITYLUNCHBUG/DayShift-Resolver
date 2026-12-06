//! Snapshots behind the diagnostic commands: running processes, routes and relay latency.

use crate::analysis::{self, Context};
use crate::command::Target;
use crate::sdr::{Pops, blocklist};
use crate::wfp::DROPS;
use crate::{from_wide, wide};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::mem::{size_of, zeroed};
use std::net::Ipv4Addr;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_INET};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, GetDriveTypeW,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_ProgramFilesX86, FOLDERID_Windows,
    SHGetKnownFolderPath,
};
use windows_sys::core::{GUID, PCWSTR, PWSTR};
use windows_sys::w;

const EXITLAG: &str = "exitlag.exe";
/// Games whose relay traffic dl-conn-rs affects. A running one means a match may be live.
const GAMES: [&str; 6] = [
    "deadlock.exe",
    "project8.exe",
    "cs2.exe",
    "dota2.exe",
    "hl2.exe",
    "tf_win64.exe",
];
/// Listed in a report beside the games.
const ALSO_WATCHED: [&str; 2] = ["steam.exe", EXITLAG];
/// Deadlock's Steam app id, whose manifest names its real install folder.
const DEADLOCK_APP: &str = "1422450";
const DEADLOCK_FOLDER: &str = "Deadlock";
const LOG_IN_GAME: &str = r"game\citadel\console.log";
/// Lets tests keep their settings and logs away from the real ones.
#[cfg(any(test, feature = "test-hooks"))]
const DATA_DIR_OVERRIDE: &str = "DL_CONN_RS_DATA_DIR";
const APP_FOLDER: &str = "dl-conn-rs";
/// The end of the log holds the current session, and this keeps a forgotten log from taking long
/// to read.
pub const MAX_LOG_BYTES: u64 = 16 << 20;
const PING_TIMEOUT_MS: u32 = 800;
const IP_REQ_TIMED_OUT: u32 = 11010;
/// Same size as ping.exe's default payload.
const PROBE: &[u8; 32] = b"dl-conn-rs latency probe 32 byte";

/// A filter on this PC refused the packet. On a picked relay that means another tool's rule.
pub const IP_GENERAL_FAILURE: u32 = 11050;

/// Everything at once: processes, the open sites and their relays, and traffic blocked since the
/// last one.
pub fn report(pops: &Pops, open: &[&str]) -> Vec<String> {
    let mut lines = vec![format!("-- processes: {}", processes())];
    let blocks = blocklist(pops, open);
    if open.is_empty() {
        lines.push("-- picking: nothing, all relays open".to_string());
    } else if !open.iter().all(|code| pops.contains_key(*code)) {
        lines.push(format!(
            "-- picking: {}: not in the loaded relay list, so any block already on stays",
            open.join(" + ")
        ));
    } else {
        let blocked: usize = blocks.values().map(Vec::len).sum();
        lines.push(format!(
            "-- picking: {}: {} blocked across {}",
            open.join(" + "),
            crate::plural(blocked, "relay"),
            crate::plural(blocks.len(), "site")
        ));
        for code in open {
            let pop = &pops[*code];
            lines.push(format!(
                "   {code} {}: {} open",
                pop.desc,
                crate::plural(pop.ips.len(), "relay")
            ));
            let ips: Vec<Ipv4Addr> = pop.ips.iter().copied().collect();
            for (rtt, ip) in probe(&ips) {
                lines.push(format!("   {ip:<16} {:>15}  {}", latency(rtt), route(ip)));
            }
        }
    }
    lines.extend(drops(pops));
    lines
}

/// Latency per relay, best first.
pub fn pings(ips: &[Ipv4Addr]) -> Vec<String> {
    probe(ips)
        .into_iter()
        .map(|(rtt, ip)| format!("{ip:<16} {:>15}", latency(rtt)))
        .collect()
}

/// The route to each relay.
pub fn routes(ips: &[Ipv4Addr]) -> Vec<String> {
    ips.iter()
        .map(|ip| format!("{ip:<16} {}", route(*ip)))
        .collect()
}

/// Pings relays at once so a dead one can't stall the result, best first.
pub fn probe(ips: &[Ipv4Addr]) -> Vec<(Result<u32, u32>, Ipv4Addr)> {
    let mut rows: Vec<_> = std::thread::scope(|scope| {
        let probes: Vec<_> = ips
            .iter()
            .map(|ip| scope.spawn(move || (ping(*ip), *ip)))
            .collect();
        probes.into_iter().filter_map(|p| p.join().ok()).collect()
    });
    rows.sort_by_key(|(rtt, ip)| (rtt.is_err(), rtt.ok(), *ip));
    rows
}

fn latency(rtt: Result<u32, u32>) -> String {
    match rtt {
        Ok(ms) => format!("{ms} ms"),
        Err(IP_REQ_TIMED_OUT) => "timeout".to_string(),
        Err(IP_GENERAL_FAILURE) => "blocked locally".to_string(),
        Err(code) => format!("icmp error {code}"),
    }
}

fn drops(pops: &Pops) -> Vec<String> {
    let owners: BTreeMap<Ipv4Addr, &str> = pops
        .iter()
        .flat_map(|(code, pop)| pop.ips.iter().map(move |ip| (*ip, code.as_str())))
        .collect();
    let drained = std::mem::take(&mut *DROPS.lock().unwrap());
    // The subscription sees every drop on the system; only relay traffic matters here.
    drained
        .into_iter()
        .filter_map(|((ip, app), count)| {
            let pop = owners.get(&ip)?;
            Some(format!("   blocked {app} -> {pop} {ip} x{count}"))
        })
        .collect()
}

pub fn processes() -> String {
    let Some(running) = running() else {
        return "unavailable".into();
    };
    let found: Vec<String> = running
        .iter()
        .filter(|(name, _)| {
            let name = name.to_lowercase();
            GAMES.contains(&name.as_str()) || ALSO_WATCHED.contains(&name.as_str())
        })
        .map(|(name, id)| format!("{name}#{id}"))
        .collect();
    if found.is_empty() {
        return "none watched".into();
    }
    found.join("  ")
}

/// Whether ExitLag and a game are running, from one look at the process list.
pub fn exitlag_and_game_running() -> (bool, bool) {
    let Some(running) = running() else {
        return (false, false);
    };
    let names: Vec<String> = running
        .into_iter()
        .map(|(name, _)| name.to_lowercase())
        .collect();
    (
        names.iter().any(|name| name == EXITLAG),
        names.iter().any(|name| GAMES.contains(&name.as_str())),
    )
}

pub fn game_running() -> bool {
    exitlag_and_game_running().1
}

/// Every running process's name and id.
fn running() -> Option<Vec<(String, u32)>> {
    let mut found = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            found.push((from_wide(&entry.szExeFile), entry.th32ProcessID));
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    Some(found)
}

/// Opens a file the game may hold open, or rewrite, while it's being read.
/// A path the app may read. The app runs as administrator, so a UNC path would make Windows send
/// the administrator's credentials to a remote SMB server. A junction could turn a local-looking
/// path into one. This refuses both, and anything that is not a local disk.
pub fn local_path(path: &Path) -> Result<PathBuf, String> {
    let absolute =
        std::path::absolute(path).map_err(|error| format!("That path can't be used: {error}."))?;
    let prefix = match absolute.components().next() {
        Some(Component::Prefix(prefix)) => prefix,
        _ => return Err("That path must be on a local drive.".to_string()),
    };
    if !matches!(prefix.kind(), Prefix::Disk(_)) {
        return Err(
            "That path must be a normal local path, not a UNC, device or verbatim path."
                .to_string(),
        );
    }
    let root = format!("{}\\", prefix.as_os_str().to_string_lossy());
    let kind = unsafe { GetDriveTypeW(wide(&root).as_ptr()) };
    if !matches!(kind, DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK) {
        return Err(
            "That path must be on a fixed, removable or RAM disk, not a network drive.".to_string(),
        );
    }
    // Walk every component without following it, so a junction or symbolic link pointing at a
    // remote share is refused before Windows touches the share.
    let mut current = PathBuf::new();
    for component in absolute.components() {
        current.push(component.as_os_str());
        if let Ok(meta) = fs::symlink_metadata(&current)
            && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return Err("That path is a link or junction; choose a real file.".to_string());
        }
    }
    Ok(absolute)
}

/// Checks a `log_path` setting before it is stored. `auto` is allowed; anything else must be local.
pub fn validate_log_path(value: &str) -> Result<(), String> {
    let value = value.trim().trim_matches('"');
    if value.eq_ignore_ascii_case("auto") {
        return Ok(());
    }
    local_path(Path::new(value)).map(|_| ())
}

pub fn open_shared(path: &Path) -> io::Result<File> {
    let path =
        local_path(path).map_err(|error| io::Error::new(io::ErrorKind::PermissionDenied, error))?;
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        // Open a link itself rather than its target, then refuse it. The check in local_path is
        // repeated here because the file can be swapped between the check and the open.
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&path)?;
    if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the log path is a link or junction",
        ));
    }
    Ok(file)
}

/// A folder Windows knows the real location of, wherever this PC keeps it.
fn known_folder(id: &GUID) -> Option<PathBuf> {
    let mut path: PWSTR = null_mut();
    unsafe {
        let status = SHGetKnownFolderPath(id, 0, null_mut(), &mut path);
        let found = (status == 0 && !path.is_null()).then(|| {
            let length = (0..).take_while(|at| *path.add(*at) != 0).count();
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(
                path, length,
            )))
        });
        CoTaskMemFree(path.cast());
        found
    }
}

/// Where this app keeps its settings and log. `None` if Windows doesn't say, and then settings
/// last only for this session.
pub fn data_dir() -> Option<PathBuf> {
    #[cfg(any(test, feature = "test-hooks"))]
    if let Some(folder) = std::env::var_os(DATA_DIR_OVERRIDE) {
        return Some(PathBuf::from(folder));
    }
    known_folder(&FOLDERID_LocalAppData).map(|base| base.join(APP_FOLDER))
}

/// Opens one of the app's few outside targets in the desktop shell. Explorer hands it to the shell
/// that's already running, so a browser doesn't inherit this app's admin rights.
pub fn open(target: Target) -> Result<(), String> {
    let what: OsString = match target {
        Target::DataFolder => {
            let folder = data_dir().ok_or("Windows didn't say where the data folder is")?;
            fs::create_dir_all(&folder)
                .map_err(|error| format!("can't create the data folder: {error}"))?;
            folder.into_os_string()
        }
        Target::Releases => concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest").into(),
        Target::Wiki => concat!(env!("CARGO_PKG_REPOSITORY"), "/wiki").into(),
    };
    // By its full path, so nothing else named explorer.exe can run with admin rights.
    let explorer = known_folder(&FOLDERID_Windows)
        .ok_or("Windows didn't say where it's installed")?
        .join("explorer.exe");
    std::process::Command::new(explorer)
        .arg(what)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("can't open it: {error}"))
}

/// Whether Steam is installed, and whether the game's log can be found.
pub fn setup_found(configured: Option<&str>) -> (bool, bool) {
    (!steam_folders().is_empty(), find_log(configured).is_ok())
}

fn registry_text(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = size_of::<[u16; 1024]>() as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            key,
            value,
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (status == 0).then(|| from_wide(&buffer).replace('/', "\\"))
}

/// Where Steam might be. HKCU is what Steam records for its user, but it belongs to someone else when
/// a standard user elevates with an administrator's password, so HKLM is checked as well.
fn steam_folders() -> Vec<PathBuf> {
    let recorded = [
        registry_text(
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            w!("SteamPath"),
        ),
        registry_text(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\WOW6432Node\\Valve\\Steam"),
            w!("InstallPath"),
        ),
    ];
    let default = known_folder(&FOLDERID_ProgramFilesX86).map(|folder| folder.join("Steam"));
    let mut folders: Vec<PathBuf> = recorded
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .chain(default)
        .filter_map(|folder| local_path(&folder).ok())
        .filter(|folder| folder.is_dir())
        .collect();
    distinct(&mut folders);
    folders
}

/// Removes repeats, ignoring case as Windows paths do.
fn distinct(folders: &mut Vec<PathBuf>) {
    let mut seen = Vec::new();
    folders.retain(|folder| {
        let key = folder.display().to_string().to_lowercase();
        let new = !seen.contains(&key);
        if new {
            seen.push(key);
        }
        new
    });
}

/// Steam's text files are normally UTF-8, but one odd byte shouldn't hide a library.
fn read_text(path: &Path) -> Option<String> {
    const MAX_TEXT_BYTES: u64 = 2 << 20;
    let path = local_path(path).ok()?;
    let meta = fs::metadata(&path).ok()?;
    if meta.len() > MAX_TEXT_BYTES {
        return None;
    }
    fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Deadlock's log in whichever Steam library holds it.
fn find_deadlock_log() -> Result<PathBuf, String> {
    let steam = steam_folders();
    if steam.is_empty() {
        return Err(
            "Steam wasn't found on this PC, so there's no game log to read. Picking a server still \
             works. To read a log from elsewhere, set the game log path in F2."
                .to_string(),
        );
    }
    let mut libraries = steam.clone();
    for folder in &steam {
        if let Some(vdf) = read_text(&folder.join(r"steamapps\libraryfolders.vdf")) {
            libraries.extend(
                analysis::libraries(&vdf)
                    .into_iter()
                    .filter_map(|path| local_path(Path::new(&path)).ok()),
            );
        }
    }
    distinct(&mut libraries);
    libraries
        .iter()
        .filter_map(|library| {
            let apps = library.join("steamapps");
            let manifest = apps.join(format!("appmanifest_{DEADLOCK_APP}.acf"));
            let folder = read_text(&manifest)
                .and_then(|text| analysis::install_folder(&text))
                .unwrap_or_else(|| DEADLOCK_FOLDER.to_string());
            local_path(&apps.join("common").join(folder).join(LOG_IN_GAME)).ok()
        })
        .find(|path| path.is_file())
        .ok_or_else(|| {
            "Deadlock's console.log wasn't found. Add -condebug to its launch options and run \
             the game once. F1 has the steps. For another game, set the game log path on Advanced \
             (F3)."
                .to_string()
        })
}

/// The game's log: the configured path if there is one, otherwise Deadlock's log.
pub fn find_log(configured: Option<&str>) -> Result<PathBuf, String> {
    let Some(path) = configured else {
        return find_deadlock_log();
    };
    let path = local_path(Path::new(path))?;
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "No log at {}. Check the game log path on Advanced (F3).",
            path.display()
        ))
    }
}

/// Reads the log, or the end of a very large one, and describes the file.
pub fn read_log(configured: Option<&str>) -> Result<(String, Context), String> {
    let path = find_log(configured)?;
    let describe = |error: io::Error| format!("Can't read {}: {error}", path.display());
    let mut file = open_shared(&path).map_err(describe)?;
    let metadata = file.metadata().map_err(describe)?;
    let bytes = metadata.len();
    let start = bytes.saturating_sub(MAX_LOG_BYTES);
    file.seek(SeekFrom::Start(start)).map_err(describe)?;
    let mut raw = Vec::new();
    let mut reader = file.take(MAX_LOG_BYTES);
    reader.read_to_end(&mut raw).map_err(describe)?;
    let context = Context {
        // The report gets copied to other people, so the user's name stays out of it.
        path: analysis::hide_home(
            &path.display().to_string(),
            &known_folder(&FOLDERID_Profile)
                .map_or_else(String::new, |home| home.display().to_string()),
        ),
        bytes,
        truncated: start > 0,
        age_secs: metadata
            .modified()
            .ok()
            .and_then(|written| written.elapsed().ok())
            .map(|age| age.as_secs()),
        ..Context::default()
    };
    Ok((String::from_utf8_lossy(&raw).into_owned(), context))
}

/// The OS's chosen path to a relay: interface alias and next hop.
fn route(ip: Ipv4Addr) -> String {
    unsafe {
        let mut destination: SOCKADDR_INET = zeroed();
        destination.Ipv4.sin_family = AF_INET;
        destination.Ipv4.sin_addr.S_un.S_addr = u32::from_ne_bytes(ip.octets());
        let (mut row, mut source): (MIB_IPFORWARD_ROW2, SOCKADDR_INET) = (zeroed(), zeroed());
        if GetBestRoute2(null(), 0, null(), &destination, 0, &mut row, &mut source) != 0 {
            return "no route".into();
        }
        let mut alias = [0u16; 257];
        ConvertInterfaceLuidToAlias(&row.InterfaceLuid, alias.as_mut_ptr(), alias.len());
        let hop = Ipv4Addr::from(row.NextHop.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes());
        format!("via {} gw {hop}", from_wide(&alias))
    }
}

/// One ICMP echo, in milliseconds. A game's real path can differ, especially through a routing tool.
pub fn ping(ip: Ipv4Addr) -> Result<u32, u32> {
    unsafe {
        let icmp = IcmpCreateFile();
        if icmp == INVALID_HANDLE_VALUE {
            return Err(GetLastError());
        }
        // Reply struct plus payload plus 8 bytes for an ICMP error, per the API docs.
        let mut reply = [0u64; 16];
        let sent = IcmpSendEcho(
            icmp,
            u32::from_ne_bytes(ip.octets()),
            PROBE.as_ptr().cast(),
            PROBE.len() as u16,
            null(),
            reply.as_mut_ptr().cast(),
            size_of::<[u64; 16]>() as u32,
            PING_TIMEOUT_MS,
        );
        let error = GetLastError();
        IcmpCloseHandle(icmp);
        let reply = &*reply.as_ptr().cast::<ICMP_ECHO_REPLY>();
        match if sent > 0 { reply.Status } else { error } {
            0 => Ok(reply.RoundTripTime),
            code => Err(code),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_never_calls_a_block_with_no_list_open() {
        let lines = report(&Pops::new(), &["fra"]).join(
            "
",
        );
        assert!(lines.contains("any block already on stays"), "{lines}");
        assert!(!lines.contains("all relays open"), "{lines}");
    }

    #[test]
    fn network_and_device_paths_are_refused() {
        for path in [
            r"\\server\share\console.log",
            r"\\?\C:\Windows\System32\config\SAM",
            r"\\.\PhysicalDrive0",
            r"\\?\UNC\server\share\log",
        ] {
            assert!(local_path(Path::new(path)).is_err(), "{path}");
        }
    }

    #[test]
    fn a_local_temp_path_is_allowed() {
        let path = std::env::temp_dir().join("dayshift-path-test.log");
        let local = local_path(&path).expect("temp is on a local disk");
        assert!(local.is_absolute());
    }

    #[test]
    fn a_symbolic_link_is_refused() {
        let folder = std::env::temp_dir().join(format!("dayshift-link-{}", std::process::id()));
        let target = folder.join("real.log");
        let link = folder.join("link.log");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(&target, "line\n").unwrap();
        if std::os::windows::fs::symlink_file(&target, &link).is_err() {
            // Creating links needs Developer Mode or elevation.
            std::fs::remove_dir_all(&folder).unwrap();
            return;
        }
        assert!(local_path(&link).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
