# Glossary

**Backup relay**
The second relay the game keeps ready in case the main one fails. A strict pick blocks it. A backup
setting keeps a second site open so failover still works.

**Block**
The Windows Filtering Platform filters that refuse traffic to every relay except the open ones. The
block is the whole set, not one filter.

**Connection Hold**
The app's name for what a switch still needs: a match to end, a game restart, a launch, or nothing.
On Home it appears as a notice; on Advanced as the Connection Hold row.

**Direct ping**
A ping from this PC straight to the selected server. It is not the game's ping, because the game can
take a different path.

**ExitLag**
Optional routing software. It can tunnel the game's traffic. DayShift Resolver still blocks the
game's traffic to blocked relays before the tunnel. Choose the same server in both.

**Game ping**
The last relay ping the game wrote to its own log, with the time. It is not live; the game only
writes it when it measures or connects.

**Pick**
The server you chose. It is recovered from the WFP filters when the app reopens.

**Pending pick**
A pick made during a match. It waits for the match to end unless you choose **Switch now**.

**Relay**
A Valve server that carries game traffic. Relays are grouped into sites or servers by city and code.

**Relay list**
Steam's list of relay servers and their addresses. It is fetched from Steam and refreshed in the
background. A stale list still blocks everything it knows about.

**SDR**
Steam Datagram Relay, Valve's relay network. The game measures SDR relays when it starts.

**Site / server**
A group of relays in one place, such as `fra` or Singapore. The picker lists these.

**Strict**
A pick with no backup. Only one site is open, so the game has no failover relay.

**WFP**
Windows Filtering Platform. It holds the filters, once per connection, outside the game.
