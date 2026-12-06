# DayShift Resolver

Pick one Steam relay server and block all the others, so your game can only connect through the
server you chose. The block lasts until you pick again or restart the PC. Works with or without
ExitLag.

DayShift Resolver chooses which relays the game can reach. It does not make any route faster.

Full documentation is in the [wiki](https://github.com/VARSITYLUNCHBUG/dl-conn-rs/wiki).

## Requirements

- Windows 10 or 11, or Windows Server 2016 or later, 64-bit (x64).
- Administrator rights. The app asks for them when it starts.
- DirectX 12. A PC with no usable GPU falls back to the Windows software renderer.

Windows 7, 8.1 and Windows on ARM are not supported.

## Download and verify

1. Open the [latest release](https://github.com/VARSITYLUNCHBUG/dl-conn-rs/releases/latest).
2. Download `DayShiftResolver.exe` and `DayShiftResolver.exe.md5`.
3. Check the file matches. In PowerShell, in the download folder:

   ```
   (Get-FileHash DayShiftResolver.exe -Algorithm MD5).Hash
   Get-Content DayShiftResolver.exe.md5
   ```

   The two values must match, ignoring case. A `.sha256` file is also provided for a stronger check.

There is no installer. Put the exe anywhere you can write, and run it.

The exe is not code signed, so Windows may show "Unknown publisher" or a SmartScreen warning. Choose
**More info**, then **Run anyway**, after you have checked the hash.

## First run

On a new PC the app opens one skippable screen in three steps: what it does, optional match
detection, and a server to pick. Match detection only needs the launch options below, and the
screen copies them for you. It never edits the game's files or launch options.

1. In Steam, open your Library.
2. Right-click Deadlock and choose Properties.
3. Under Launch Options, add `-condebug -lognetapi`.
4. Close the window, then start the game.

## Quick start

1. Run `DayShiftResolver.exe` and accept the admin prompt.
2. On **Home**, choose a server from the dropdown. Type to search by city, code or region, then
   press Enter.
3. Start the game. If it's already running, the **Connection Hold** row says whether it needs a
   restart.

The window title shows the active pick. Choose **No block - all servers**, or the **Clear block**
button, to remove it. Closing the app leaves the block on, and reopening the app picks up where you
left off.

## Switching servers

You can pick a new server at any time, and the block changes at once. The game measures relay pings
only when it starts, though, and matchmaking uses that measurement. So the game only sees a new pick
after it restarts. The **Connection Hold** row says when that's needed, and when the game has
measured your pick.

- Only the game needs restarting. Steam can stay open, because the game does its own relay pinging.
- A pick made during a match waits for the match to end, so the switch doesn't cut it. Home shows
  **Switch now** and **Cancel** while it waits.
- With ExitLag, choose the same server in ExitLag too.

Don't run another server picker at the same time. Its firewall rules still apply and can block the
server you picked.

## The window

| Key | Page |
| --- | --- |
| `F1` | Help: launch options, testing in a custom game, reading the results |
| `F2` | Settings: how it plays, the theme, updates, About |
| `F3` | Advanced: the connection check, diagnostics and technical settings |
| `` ` `` | Console, on Advanced |
| `Esc` | Back to Home, or cancel a search |

Keys work while the window has focus. They are not global hotkeys.

Home lists the direct ping, the game's last ping and the backup. Direct is a ping from this PC, not
your in-game ping; the row says so. The game's figure is the last one it wrote, and needs
`-condebug`. It reads **ExitLag** while ExitLag is running.

## Backup relay

A strict pick removes the backup relay the game normally keeps, so the connection depends on one
relay. To keep a failover, name a second site: `set pick sgp --backup maa2`, or set a default
backup in **Settings**.

## Settings

Press **F2**, or use `set config <key> <value>` in the console. Technical settings are on **F3**.

| Key | Values | Default | Effect |
| --- | --- | --- | --- |
| `backup` | `none` or a server | `none` | Default failover server for each new pick |
| `hold_in_game` | `on`, `off` | `off` | Delay background filter rewrites while a game runs |
| `clear_on_exit` | `on`, `off` | `off` | Remove the block when the app closes |
| `theme` | `dark`, `light`, `system` | `system` | Dark, Light, or follow Windows |
| `check_updates` | `on`, `off` | `on` | Look for a newer version once at launch |
| `ping_every` | `0` to `300` s | `5` | Direct counter interval. `0` stops all ping traffic |
| `refresh_minutes` | `0`, or `5` to `1440` | `5` | Relay list refresh. `0` is manual |
| `report_every` | `1` to `3600` s | `5` | Console report interval |
| `report_on_open` | `on`, `off` | `off` | Start the report when the console opens |
| `log_path` | `auto` or a path | `auto` | Game log to read. `auto` finds Deadlock's |

## Updates

The app checks for a newer version once at launch, or when you run `check update`. A found update
shows a notice and a pill beside the logo. Nothing downloads until you choose **Details**, then run
`install update` on Advanced. The app closes, the new exe starts itself, and the block stays on.

An update is only accepted when its manifest carries a signature from one of the app's own keys,
matches the exe's size and SHA-256, and names a higher version.

## Files and removal

Settings and a capped log are stored in `%LOCALAPPDATA%\dl-conn-rs`. An update may briefly leave
`.new` and `.old` files beside the exe, and removes them on the next start. No firewall rules are
saved. To remove the app, delete the exe and that folder. Restart the PC to clear any block.

## How it works

DayShift Resolver fetches Steam's relay lists, then adds one Windows Filtering Platform (WFP) filter
for each relay site except your pick. Filters are checked once per connection, not per packet, and
are not persistent, so Windows drops them at restart. A failed fetch or bad data never lifts a
block. The only network hosts it asks are Steam and GitHub.
See [How blocking works](https://github.com/VARSITYLUNCHBUG/dl-conn-rs/wiki/How-Blocking-Works).

## Build from source

Needs the Rust toolchain (stable, MSVC target) and the Visual Studio C++ build tools.

```
git clone https://github.com/VARSITYLUNCHBUG/dl-conn-rs.git
cd dl-conn-rs
cargo build --release
```

The exe is `target\release\DayShiftResolver.exe`. Run the tests with `cargo test`. See
[Building from source](https://github.com/VARSITYLUNCHBUG/dl-conn-rs/wiki/Building-from-Source)
for the release build, update keys, checks and live tests.

## Licence

MIT. See [LICENSE](LICENSE). Third-party crate and font licences ship with each release in
`THIRD_PARTY_NOTICES.txt`.
