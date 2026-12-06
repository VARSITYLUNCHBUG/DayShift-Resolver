# The window

There are four screens and one console. Home is for playing; everything else is for setting up,
checking or diagnosing.

| Key | Screen |
| --- | --- |
| `F1` | Help |
| `F2` | Settings |
| `F3` | Advanced |
| `` ` `` | Console, on Advanced |
| `Esc` | Back to Home, or cancel a search |

Keys work while the window has focus. They are not global hotkeys.

## Home

<p align="center">
  <img src="images/home-ready.png" width="70%" alt="Home with a server picked and both pings">
</p>

Home shows only what a player needs:

- The status pill, top right: All servers open, Block on, Offline or Block error.
- A headline such as **Locked to Frankfurt**.
- The server picker. Type to search, or click the chevron for the full list.
- **Clear block**, once a server is picked.
- One notice, when something needs you: restart the game, a waiting switch, a found update, a
  failed change, or Steam being unreachable.
- **Direct** and, when the game's log is set up, **Game** or **ExitLag**.
- Two short lines: restart the game after picking, and how long the block lasts.
- A **Ready** sticker once the game has measured the pick.

### Direct and Game

**Direct** is a ping from this PC straight to your pick. A game's real path can differ, especially
through ExitLag, so it is labelled **this PC, not your game ping**. It reads **Measuring** until the
first reply.

**Game** is the last figure the game wrote to its own log, with the time it was written. It is not a
live counter; the game only logs it when it measures or connects. While ExitLag is running the row
is labelled **ExitLag**. The row only appears when the log is found. Without `-condebug` it stays
hidden.

### The notice

Only one notice is shown at a time, in this order: a failed change, Steam offline, a picked server
that left Steam's list, a waiting switch, a needed game restart, a found update, then missing match
detection. The full explanation is always the first block on Advanced.

**Cancel switch** keeps the current match; **Switch now** applies the waiting pick immediately.

## Advanced

<p align="center">
  <img src="images/advanced.png" width="70%" alt="Advanced with connection details and the connection check">
</p>

Advanced is one page with one scrollbar. Every section is open.

- **Connection details**: the current notice in full, the relay list state, Direct, Game/ExitLag,
  Connection Hold, the backup, and how many relays and sites are blocked. Hover a value for an
  explanation.
- **Connection check**: findings from the game's log, each marked `OK`, `CHECK` or `NOTE`. Use
  **Re-run** after a match and **Copy** to copy the whole report.
- **Diagnostics**: Routes, Ping relays, Processes, Data folder and Releases. Each runs the same
  command as the console.
- **Full report**: the complete text the check read, always expanded.
- **Technical**: the technical settings.
- **Console**: the live log and prompt, opened with the backtick key or the Console button.

The console log has its own scroll, because it is a live stream. The page itself has one outer
scroll.

## Help

<p align="center">
  <img src="images/help.png" width="62%" alt="Help page">
</p>

Help covers setup, testing in a custom game, the report marks, what the numbers mean, ExitLag and
the keys. It never changes anything.

## Settings

<p align="center">
  <img src="images/settings.png" width="62%" alt="Settings page">
</p>

Settings has three plain items and About:

- **Remove the block when I close**
- **Theme**: Dark, Light or System
- **Check for updates**

Backup and filter behaviour are under **Advanced > Technical**. See [Settings](Settings).

## Console

The console is a live log with a prompt. It accepts the same commands the buttons run. See
[Console commands](Console-Commands).
