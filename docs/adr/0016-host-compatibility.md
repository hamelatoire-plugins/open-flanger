---
status: accepted (built)
---

# Block size, latency and validators

Ported from Open Bass Pedalboard's ADRs 0069 and 0078 and its block-size fix.

- **Output doesn't depend on the host's block size.** `src/host_tests.rs` drives the engine as `process` does, at host blocks of 1 to 4096 frames (441 and 480 included), with a free and a synced LFO, stopped and playing, and compares against one block. It passes without any engine change: the smoothers advance per sample and the synced LFO re-locks to the song position each block, which differs only by rounding (below 1e-4). The pedalboard's fault was in its pedal reordering, which this plugin doesn't have. Parameter changes still take effect where the host's blocks fall.
- **Latency is reported only from `activate()`,** as CLAP 1.2 requires, and is always 0 (ADR 0004). No parameter changes it, so there was nothing to change.
- **Validators:** a `Validate` job in `build.yml` runs `clap-validator` (Windows and Linux) and `pluginval` (Windows) on the built bundles, at pinned versions. It isn't a required check and has `continue-on-error`, so a failure shows on the pull request without blocking a merge. `auval` stays in the macOS build.

## Consequences

A feature that adds latency must report it from `activate()` only and keep it fixed until the next activation.
