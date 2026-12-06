# Installation

## Requirements

- Windows 10 or 11, or Windows Server 2016 or later, 64-bit (x64).
- Administrator rights. Blocking uses the Windows Filtering Platform, which needs them.
- DirectX 12. If the PC has no usable GPU, such as a VM or a Remote Desktop session, the app falls
  back to the Windows software renderer.

Windows 7, 8.1 and Windows on ARM are not supported.

## Download

Open the [latest release](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/releases/latest). Each
release has these files:

| File | What it is |
| --- | --- |
| `DayShiftResolver.exe` | The app |
| `DayShiftResolver.exe.md5` | MD5 hash of the exe |
| `DayShiftResolver.exe.sha256` | SHA-256 hash of the exe |
| `update.txt` | The updater's signed manifest |
| `update.sig` | The manifest's signature |
| `DayShiftResolver-<version>-source.zip` | Source code for this release |
| `LICENSE.txt` | The MIT licence |
| `THIRD_PARTY_NOTICES.txt` | Licences of the Rust crates and fonts built into the exe |

You only need the exe and one hash file to run it.

## Verify the download

Open PowerShell in the download folder and run:

```
(Get-FileHash DayShiftResolver.exe -Algorithm MD5).Hash
Get-Content DayShiftResolver.exe.md5
```

The two values must match, ignoring case. If they don't, delete the exe and download it again.

MD5 catches a damaged or incomplete download. For a stronger check, compare SHA-256 the same way:

```
(Get-FileHash DayShiftResolver.exe -Algorithm SHA256).Hash
Get-Content DayShiftResolver.exe.sha256
```

Without PowerShell, `certutil -hashfile DayShiftResolver.exe MD5` in Command Prompt gives the same value.

## Run

There is no installer. Put `DayShiftResolver.exe` in any folder you can write and double-click it.
Accept the admin prompt.

The exe is not code signed, so Windows may say "Unknown publisher", or SmartScreen may stop it
with "Windows protected your PC". After you have checked the hash, choose **More info**, then
**Run anyway**.

Only one copy runs at a time. Starting it again brings the open window to the front.

The first launch opens a short setup screen: what the app does, optional match detection, and a
server to pick. You can skip it and finish later from Home.

## Update

The app looks for a newer version once at launch. When one is found, Home shows a notice and a pill
appears beside the logo. Nothing downloads until you choose **Details** on Advanced and run
`install update`. The app then closes, swaps itself for the new exe and starts again. Your block and
settings stay as they were.

You can also update by hand: close the app, replace the exe with the new one, and start it again.
Settings and the active block carry over. An exe that was updated in place may leave a
`DayShiftResolver.exe.old` beside it for one start; the app removes it.

## Remove

1. Choose **Clear block** on Home, or restart the PC later to clear any block.
2. Delete the exe, and any `.old` or `.new` file beside it.
3. Delete `%LOCALAPPDATA%\dl-conn-rs`, which holds `settings.ini` and `dl-conn-rs.log`. The folder
   keeps the app's earlier name.

DayShift Resolver writes nothing else: no registry keys, no services and no saved firewall rules.

If you run the app as a standard user by entering an administrator's password, the folder is in
that administrator's profile instead.

