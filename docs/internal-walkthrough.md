# DayShift Resolver: internal walkthrough

This is the maintainer's tour. It explains how the app is put together, how a pick travels from a
click to a Windows filter, how to run and test it, and how a release is built and deployed. Read
`CLAUDE.md` first for the rules, then this page.

## 1. Get it running

Requirements are in `docs/wiki/Building-from-Source.md`. The short version:

```
cargo build --release
cargo test
powershell -ExecutionPolicy Bypass -File scripts\check.ps1
```

The real exe asks for administrator rights and opens the Windows Filtering Platform. For UI work,
use the safe demo instead: it opens the real window with a fake firewall, so it cannot change the
network and needs no admin rights.

```
cargo test --no-run
$exe = (Get-ChildItem target\debug\deps\dl_conn_rs-*.exe | Sort-Object LastWriteTime | Select-Object -Last 1).FullName
Copy-Item app.manifest "$exe.manifest"
$env:DL_CONN_RS_DATA_DIR = "$env:TEMP\dayshift-demo-data"
$env:DL_CONN_RS_RENDERER = ''
& $exe ui::adapter_tests::window_with_a_fake_firewall --ignored --exact --nocapture --test-threads=1
```

Seed `settings.ini` in that folder with `setup_done=on` to skip the first run. Close the window to
end the demo. A running demo locks the test exe, so close it before `cargo test --no-run` again.

## 2. Map of the tree

| Path | What it owns |
| --- | --- |
| `src/command.rs` | The command table: parsing, help, completion. Pure |
| `src/session.rs` | The session thread: relays, pick, pending, update state, commands |
| `src/session/tests.rs` | Session tests with fake firewall, host, relays and updater |
| `src/fetch.rs` | Relay refresh loop, retries and the complete/fresh flags |
| `src/http.rs` | The WinHTTP client used for Steam and GitHub |
| `src/sdr.rs` | Relay config parsing, merge, blocklist and the stamp |
| `src/wfp.rs` | Windows Filtering Platform filters and drop events |
| `src/monitor.rs` | The counter thread: Direct ping, log tail, hold logic |
| `src/diag.rs` | Processes, routes, latency, data folder and log discovery |
| `src/analysis.rs` | Game log parser, findings and report |
| `src/settings.rs` | Setting table, validation, load and save |
| `src/update.rs` | Signed manifest, version order and download checks. Pure |
| `src/update_win.rs` | CNG signature checks, the exe swap, cleanup |
| `src/log.rs` | Capped log buffer and file |
| `src/editor.rs` | Console prompt history and completion |
| `src/guide.rs` | The F1 guide text |
| `src/ui/` | The egui window and its screens |
| `scripts/check.ps1` | Everything that must pass before a change is done |
| `scripts/release.ps1` | Release build, hashes, manifest signing, source zip |
| `scripts/publish-wiki.ps1` | Pushes `docs/wiki` to the GitHub wiki |
| `scripts/window-check.ps1` | Real window, fake firewall, timing and UI Automation |
| `scripts/live-test.ps1` | Real filters, needs admin and no game |
| `scripts/load-sim.ps1` | Game-shaped UDP and pktmon counters |
| `scripts/fullscreen-repro.ps1` | Reproduces the exclusive-fullscreen frame shift |
| `scripts/make-icon.js` | Draws the app icon and wiki logo |
| `scripts/make-brand.ps1` | Draws the README/wiki banner |

Pure logic lives in modules with no Windows calls so it can be unit tested. Windows code stays thin.

## 3. One command, end to end

Everything the app does is a command line. A UI control never changes state itself.

1. Home's picker returns `set pick sgp` or `clear pick`.
2. `session.run(line)` sends `Message::Request` to the session thread.
3. `command::parse` turns the line into `Command::SetPick`.
4. `Session::execute` calls `set_pick`.
5. `set_pick` resolves the backup, checks whether the game is in a match, and either applies the
   pick or stores it in `pending`.
6. `apply_pick` calls `reconcile`, which compares the existing WFP stamp with the new one and calls
   `firewall.apply` only when something differs.
7. `sdr::blocklist` keeps every relay that is not in the pick or backup; `sdr::stamp` names the open
   sites and a stable FNV-1a fingerprint.
8. `wfp` writes the filters in one transaction.
9. `host.changed()` wakes the UI's `view_loop`, which queries `list servers`, `show status` and
   `show config`, then sends `Update::View` back.
10. The UI renders from typed data. It never parses rendered text.

The reverse trip is the same: `show status` returns `Output::Status`, the UI reads `Status`, and
`rows::build_view` decides the title and dropdown rows.

## 4. Startup

`src/main.rs` calls `ui::run`:

1. `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)`, so a planted DLL beside the admin exe
   is never loaded.
2. The panic handler writes to the log and shows a message; a block stays on.
3. The global single-copy mutex is created and its handle is stored, so the updater can release it
   for the new exe.
4. The log file is opened in `%LOCALAPPDATA%\dl-conn-rs`.
5. `wfp::Engine::open` opens the filtering platform.
6. `open_window` installs the theme, starts the second-launch listener and the display-change
   listener, then starts `App`.

`App::start`:

- Creates the `changed` and `updates` channels.
- Calls `session::spawn`, which loads settings, starts the fetch thread and the monitor thread,
  creates `Session::new`, recovers the pick from the WFP stamp, marks `setup_done` for a recovered
  pick, and starts the session thread.
- Starts the UI `view_loop` thread and the log wake hook.

On the first view, `take_view` applies the theme and title, opens the first run when `setup_done` is
off and no pick exists, and starts the one launch update check when `check_updates` is on.

The first frame also calls `update_win::cleanup_old`, which removes a finished update's `.old`/`.new`
file once the old process has let go of it.

## 5. The life of a pick

- **Pick from Home:** the picker returns a command; the session validates the server against the
  loaded relay list, resolves the default backup, and applies it.
- **Mid-match:** `monitor::match_site` reads the log. A pick that would close the match's site is
  stored in `pending`; Home shows Cancel switch and Switch now. When the monitor reports the match
  has ended, the pending pick applies.
- **Game not running yet:** the pick applies at once; Home and Advanced say the game will measure it
  when it starts.
- **Game running with a stale measurement:** `Hold::RestartGame`, and Home says to restart the game.
- **Recovery:** the pick lives in the WFP stamp, not in memory or on disk. Reopening reads it back.
- **Clear:** `clear_pick` takes the block away; a failure restores the previous pick.
- **Closing:** `quit` clears first only if `clear_on_exit` is on; otherwise the block remains.

Invariants:

- A partial relay list never rewrites an existing block.
- An unreadable firewall never lifts a block.
- An unknown open site means no new block is written; the old one stays.
- A failed apply restores the previous pick and status.
- The stamp is stable between builds, so unchanged data writes nothing.

## 6. Relay fetching

`fetch.rs` asks Steam's `GetSDRConfig` for CS2, Dota 2 and Deadlock in parallel. Each app keeps its
last good list. The merged list is only `complete` when every app has one, and `fresh` when the
latest round reached every app. Failures back off to five minutes. Picking wakes the loop but never
fetches closer than 30 seconds.

## 7. Counters and hold

The monitor thread:

- Pings the pick's relays for Direct (`ping_every` seconds, one target, a sweep on a miss).
- Tails the game's `console.log` with shared access and detects a rewritten file.
- Produces `Monitor { direct, exitlag, game, log_found, game_log, route, table }`.
- `monitor::hold` turns that into `Hold`: Pending, LogSilent, InMatch, NoLog, Checking, Measuring,
  Ready, RestartGame or NextLaunch.

Home shows only Direct and (when a log is found) Game/ExitLag, plus the important hold states as
notices. Advanced's Connection details shows every value and the full notice explanation.

## 8. The UI

- `ui/app.rs` routes screens and runs commands. It holds no product logic.
- `home.rs`: headline, picker, notice, Direct/Game pings, guidance, Ready sticker.
- `advanced.rs`: connection details, findings, diagnostics, full report and console.
- `settings.rs`: F2 groups and the form. `show(..., scrolling)` is false inside Advanced so there is
  no nested scroll area.
- `help.rs`: guide sections.
- `welcome.rs`: the three-step first run.
- `notice.rs`: which one notice Home shows, in order, plus the detail Advanced reads.
- `picker.rs`: the one-row server control with the chevron inside.
- `rows.rs`: dropdown rows and the window title.
- `theme.rs`: palette, fonts, headings, cards and buttons.

Rules for UI changes:

- Home stays sparse. New numbers and states go to Advanced.
- Every action is a command. A control returns a command line; `App` runs it.
- Every control needs an accessible name, because kittest and the window scripts find it by name.
- Colours come from `Palette`; pink is identity only and red is failures only.
- Nothing may request a repaint every frame.

The skills `/add-command` and `/add-ui-feature` walk through the mechanics.

## 9. The updater

`update.txt` is ASCII key=value:

```
product=DayShift Resolver
version=1.0.1
size=7911936
sha256=...
```

`update.sig` is a raw ECDSA P-256 r||s signature over the exact `update.txt` bytes. The app tries
the two public keys in `src/update.rs` through Windows CNG, then accepts only a higher version.
On install it downloads the exe, checks size and SHA-256, writes `.new`, renames the running exe to
`.old`, swaps, releases the single-copy mutex, and starts the new exe. The old app closes through
`host.quit()` directly, so `clear_on_exit` cannot lift the block. The new copy deletes `.old` after
its first frame.

The updater refuses during a match, with a pending pick, with a running game whose log can't be
seen, or when the folder is read-only.

Keys:

- `scripts/new-update-key.ps1` makes an active and a backup PFX. Keep them offline.
- `PUBLIC_KEYS` in `src/update.rs` holds the matching public keys.
- `release.ps1` signs with `DAYSHIFT_UPDATE_KEY` and `DAYSHIFT_UPDATE_KEY_PASSWORD`, and fails if
  the key isn't embedded.

The keys currently in the tree are development keys. Rotate them before a public release.

## 10. Testing

| Level | Command | What it proves |
| --- | --- | --- |
| Unit | `cargo test --lib` | Pure logic, commands, analysis, update checks |
| UI in-process | included in `cargo test` | Real UI code, fake firewall, no network |
| Screenshots | `DL_CONN_RS_SHOTS=<dir> cargo test ui::tests::screenshots -- --ignored` | Every screen and state, both themes |
| Window | `scripts/window-check.ps1 -TestExe <test exe> -OutDir <dir>` | Real window, timing, idle CPU, UI Automation |
| Live | `scripts/live-test.ps1` | Real filters and drop events. Needs admin, no game |
| Load | `scripts/load-sim.ps1` | Game-shaped UDP and pktmon counters |
| Fullscreen | `scripts/fullscreen-repro.ps1` | The exclusive-fullscreen frame shift. Blanks the screen |
| Release | `scripts/check.ps1` | Format, ASCII, hooks, clippy, tests, release build |

The screenshot suite is also the visual review: it opens `target/ui-review/index.html` when run for
the review, and `scripts/make-icon.js` and `scripts/make-brand.ps1` keep the brand assets in step.

## 11. Release and deploy

1. Commit on a clean release branch, with no Claude attribution and no signoff.
2. Run `scripts/check.ps1`; it must pass.
3. Build and sign:

```
$env:DAYSHIFT_UPDATE_KEY = "$env:USERPROFILE\.dayshift-update-keys\active.pfx"
$env:DAYSHIFT_UPDATE_KEY_PASSWORD = "<password>"
powershell -ExecutionPolicy Bypass -File scripts\release.ps1
```

This writes to `dist`:

- `DayShiftResolver.exe`
- `DayShiftResolver.exe.md5` and `.sha256`
- `update.txt` and `update.sig`
- `LICENSE.txt` and `THIRD_PARTY_NOTICES.txt`
- `DayShiftResolver-<version>-source.zip`

4. Upload every file to the GitHub release. `update.txt`, `update.sig` and the exe must keep those
   exact names, because the updater fetches `releases/latest/download/...`.
5. Publish the wiki: `powershell -ExecutionPolicy Bypass -File scripts\publish-wiki.ps1`.
6. Upload `docs/social-preview.png` (1280x640) under the repository's **Settings > Social preview**.
7. Check the release page and the wiki links.
8. Test an update from the previous version before announcing.

`docs/release-checklist.md` lists what only a person can check: real Windows versions, scaling,
sleep/resume, a real reboot and real matches.

## 12. Debugging playbook

**`LNK1104` when running tests.** A demo or the app is still running and locking the test exe.
Close `dl_conn_rs-*.exe` or `DayShiftResolver.exe`.

**The demo shows a generic taskbar icon.** A test exe has no icon resource. The real
`DayShiftResolver.exe` embeds `assets/DayShiftResolver.ico`; the window icon comes from
`assets/icon-64.rgba`.

**PowerShell eats backslashes or quotes.** Use single-quoted strings or a here-string; do not
interpolate `\r\n`. This has bitten the docs and test scripts before.

**A push is refused.** The Claude hook blocks pushes. The branch can be pushed by the user by hand.

**The exe won't open the window.** It needs DirectX 12; set `DL_CONN_RS_RENDERER=software` to force
the Windows software renderer. `dl-conn-rs.log` shows the chosen renderer.

**The block stays on after a test.** Close the app and restart the PC, or run
`clear pick` in the console. Filters are not persistent.

**An update signature fails.** Confirm the release was signed with the key whose public half is in
`PUBLIC_KEYS`, not a rotated key. The log says whether the manifest or the download failed.

**Where is the log?** `%LOCALAPPDATA%\dl-conn-rs\dl-conn-rs.log`, or the folder set by
`DL_CONN_RS_DATA_DIR` in a test build.

## 13. Where to change what

| Change | Start here |
| --- | --- |
| A new command | `src/command.rs`, then `Session::execute` |
| A new screen or control | `src/ui/` and the `/add-ui-feature` skill |
| A setting | `src/settings.rs`, then the group and UI |
| A relay or block rule | `src/sdr.rs`, tests, then `Session::reconcile` |
| A counter or hold state | `src/monitor.rs` and `src/ui/home.rs` or `advanced.rs` |
| A report finding | `src/analysis.rs` |
| A log line | `src/log.rs` callers |
| An update rule | `src/update.rs` (pure), `src/update_win.rs` (thin) |
| A release step | `scripts/release.ps1`, `docs/release-checklist.md` |
| User docs | `README.md`, `docs/wiki`, then `publish-wiki.ps1` |
| The icon or banner | `scripts/make-icon.js`, `scripts/make-brand.ps1` |

## 14. Before you ship

- `scripts/check.ps1` passes.
- The update keys are rotated and backed up offline.
- The release assets include `update.txt`, `update.sig` and the source zip.
- The README and wiki match the current screens and keys.
- The screenshot suite looks right in both themes and at 600x540.
- The real exe opens, picks, blocks, clears and updates.
- A real reboot clears the block.
