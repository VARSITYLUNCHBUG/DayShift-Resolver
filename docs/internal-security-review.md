# Security review

Date: 2026-12-06
Scope: the 1.0.0 tree, and the hardening released in 1.0.1.
Audience: maintainers. This is not user documentation.

## Verdict

The network and update design is sound: HTTPS through WinHTTP and the system certificate store,
fixed hosts, strict response caps, a signed update manifest, ECDSA P-256 in Windows CNG, SHA-256
download checks, and a non-persistent, transactional WFP block. The app is careful about the game:
it never opens the process and only reads the log.

The main risk is architectural: the whole window, network client, font and log parsing, and updater
run in one administrator process, started from a portable unsigned exe. A local attacker who can
write the exe's folder can replace it; an admin who launches it grants administrator rights to the
replacement. That cannot be fixed in code alone; it needs Authenticode signing and an
administrator-only install folder, or a privileged helper with an unprivileged UI.

This review also found one high-severity path issue: a user-controlled log path or Steam library
path could point at a UNC share, making the elevated app authenticate to SMB and leak the admin's
NetNTLM credentials. That is fixed here, together with the single-instance object ACL and the
unvalidated relay data.

## Threat model

- A non-administrator on the same PC, able to write the user's profile and to set environment
  variables or registry values that the user can set.
- A malicious or compromised Steam/GitHub endpoint, or a TLS interception proxy trusted by Windows.
- A damaged or hostile relay config, game log, settings file or update response.
- Supply chain: crates, fonts, release scripts, signing keys.
- Not in scope: an attacker who already has administrator rights or can change the app's exe.

## Findings

| ID | Severity | Finding | Status |
| --- | --- | --- | --- |
| SEC-01 | Critical | Portable unsigned admin exe can be replaced by a non-admin | Open |
| SEC-02 | High | Full UI, network, fonts, log parsing and updater run elevated | Open |
| SEC-03 | High | UNC, device and network paths in `log_path` or Steam discovery could leak admin NTLM credentials or read devices | Fixed |
| SEC-04 | High | Update swap is TOCTOU-prone when the exe is in a user-writable folder | Reduced |
| SEC-05 | High | Single-instance mutex/event used default ACLs and ignored a failed create | Fixed |
| SEC-06 | High (ops) | Update PFX password stored beside the key | Open, operational |
| SEC-07 | Medium | Relay codes, descriptions and counts were not bounded or sanitized | Fixed |
| SEC-08 | Medium | Reserved, carrier-NAT and documentation addresses could be blocked | Fixed |
| SEC-09 | Medium | Log text and first-read buffers were not fully size-capped | Fixed |
| SEC-10 | Medium | Settings and log writes followed links and junctions | Fixed, residual race |
| SEC-11 | Medium | No process mitigation policy beyond CFG and DLL search hardening | Open |
| SEC-12 | Medium | No dependency vulnerability audit or CI gate | Open |
| SEC-13 | Medium | Steam relay config is protected by TLS only, not signed by the app | Inherent |
| SEC-14 | Low | `AllowSetForegroundWindow(ASFW_ANY)` is broader than needed | Open |
| SEC-15 | Low | Non-elevated process can still squat the named objects and deny service | Residual |
| SEC-16 | Low | Update releases the mutex before starting the new exe; a failed spawn leaves no mutex | Open |
| SEC-17 | Low | Game-log text can still carry control characters into a finding | Partial |

## Details

### SEC-01: portable unsigned admin exe

Evidence: the exe is built without Authenticode signing (`build.rs`, `scripts/release.ps1`), and the
README tells users to put it in any writable folder, typically Downloads. A standard user can
replace `DayShiftResolver.exe` with their own binary. When an administrator launches it and accepts
UAC, the replacement runs elevated.

Impact: local privilege escalation.

Fix: Authenticode sign the exe and publish only signed builds. Prefer an install folder whose ACL
only lets administrators write (Program Files, or a per-machine installer). As an interim measure,
warn when the exe is in a user-writable folder, and make the update path refuse to install into one.

### SEC-02: the elevated surface is large

Evidence: `ui::run` opens WFP and then runs the entire egui/wgpu window, WinHTTP, font loading, JSON
and log parsing, and the updater as administrator.

Impact: any memory-safety or logic bug in a third-party renderer, font engine, JSON parser or the
network path is an administrator bug.

Fix: a small elevated helper, service or broker that owns WFP, with an unprivileged UI talking over
an authenticated local IPC channel. At minimum, fetch and parse data in an unprivileged process and
hand typed results to the privileged side.

### SEC-03: UNC and device paths (fixed)

Evidence before the fix:

- `diag::find_log` accepted any `log_path` and called `Path::is_file`, which touches a UNC share.
- `diag::steam_folders` used `HKCU\Software\Valve\Steam\SteamPath`, which a standard user can set to
  a UNC path.
- `analysis::libraries` accepted any `path` from `libraryfolders.vdf`, and `find_deadlock_log`
  checked it with `is_file`.
- `diag::open_shared` and `log::LogFile` followed links and junctions.

Impact: opening a UNC path as an administrator sends NTLM authentication to the remote server. A
local attacker can capture and relay or crack that credential. Device paths such as
`\\.\PhysicalDrive0` could read raw devices as admin.

Fix on this branch:

- `diag::local_path` resolves the path, refuses anything except a normal local disk (`GetDriveTypeW`
  is fixed, removable or RAM), refuses UNC, device and verbatim prefixes, and walks each component
  without following it to refuse a junction or symbolic link.
- `validate_log_path` runs when `log_path` is set, and again in `find_log` and `open_shared`.
- Steam roots and VDF library paths go through the same check.
- `open_shared` opens with `FILE_FLAG_OPEN_REPARSE_POINT` and checks the file attributes, so a swap
  to a link after the path check is refused.
- `read_text` and `read_log` cap their reads.

Residual: a same-user attacker can race a path component between the check and the open. A fully
robust design reads the log in an unprivileged helper, not as the administrator.

### SEC-04: update swap TOCTOU (reduced)

Evidence: `update_win::place` writes the downloaded bytes to `.new`, then renames it over the exe.
The hash was checked before the write. A process with write access to the folder could replace
`.new` between the check and the rename.

Fix on this branch: `place` reads `.new` back, hashes it again, and refuses to continue if it
differs. That catches a short write or a swap during the write.

Residual: a folder-writable attacker can still swap the file after the second hash. The real fixes
are Authenticode plus an administrator-only install folder, or a handle-based rename
(`SetFileInformationByHandle`) with the verified handle. Do not claim this is fully closed until
the install folder ACL is checked.

### SEC-05: named objects (fixed)

Evidence: `CreateMutexW(null(), ...)` and `CreateEventW(null(), ...)` used the default security
descriptor. `run` only checked `ERROR_ALREADY_EXISTS`; if `CreateMutexW` returned null (for example
because another process created the name with a deny DACL), the app continued with no mutex. A
non-elevated process could create a same-name object first.

Impact: two elevated copies can fight over WFP filters; a non-elevated process can deny the app or
spoof the wake event.

Fix on this branch:

- Both objects use `D:P(A;;GA;;;SY)(A;;GA;;;BA)`, so only SYSTEM and Administrators can create,
  open or signal them.
- A failed create is fatal with a clear message, never "continue with no mutex".
- An existing object still brings the first window forward and exits.

Residual: a standard user can still create a squatted object first, causing the admin app to fail
to start. That is denial of service, not escalation. A service-owned object or a different
single-instance mechanism would remove it.

### SEC-06: signing keys and password

The 1.0.0 release is signed with the active key in `PUBLIC_KEYS`. The PFX and a plaintext
`dev-password.txt` are in the maintainer's profile. The password next to the key defeats the PFX
password.

Action: move both PFX files and the password into an offline password manager or hardware-backed
store. Do not delete the active key; 1.0.1 must be signed with it. Rotate only with a build that
embeds the new public keys, and keep the old key until the last old copy is gone.

### SEC-07: relay data (fixed)

Evidence: `sdr::parse` accepted any PoP code, any description length and any number of sites and
relays. Codes go into the WFP stamp and object names; descriptions go into the picker and log.

Impact: a hostile or damaged response could corrupt stamp parsing, inject log or UI text, or make
the app allocate or add a huge number of filters.

Fix on this branch:

- Codes must be 1 to 12 ASCII alphanumerics; others are dropped.
- Descriptions are capped at 80 characters and control characters become spaces.
- More than 512 sites or 8192 relays is refused whole, so the previous good list stays in use.

### SEC-08: address ranges (fixed)

Evidence: `routable` excluded private, loopback, link-local, multicast, broadcast and unspecified,
but not `0/8`, `100.64/10` carrier NAT, `192.0.0/24`, `192.0.2/24`, `198.18/15`, `198.51.100/24`,
`203.0.113/24`, `192.88.99/24` or `240/4`.

Impact: a hostile config could make the app block the user's carrier NAT or reserved ranges and
break their internet. It is an availability issue, not an escalation.

Fix on this branch: all of those ranges are now refused; tests cover each family.

### SEC-09: size caps (fixed)

Evidence: `diag::read_log` read to EOF after seeking, `LogTail::feed` let an unterminated partial
line grow, and `read_text` used unbounded `fs::read`.

Fix on this branch: reads are capped at 16 MiB, 2 MiB for Steam text files, and an unterminated log
line is capped at 1 MiB.

### SEC-10: settings and log files (fixed, residual race)

Evidence: `settings::save` used `fs::write` and `fs::rename`, and `log::LogFile` used
`OpenOptions::append`, all of which follow a link or junction placed by a same-user process.

Impact: a link at `settings.ini.tmp` or `dl-conn-rs.log` could make the elevated app write to
another file.

Fix on this branch: both paths run through `local_path`, writes open with
`FILE_FLAG_OPEN_REPARSE_POINT`, and the resulting handle's attributes are checked. The settings
rename replaces a link rather than following it.

Residual: the check and the open are separate; a same-user attacker can race them. The data folder
is in the user's profile, so a full fix needs a privileged helper or an administrator-owned data
folder.

### SEC-11: process mitigations

The release uses Control Flow Guard, a static CRT, `SetDefaultDllDirectories(SYSTEM32)` and
`/DEPENDENTLOADFLAG:0x800`. It does not call `SetProcessMitigationPolicy`.

Recommended, in order of low risk:

- `ProcessExtensionPointDisablePolicy` (disable AppInit_DLLs and legacy extension points).
- `ProcessImageLoadPolicy` with `NO_REMOTE_DEVICE` and `NO_LOW_MANDATORY_LABEL`.
- `ProcessStrictHandleCheckPolicy` and `ProcessHeapTerminatePolicy`.
- Consider `ProcessDynamicCodePolicy` only after checking every GPU driver and the software
  renderer; it can break shader compilation.

Test each on both renderers before shipping.

### SEC-12: dependencies

The tree has 155 crates. There is no CI gate for RUSTSEC advisories, licence policy or duplicate
crates. Add `cargo audit` (or `cargo deny`) to `scripts/check.ps1` and CI, and keep `Cargo.lock`
reviewed. The font files are embedded data; their parsers are attack surface if a font is ever
replaced, so keep them in the repo and review changes.

### SEC-13: relay list trust

The relay list is fetched over HTTPS from Steam and protected by the system certificate store. It has
no app-level signature, so a corporate TLS interception proxy or a compromised Steam endpoint could
change the relay set. The address-range and count validation limit the damage, but the app cannot
prove the list is Valve's. If Valve exposes a signed config, verify it.

### SEC-14 to SEC-17: low findings

- `AllowSetForegroundWindow(ASFW_ANY)` in `ask_first_launch_to_show` lets any process take the
  foreground briefly. Prefer identifying the second instance's PID and passing only that, or just
  flash the taskbar.
- A standard user can still deny service by squatting the named objects first (SEC-05 residual).
- `DROPS` grows without a cap while the console watcher is on. Cap the map or the app names.
- `swap` releases the single-instance mutex before `Command::spawn`. If spawn fails, the old app is
  restored but has no mutex; reacquire it on that path.
- Game-log-derived strings in findings are not all stripped of control characters. Sanitize them
  before display and logging.

## Controls verified

- HTTPS only through WinHTTP, fixed hosts, system certificate store, 5/5/5/15 s timeouts, response
  caps, 200-only, UTF-8.
- Redirect policy pinned to disallow HTTPS to HTTP.
- Update manifest signed with ECDSA P-256 and verified in Windows CNG before parsing; two embedded
  keys; strict product/version/size/SHA-256 checks; no downgrade.
- WFP filters are non-persistent, added in one transaction, hard block with
  `FWPM_FILTER_FLAG_CLEAR_ACTION_RIGHT`, and only at `ALE_AUTH_CONNECT_V4`.
- Partial fetch never rewrites an existing block; unreadable filters never lift a block.
- No handle to the game, no memory access, no input, no file or launch-option edits.
- Admin manifest, system32-only DLL search, system32 `explorer.exe` by full path.
- Release build rejects machine paths, test hooks and an out-of-date notices file.
- No secrets in the repository; `.gitignore` excludes build output and review images.

## Verification on this branch

- `cargo test`: 293 passed.
- `cargo clippy --all-targets -D warnings`: clean.
- New tests cover network/device path refusal, link refusal, reserved address ranges, odd PoP codes
  and descriptions, oversized site lists, the admin-only DACL, update hash re-check, and session
  rejection of a UNC `log_path`.

## Priority order

1. 1.0.1 shipped with SEC-03, SEC-05, SEC-07 to SEC-10 and SEC-04's file re-check. Confirm the
   update from 1.0.0 to 1.0.1 on a real install.
2. Authenticode sign and move the exe to an administrator-only folder (SEC-01).
3. Split the elevated work into a helper (SEC-02).
4. Complete the update TOCTOU fix with a handle-based rename (SEC-04).
5. Add process mitigation policies and dependency auditing (SEC-11, SEC-12).
6. Move the signing keys offline (SEC-06).
7. Close the low findings and the named-object denial of service.
