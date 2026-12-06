# Updates

DayShift Resolver checks for a newer version once at launch, when `check_updates` is on. You can
also run `check update` in the console at any time. `show update` says what the last check found.

When an update is found, Home shows a notice and a small pill appears beside the logo. Nothing is
downloaded until you choose **Details**, then run `install update` on Advanced.

## What an update checks

- The manifest's signature must match one of two public keys built into the app. One is an offline
  backup, so a lost key can be replaced without breaking installed copies.
- The version must be higher than the one running.
- The downloaded exe's size and SHA-256 must match the signed manifest.
- No match may be running, no pick may be waiting, and a running game must be visible to match
  detection, because the app closes while it swaps itself.
- The folder holding the exe must be writable.

If any of these fails, nothing is replaced.

## What happens on install

1. The new exe is downloaded beside the running one as `DayShiftResolver.exe.new`.
2. The running exe is renamed to `DayShiftResolver.exe.old`.
3. The new exe is put in its place and started. It inherits administrator rights.
4. The old app closes without running `clear_on_exit`, so the block stays on.
5. The new copy removes the `.old` file on its first frame.

If the swap fails part way, the old exe is put back. If the folder is read-only, the app says so
and you can download the release by hand instead.

## Downloading by hand

Close the app, replace the exe with the new one from the
[latest release](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/releases/latest), and start it.
Settings and the active block carry over.

## Version 0.2.x

Copies older than 1.0.0 don't have the updater, so download 1.0.0 by hand once. From then on the
app can update itself.

