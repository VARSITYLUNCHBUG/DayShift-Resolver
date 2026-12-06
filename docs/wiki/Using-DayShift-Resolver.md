# Using DayShift Resolver

<p align="center">
  <img src="images/home-dark.png" width="70%" alt="Home with nothing picked">
</p>

## The window at a glance

| Key | Page |
| --- | --- |
| `F1` | Help |
| `F2` | Settings |
| `F3` | Advanced: the connection check, diagnostics and technical settings |
| `` ` `` (backtick) | Console, on Advanced |
| `Esc` | Back to Home, or cancel a search |

The header holds the logo, the status pill and, after an update check, a small update pill. Home
has the server picker, one notice, and the direct ping, the game's last ping and the backup.

## Pick a server

1. Open DayShift Resolver.
2. On Home, click the server box. Sites are grouped by region. Type to narrow the list by city,
   code or region, then press Enter, or click a site. Esc cancels the search.

<p align="center">
  <img src="images/dropdown.png" width="62%" alt="Server dropdown grouped by region">
</p>

3. Start the game. If it's already running, Home says when a restart is needed, and
   **Connection details** on Advanced explains why.

The window title shows what's active, for example
`DayShift Resolver - Frankfurt (Germany) - 210 blocked`.

## Switch servers

You can pick a new server at any time, and the block changes at once. The game measures relay
pings only when it starts, and matchmaking uses that measurement, so the game only sees a new pick
after it restarts. Home says when a restart is needed, and **Connection details** on Advanced
explains what's left.

The values in **Connection details** mean:

| Connection Hold | Meaning |
| --- | --- |
| `In match` | A pick that closes this match's server waits for the match to end |
| `<server> after match` | You picked during a match. The switch happens when it ends |
| `Restart game` | The game measured before this pick. Restart only the game |
| `Next launch` | The game will measure your pick when it starts |
| `Ready` | The game measured your pick and no blocked server |
| `No log` | The game isn't writing its log, so a pick applies at once, even mid-match |

Keep `-condebug` in the game's launch options so the hold can see matches. The game starts its log
again on each launch, so the file only holds the current session.

Steam can stay open. The game does its own relay pinging, so restarting Steam doesn't help.

A pick made during a match waits, because switching would cut the match's relay. Home shows
**Cancel switch** and **Switch now** while it waits. `clear pending` cancels the wait, and
`set pick <server> --now` switches anyway. A solo hideout isn't a match, so a pick there applies at
once.

When the game has measured the pick, Home shows a **Ready** sticker. It's a one-off marker, not an
animation.

## Remove the block

Choose **No block - all servers** in the picker, press **Clear block** on Home, run `clear pick` in
the console, or restart the PC.

## Closing and reopening

Closing the window leaves the block on, unless `clear_on_exit` is set in [Settings](Settings).
Reopening the app reads the active pick back from Windows and carries on.

## Connection details

Home shows **Direct** once a server is picked, and **Game** when the game's log is set up. Direct is
a ping from this PC straight to your pick; the game's real path can differ, especially through a
routing tool, so this is not your in-game ping. The Game figure is the last one the game wrote to
its log, with the time, and is labelled **ExitLag** while ExitLag is running.

**Advanced** (F3) has the rest: the relay list, the backup, what's blocked, and the full explanation
of any notice. Hover a value there for what it means.

## Backup relay

Normally the game keeps a backup relay ready in case the main one fails. A strict pick blocks it,
so the connection depends on one relay.

To keep a failover route, name a second site. Both stay open and everything else is blocked:

```
set pick sgp --backup maa2
```

To use a backup with every pick, including dropdown choices, set `backup` on **Advanced**. Use
`--backup none` to skip it for one pick.

## Other server pickers

Don't run another server picker at the same time. Its firewall rules still apply, so it can block
the server you picked here.
