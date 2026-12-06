<p align="center">
  <img src="docs/wiki/images/banner.png" alt="DayShift Resolver" width="100%">
</p>

<p align="center">
  <b>Pick one Steam relay server. Block the rest.</b><br>
  Windows 10 and 11 | Free and open source | MIT
</p>

DayShift Resolver chooses which Steam relay servers your game can reach. Pick the server you want,
and every other relay is blocked until you pick again or restart the PC. It works with or without
ExitLag, and it never touches the game's files or memory.

Full documentation is in the [wiki](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki).
New users start at [Installation](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Installation),
then [First run](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/First-Run).

<p align="center">
  <img src="docs/wiki/images/home-ready.png" width="47%" alt="Home showing the Direct and ExitLag pings">
  <img src="docs/wiki/images/advanced.png" width="47%" alt="Advanced showing connection details and findings">
</p>

## What it does

- **Home is simple.** Pick a server, see whether the block is on, and see the Direct ping and, when
  the game's log is set up, the game's last ping.
- **Every detail is on Advanced.** The relay list, what's blocked, the full connection check,
  diagnostics and technical settings live there, behind one key.
- **The block is temporary.** It ends when you pick again, remove it, or restart the PC. Closing the
  app keeps it on.

DayShift Resolver only chooses which relays the game can reach. It does not make any route faster.

## Requirements

- Windows 10 or 11, or Windows Server 2016 or later, 64-bit (x64).
- Administrator rights. The app asks for them when it starts.
- DirectX 12. A PC with no usable GPU falls back to the Windows software renderer.

Windows 7, 8.1 and Windows on ARM are not supported.

## Download and verify

1. Open the [latest release](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/releases/latest).
2. Download `DayShiftResolver.exe` and `DayShiftResolver.exe.md5`.
3. In PowerShell, in the download folder:

   ```
   (Get-FileHash DayShiftResolver.exe -Algorithm MD5).Hash
   Get-Content DayShiftResolver.exe.md5
   ```

   The two values must match, ignoring case. A `.sha256` file is provided for a stronger check.

There is no installer. Put the exe anywhere you can write and run it.

The exe is not code signed, so Windows may show "Unknown publisher", or SmartScreen may stop it.
After checking the hash, choose **More info**, then **Run anyway**.

## First run

On a new PC the app opens one skippable screen in three steps: what it does, optional match
detection, and a server to pick.

Match detection only needs the game's log. The screen copies the launch options for you:

1. In Steam, open your Library.
2. Right-click Deadlock and choose **Properties**.
3. Under **Launch Options**, add `-condebug -lognetapi`.
4. Close the window, then start the game.

The app never edits the game's files or launch options.

## Quick start

1. Run `DayShiftResolver.exe` and accept the admin prompt.
2. On **Home**, choose a server. Type to search by city, code or region, then press Enter.
3. Start the game. If it was already running, restart it so it measures the new server.

Home shows **Direct** (a ping from this PC) and, when the log is set up, **Game** (the last ping the
game wrote, with its time). Pending switches show **Cancel switch** and **Switch now**.

The window title shows the active pick. Choose **No block - all servers**, or **Clear block**, to
remove it. Closing the app leaves the block on, and reopening the app picks up where you left off.

## The window

| Key | Page |
| --- | --- |
| `F1` | Help: setup, testing in a custom game, reading the results |
| `F2` | Settings: remove the block on close, theme, updates, About |
| `F3` | Advanced: connection details, the connection check, diagnostics and technical settings |
| `` ` `` | Console, on Advanced |
| `Esc` | Back to Home, or cancel a search |

Keys work while the window has focus. They are not global hotkeys.

**Home** is the headline, the server picker, one notice, and the Direct and Game pings.
**Advanced** has everything else: the relay list, Connection Hold, the backup, what's blocked, the
full explanation of the current notice, the log findings, the full report, technical settings and
the console.

## Switching servers

You can pick a new server at any time, and the block changes at once. The game measures relay pings
only when it starts, and matchmaking uses that measurement, so the game only sees a new pick after
it restarts. Home says when a restart is needed, and Advanced explains why.

- Only the game needs restarting. Steam can stay open.
- A pick made during a match waits for the match to end. Home shows **Cancel switch** and
  **Switch now** while it waits.
- With ExitLag, choose the same server in ExitLag too.

Don't run another server picker at the same time. Its firewall rules still apply and can block the
server you picked.

## Backup relay

A strict pick removes the backup relay the game normally keeps, so the connection depends on one
relay. To keep a failover, name a second site:

```
set pick sgp --backup maa2
```

Or set a default backup on **Advanced**. Use `--backup none` to skip it for one pick.

## Settings

Press **F2** for the plain settings. Technical settings are on **F3**. Every setting also works
with `set config <key> <value>` in the console.

**F2:**

| Key | Values | Default | Effect |
| --- | --- | --- | --- |
| `clear_on_exit` | `on`, `off` | `off` | Remove the block when the app closes |
| `theme` | `dark`, `light`, `system` | `system` | Dark, Light, or follow Windows |
| `check_updates` | `on`, `off` | `on` | Look for a newer version once at launch |

**F3, under Technical:**

| Key | Values | Default | Effect |
| --- | --- | --- | --- |
| `backup` | `none` or a server | `none` | Default failover server for each new pick |
| `hold_in_game` | `on`, `off` | `off` | Delay background filter rewrites while a game runs |
| `ping_every` | `0` to `300` s | `5` | Direct counter interval. `0` stops all ping traffic |
| `refresh_minutes` | `0`, or `5` to `1440` | `5` | Relay list refresh. `0` is manual |
| `report_every` | `1` to `3600` s | `5` | Console report interval |
| `report_on_open` | `on`, `off` | `off` | Start the report when the console opens |
| `log_path` | `auto` or a path | `auto` | Game log to read. `auto` finds Deadlock's |

No setting lowers ping beyond choosing a route.

## Updates

The app checks for a newer version once at launch, or when you run `check update`. A found update
shows a notice and a pill beside the logo. Nothing downloads until you choose **Details**, then run
`install update` on Advanced. The app closes, the new exe starts itself, and the block stays on.

An update is accepted only when its manifest carries a signature from one of the app's own keys,
matches the exe's size and SHA-256, and names a higher version. See [Updates](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Updates).

## Privacy and files

Settings and a capped log are stored in `%LOCALAPPDATA%\dl-conn-rs`. The only network hosts the app
asks are Steam's relay API and GitHub. There is no telemetry, no account and no cloud sync. See
[Privacy](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Privacy).

An update may briefly leave `.new` and `.old` files beside the exe, and removes them on the next
start. To remove the app, delete the exe, any leftover update files, and that data folder. Restart
the PC to clear any block.

## How it works

DayShift Resolver fetches Steam's relay lists, then adds one Windows Filtering Platform (WFP) filter
for each relay site except your pick. Filters are checked once per connection, not per packet, and
are not persistent, so Windows drops them at restart. A failed fetch or bad data never lifts a
block. See [How blocking works](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/How-Blocking-Works).

## Build from source

Needs the Rust toolchain selected by `rust-toolchain.toml` and the Visual Studio C++ build tools.

```
git clone https://github.com/VARSITYLUNCHBUG/DayShift-Resolver.git
cd dl-conn-rs
cargo build --release
```

The exe is `target\release\DayShiftResolver.exe`. Run the tests with `cargo test`. See
[Building from source](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Building-from-Source)
for the release build, update keys, checks and live tests.

## Documentation

- [First run](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/First-Run)
- [Using DayShift Resolver](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Using-DayShift-Resolver)
- [The window](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/The-Window)
- [Testing your setup](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Testing-Your-Setup)
- [Settings](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Settings)
- [Updates](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Updates)
- [Console commands](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Console-Commands)
- [FAQ](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/FAQ)
- [Troubleshooting](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Troubleshooting)
- [Glossary](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/wiki/Glossary)

## Security

Please report vulnerabilities privately, not in a public issue. See [SECURITY.md](SECURITY.md).
The app runs as administrator, so reports about path handling, the updater, named objects or the
WFP block are especially welcome.

## Licence

MIT. See [LICENSE](LICENSE). Third-party crate and font licences ship with each release in
`THIRD_PARTY_NOTICES.txt`.

