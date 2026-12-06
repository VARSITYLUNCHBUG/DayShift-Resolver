# Release notes: 1.0.1

1.0.1 is a security update. Everyone on 1.0.0 should install it. The updater on 1.0.0 will find it
at the next launch.

## Fixed

- **Network and device log paths.** A game log path, or a Steam library path, could point at a UNC
  share and make the administrator process authenticate over SMB. It could also point at a device.
  Both are now refused. Only a normal file on a fixed, removable or RAM disk is accepted, and links
  and junctions are refused.
- **Single-copy objects.** The mutex and the second-launch event now have an administrator-only
  security descriptor. A failed create stops the app instead of continuing with no lock.
- **Relay data.** Site codes are limited to 1 to 12 ASCII letters and digits, descriptions to 80
  characters without control characters, and the total to 512 sites and 8192 relays. A hostile or
  damaged response is refused whole, so the last good block stays.
- **Address ranges.** Reserved, carrier-grade NAT and documentation ranges are refused, so a bad
  relay list cannot block the user's own internet.
- **File caps.** Log reads, Steam text files and an unterminated log line are all size-capped.
- **Links in the data folder.** Settings and log writes refuse links and junctions.
- **Update file re-check.** The downloaded exe is hashed again after it is written, so a short write
  or a swap during the write is refused.
- **HTTPS redirects.** Redirects from HTTPS down to HTTP are explicitly refused.

## Changed

No user-facing screens or settings changed. The app is still unsigned, so SmartScreen may warn.

## Known limits

- The app still runs as administrator and is distributed as an unsigned portable exe. See the
  [security policy](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/blob/main/SECURITY.md).
- The updater still cannot fully protect a folder that other users can write. Put the exe somewhere
  only administrators can write.
- A private lobby can still be hosted on a blocked server and fail to connect.

See the [internal security review](https://github.com/VARSITYLUNCHBUG/DayShift-Resolver/blob/main/docs/internal-security-review.md)
for the full assessment and the remaining work.

