# Security

DayShift Resolver runs as administrator and changes Windows firewall rules, so security reports are
welcome and taken seriously.

## Reporting a vulnerability

Please do not open a public issue for a security problem. Use GitHub's private vulnerability
reporting:

https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/security/advisories/new

Include:

- The version from the exe's Properties, or the version beside the logo in the About section.
- Your Windows version and whether it is elevated.
- Steps to reproduce, and the impact you expect.
- Any relevant part of `dl-conn-rs.log`, after removing anything you would rather not share.

I aim to acknowledge a report within 7 days and to agree a disclosure date after a fix is ready.
Please give me a chance to ship a fix before publishing details.

## Supported versions

The latest 1.0.x release receives security fixes. Older 0.2.x copies have no updater and should be
replaced by hand.

## Scope

In scope:

- The app, its updater, installer-free distribution and release files.
- The Windows Filtering Platform rules it creates.
- The local data folder, settings, log and update files.
- Anything that lets a non-administrator influence the elevated app, or lets a network attacker
  change the relay list or an update.

Out of scope:

- Problems that require an administrator to run arbitrary code or change the app's files. An
  administrator can already do anything on the PC.
- The game, Steam, ExitLag or another server picker.
- SmartScreen or "Unknown publisher" warnings caused by the exe not being Authenticode signed.
  These are known and documented.
- Availability of Steam, GitHub or a relay server.

## What the app is designed to do

- It reads Steam's relay list over HTTPS and writes WFP filters for the relays outside the pick.
- It reads the game's log with shared access for match detection and the connection check.
- It checks GitHub for an update once at launch when `check_updates` is on. An update must carry a
  manifest signed by a key in `PUBLIC_KEYS`, match the exe's size and SHA-256, and name a higher
  version.
- It never opens the game, reads or writes its memory, injects into it, sends it input, or edits its
  files or launch options.
- It has no telemetry, no account and no cloud sync.

See the wiki's Privacy page for what is stored and sent.

