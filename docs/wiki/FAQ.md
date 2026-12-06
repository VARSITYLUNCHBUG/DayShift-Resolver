# FAQ

**Does this make my ping lower?**
No. It chooses which relay server the game can reach. It does not make any route faster. A better
ping comes from choosing a better server, or from a routing tool such as ExitLag.

**Is this cheating? Will it get me banned?**
It changes Windows firewall rules for this PC. It never touches the game, its memory, its files or
its input. It is not a game modification. Whether a tournament or community allows a chosen relay is
their rule, not something the app can decide.

**Do I need ExitLag?**
No. ExitLag is optional. If you use it, choose the same server in both.

**Do I need `-condebug`?**
Only for match detection and the Game ping. Blocking works without it. Without the log, a pick made
mid-match applies at once, and the Game row stays hidden.

**Why does the game need a restart after a pick?**
The game measures relay pings when it starts, and matchmaking uses that measurement. The block
changes immediately, but the game only sees it after a restart. Steam can stay open.

**Why is Direct different from my in-game ping?**
Direct is a plain ping from this PC. The game can take a different path, especially through
ExitLag. Direct is always labelled as not the game's ping. The Game or ExitLag row is the figure the
game wrote to its log.

**Does the block survive closing the app?**
Yes, unless **Remove the block when I close** is on. It also survives sleeping and reopening the
app, because the active pick is read back from Windows.

**Does the block survive a restart?**
No. The filters are not persistent, and Windows drops them at restart. That is the normal way to
clear everything.

**Can I use another server picker at the same time?**
No. Its firewall rules still apply and can block the server you chose here.

**Why does it ask for administrator rights?**
The Windows Filtering Platform, which holds the filters, requires them. The exe never opens the
game or reads its memory.

**Why does Windows warn about the exe?**
The exe is not code signed. Check the hash, then choose **More info** and **Run anyway**. See
[Installation](Installation).

**Does it send anything to a server?**
It asks Steam for the relay list and GitHub for updates. It has no telemetry and no account. See
[Privacy](Privacy).

**Does it work on Linux or on ARM Windows?**
No. The target is Windows 10 and 11, and Server 2016 and later, x64.

**What happens if Steam is offline?**
The app keeps retrying and never lifts an existing block. Home says Steam can't be reached, and the
relay list state is on Advanced.

**How do I remove it?**
Clear the block, delete the exe and any update leftovers, and delete `%LOCALAPPDATA%\dl-conn-rs`.
Restart the PC to clear any filter that is still on.

**Where do I report a problem?**
Open an [issue](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/issues) with your Windows version,
the app version, what you expected and what happened. Attach `dl-conn-rs.log` if you can.

