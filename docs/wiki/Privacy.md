# Privacy

DayShift Resolver is a local app. It has no account, no telemetry, no analytics and no cloud sync.

## What it stores

In `%LOCALAPPDATA%\dl-conn-rs`:

- `settings.ini`: the settings you changed.
- `dl-conn-rs.log`: a capped log of what the app did, including errors and when picks changed.
- Update leftovers during an update: a `.new` file and a `.old` file beside the exe, removed on the
  next start.

Nothing is written to the registry, no service is installed, and no firewall rules are saved. The
active pick lives in Windows Filtering Platform filters until the PC restarts.

## What it reads

- Steam's relay API, to get the list of relay servers.
- The game's `console.log`, read with shared access, only for match detection and the connection
  check.
- Process names from `CreateToolhelp32Snapshot`, to tell whether the game, Steam or ExitLag is
  running.
- The Windows registry and Steam folders, to find the game's log.

It never opens a handle to the game process, reads or writes its memory, sends it input or console
commands, or changes its files or launch options.

## What leaves this PC

Only two hosts are contacted:

- Steam, for the relay list.
- GitHub, for an update check once at launch when `check_updates` is on, and for a download only
  when you choose to install an update.

There is no other network traffic from the app. ExitLag is separate software; its own network
traffic is governed by its own privacy policy.

## The log and reports

The log stays on this PC and is capped. The connection check parses the game's log and leaves out
Steam IDs and player names. If you attach the app's log to an issue, read it first and remove
anything you would rather not share.

## Administrator rights

The app runs as administrator because Windows Filtering Platform needs it. It does not use those
rights to inspect the game or other software. Links are opened through Explorer, so a browser does
not inherit admin rights.

## Removing your data

Clear the block, delete the exe and any update leftovers, and delete `%LOCALAPPDATA%\dl-conn-rs`.
Restart the PC to drop any filter that is still active.

## Reporting a security problem

Please use the private reporting link in the [security policy](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/blob/main/SECURITY.md),
not a public issue.


