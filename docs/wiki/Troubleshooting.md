# Troubleshooting

**Windows says "Unknown publisher" or "Windows protected your PC".**
The exe isn't code signed. Check the hash as shown in [Installation](Installation), then choose
**More info** and **Run anyway**.

**The window is blank or fails to draw.**
The app falls back to the software renderer if DirectX 12 fails. To force it, set the environment
variable `DL_CONN_RS_RENDERER=software` before starting the app. `dl-conn-rs.log` shows which
renderer was used on its `renderer:` line.

**The game still connects to another server.**
The game measures relay pings only when it starts, so restart the game after picking. Steam can
stay open. Home says when a restart is needed, and **Connection details** on Advanced explains why.
Close any other server picker. Then follow [Testing your setup](Testing-Your-Setup) and read the
findings on Advanced (F3).

**I picked a server and nothing changed.**
If you picked during a match, the switch waits for the match to end. Home says so, with **Cancel switch** and **Switch now**.

**A pick cut my match.**
**Connection details** shows `No log` when the game isn't writing its log, and then a pick can't
wait for the match. Keep `-condebug` in the game's launch options.

**The window draws in the wrong place after a fullscreen game starts.**
The app redraws when Windows reports a display change. If part of the window still looks wrong,
move the window or hover over it to redraw it, and report it with `dl-conn-rs.log`.

**A custom game won't connect.**
A private lobby can be hosted on a server you blocked. Leave and create the lobby again, or choose
**No block** for custom games.

**Advanced says the log wasn't found or is empty.**
Add `-condebug -lognetapi` to the game's launch options and start the game again. If Steam or the
game is in an unusual folder, set `log_path` in [Settings](Settings).

**The Direct ping doesn't match the game.**
That's expected. Direct is a plain ping from this PC, which can take a different path from the
game, especially through ExitLag. Use the Game row or the connection check for the game's figure.

**A single Direct ping fails.**
Single misses are common on some connections and are not a sign of a block. The counter keeps the
last value for two missed pings.

**How do I undo everything?**
Choose **Clear block** on Home, or restart the PC. Filters never survive a restart.

**Can I see the filters?**
From an admin Command Prompt, run `netsh wfp show state file=wfp.xml` and search `wfp.xml` for
`dl-conn-rs`, the name the filters carry.

**Where are the settings and log?**
`%LOCALAPPDATA%\dl-conn-rs`. The log is capped at 1 MB.

**The update won't install.**
An update waits for a match to end, for a waiting pick to apply, or for a running game whose log
can't be seen, because the app closes while it swaps itself. It also refuses when its folder is
read-only. The message says which one applies; **Details** on Home opens Advanced, where you can
run `install update` again. If it says no update is ready, run `check update` first.

**An update closed the app and it didn't come back.**
Look beside the exe for `DayShiftResolver.exe.new` or `.old`. Start the exe by hand; a leftover
`.old` means the new copy didn't start, so download the release again. The block is unchanged
throughout.

## Reporting a problem

Open an [issue](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/issues) with your Windows version,
the app version from the exe's Properties, what you expected and what happened. Attach
`dl-conn-rs.log` if you can, after checking it for anything you'd rather not share.


