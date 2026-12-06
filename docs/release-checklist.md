# Release checklist

Automated checks can't reach everything. Run these before giving a build to other people, and write
down what you ran it on.

## Build

- [ ] `scripts/check.ps1` passes.
- [ ] `scripts/release.ps1` builds, signs `update.txt`, and reports no machine paths.
- [ ] `dist\DayShiftResolver.exe` shows the right version and icon under Properties.
- [ ] Signed, or you've accepted that users will see "Unknown publisher" and SmartScreen warnings.
- [ ] `dist` holds `THIRD_PARTY_NOTICES.txt`, `LICENSE.txt`, the `.md5` and `.sha256` files,
      `update.txt`, `update.sig` and the source zip, and all of them are attached to the GitHub
      release.
- [ ] `THIRD_PARTY_NOTICES.txt` includes the Figtree, Bricolage Grotesque and Barlow Condensed
      licences, because the fonts are embedded in the exe.

## Update

- [ ] The release was signed with the active key, and `release.ps1` accepted it against
      `PUBLIC_KEYS` in `src/update.rs`.
- [ ] Both private keys are backed up offline, and the password isn't in this repo. A 1.0.1 update
      must use the same active key as 1.0.0.
- [ ] A local 1.0.0 to 1.0.1 update works under `test-hooks`: found, downloaded, signature checked,
      exe swapped, new version shown, block still on, `.old` removed.
- [ ] The update refuses during a match, with a waiting pick, a running game without a visible log,
      and from a read-only folder, and says which applies.
- [ ] A real 1.0.0 to 1.0.1 update from GitHub works after launch.
- [ ] A bad signature, a wrong size, a wrong hash, the same version and an older version are all
      refused, using a throwaway key.
- [ ] No SmartScreen or UAC prompt appears for the new exe an update started, once the old one had
      admin rights.

## The window

- [ ] The first run appears on a clean profile, all three steps work, and **Skip setup** is enough.
- [ ] Home, Help, Settings and Advanced draw in both themes, at 100%, 150% and 200% scaling.
- [ ] Every screen stops repainting when idle, including a dropped-down list and the console.
- [ ] Keyboard focus stays in the picker, the console and the first run.
- [ ] No glyphs are missing with the embedded fonts; screenshot every screen in both themes.

## Deploy

- [ ] The release branch is pushed and reviewed.
- [ ] `publish-wiki.ps1` has pushed `docs/wiki`, including `images/`.
- [ ] The release attachments are `DayShiftResolver.exe`, both hashes, `update.txt`, `update.sig`,
      `LICENSE.txt`, `THIRD_PARTY_NOTICES.txt` and the source zip.
- [ ] The release is marked latest, so `releases/latest/download/update.txt` resolves.
- [ ] The README banner and screenshots render from `docs/wiki/images/`.
- [ ] The wiki Home, Installation, First run and The window links all open.
- [ ] The repository social preview is uploaded from `docs/social-preview.png` (1280x640).

## Windows versions

The target is Windows 10 and 11, and Server 2016 and later, x64 only. On each one you can reach, open
the app, pick a server, check the block with `ping`, open each page, and restart to confirm the block
is gone.

- [ ] Windows 11
- [ ] Early Windows 10 (1607 or 1809 LTSC)
- [ ] Windows Server 2016 or later
- [ ] A non-English Windows, then read a real game log on Advanced. The log format is unconfirmed
      there.
- [ ] Windows on ARM isn't a target. Note what happens if you have one.

## Machines unlike this one

- [ ] A clean PC or Windows Sandbox: no Steam, no ExitLag, no game. It should open, finish or skip
      the first run, pick and block, and Advanced should explain that Steam wasn't found.
- [ ] Steam in a non-default folder, and a game in a second library.
- [ ] A user name with non-English letters.
- [ ] A standard user elevating with an administrator's password. Settings then belong to that
      administrator, and Steam should still be found.
- [ ] No usable GPU: a VM with no 3D, or Remote Desktop. The software renderer should take over, which
      `dl-conn-rs.log` shows on its `renderer:` line. `DL_CONN_RS_RENDERER=software` forces it for a
      quick check.
- [ ] Light and dark mode, with the theme set to `system`, changed while the app is open.

## Things only time or a real game can prove

- [ ] A real reboot clears the block.
- [ ] Sleep and resume, with a pick on.
- [ ] Starting offline, then going online.
- [ ] Filters removed by hand come back at the next refresh.
- [ ] A custom game: `Relays: 1 valid` and a primary on the pick on Advanced.
- [ ] A real match, with and without ExitLag.
- [ ] The Game row during a boosted match says `ExitLag`, and without ExitLag says `Game`.
- [ ] `--backup` and the default backup setting keep a failover relay in the game.
- [ ] `hold_in_game` during a real relay list change.
- [ ] No visible effect on the game's frame rate with the window open beside it.
