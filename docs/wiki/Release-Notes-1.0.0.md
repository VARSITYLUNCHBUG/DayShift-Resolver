# Release notes: 1.0.0

DayShift Resolver 1.0.0 is the first release for every Deadlock player, not just for developers.

## New look

- Home is now one clear screen: the server picker, one notice, and the Direct and Game pings.
- Advanced (F3) holds the connection details, the connection check, the full report, diagnostics,
  the technical settings and the console.
- Help, Settings and the first run were rewritten for players rather than developers.
- The DayShift mark, colours and type are used in the window, the app icon, this wiki and the
  README.
- Light and dark themes, with System as the default.

## New setup

- A three-step first run: what the app does, optional match detection, and a server to pick. It can
  be skipped.
- The setup screen copies the Steam launch options; it never edits them.

## New updater

- Checks for a newer version once at launch, or with `check update`.
- Shows a notice and a header pill; nothing downloads until you choose to install.
- Verifies a signed manifest, the version, the size and the SHA-256 before replacing the exe.
- Refuses while a match is running, while a pick is waiting, when a running game's log can't be
  seen, or when the folder is read-only.
- The block stays on through the update.

## Fixes

- A partial relay fetch never shrinks or lifts an existing block.
- A failed pick or clear leaves the previous block in place.
- Filter counts are repaired when filters are removed behind the app's back.
- A firewall query error is no longer read as "no block".
- The block stamp is stable across builds.
- Log timestamps include the date, the report handles midnight, and the last values are clearer.
- The admin exe loads DLLs only from System32 and ships with company and copyright details.
- The release build fails on machine paths, test hooks or an outdated notices file.

## Upgrade

Copies older than 1.0.0 have no updater. Download 1.0.0 by hand once, replace the exe, and start it.
Settings and the block carry over. The data folder keeps its earlier `dl-conn-rs` name.

## Known limits

- The exe is not code signed. Windows may show "Unknown publisher" or SmartScreen. Check the hash
  and choose **More info**, **Run anyway**.
- A public 1.0.0 to 1.0.1 update has not run yet, though the local signed update path is tested.
- A private lobby can be hosted on a blocked server and fail to connect. Leave and create it again.
- Not yet checked on Windows 11, older Windows 10, a no-GPU machine, or at 150% and 200% scaling.
- The game only measures relays at startup, so a server switch needs a game restart.
