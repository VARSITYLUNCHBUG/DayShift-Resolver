# Console commands

Press the backtick key to open or close the console, which lives on Advanced. It's mainly a live log,
with a prompt at the bottom. Everything the app does is a `verb noun [options]` command, and the dropdown runs the same
commands, so its choices show up in the log too.

`start report` repeats a report every 5 seconds by default. It shows processes, the pick, relay
latency and routes, and any traffic stopped by the block. `stop report` or closing the console ends
it. Turn on `report_on_open` to start it whenever the console opens.

## Commands

| Command | Effect |
| --- | --- |
| `help [verb [noun]]` | List commands, or explain one |
| `list servers [--filter <text>]` | List relay sites you can pick |
| `list relays [<server>]` | List relay addresses, for all sites or one |
| `show status` | Show the pick, what's blocked and connection state |
| `set pick <server> [--backup <server>] [--now]` | Block every relay except this server's. Mid-match, waits for the match to end |
| `clear pick` | Remove the block so all servers are open |
| `clear pending` | Drop a pick that's waiting for the match to end |
| `apply pending` | Switch to the waiting pick now, even though it cuts the match |
| `refresh relays` | Fetch relay lists from Steam now |
| `show routes [<server>]` | Show the interface and gateway to each relay |
| `ping relays [<server>]` | Measure latency to each relay |
| `show processes` | Show running game, Steam and ExitLag processes |
| `show report` | Print processes, pick, relays and blocked traffic once |
| `start report [--every <secs>]` | Repeat the report and collect blocked traffic |
| `stop report` | Stop repeating the report |
| `toggle console` | Show or hide the console. Hiding it stops the report |
| `clear screen` | Clear the console |
| `show config` | Show every setting and what it does |
| `set config <key> <value>` | Change a setting and save it |
| `clear config [<key>]` | Put one setting, or all of them, back to the default |
| `analyze log` | Read the game's log and report on its relay connections |
| `show guide` | Show how to test a connection, step by step |
| `show setup` | Show what match detection still needs |
| `show about` | Show the version and licence |
| `show notices` | Print the licences of the code and fonts this app is built from |
| `check update` | Look for a newer version |
| `show update` | Say what the last update check found |
| `install update` | Download and install a found update, then restart the app |
| `open folder data` | Open the folder with the settings and log |
| `open link <releases\|wiki>` | Open the releases page or the wiki in your browser |
| `quit` | Close the app. Blocks stay on until reboot or the next pick |

## Prompt keys

| Key | Effect |
| --- | --- |
| `Tab` | Complete a word. A second `Tab` lists the options |
| `?` | Explain what you've typed so far |
| `Up` / `Down` | Command history |
| `Esc` | Clear the line, then go back to Home |
| `` ` `` | Close the console |

Servers complete by code or by name, so `set pick frank` then `Tab` offers the Frankfurt sites.

## Examples

```
list servers --filter japan
set pick fra
set pick sgp --backup maa2
ping relays fra
clear pick
```

