# Roadmap

Requested and not yet built. Each item follows the rules in `CLAUDE.md`: new behaviour is a
command, and windows only send command lines and display the result.

## After 1.0.0

- Apply to [SignPath Foundation](https://signpath.org/terms) for free signing. It needs automated
  builds from the repo, MFA, a published signing policy and a privacy note, and isn't guaranteed.
- Rotate the update keys with `scripts/new-update-key.ps1` once the first release has shipped, and
  keep the backup key offline.
- Fix the `scripts/load-sim.ps1` cleanup bug and collect the filter latency comparison.
- Confirm the first-run screen on Windows 11 and at 150% and 200% scaling.
