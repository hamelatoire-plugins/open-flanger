---
status: accepted (built)
---

# A synced LFO follows the song position

`src/lfo.rs` comes from Open Chorus (and Open Auto Filter before it). When the rate is synced and the host is playing, each block sets the LFO's phase from the host's position in beats divided by the cycle's length in beats, so the flanger sweeps the same way at the same place in the song on every playback, and survives tempo changes and loops. Free-running (in Hz, or synced with the transport stopped) the phase just advances, and it restarts when the transport starts. The right channel takes its phase from the same LFO plus the Stereo phase (0 to 180°), so the two channels stay in step with each other.

The LFO is a triangle by default, the classic flanger sweep at an even speed, or a sine, which lingers at each end.

## Considered Options

- **Only setting the rate from the tempo:** simple, but the sweep's position would depend on where playback started.
- **A separate LFO per channel:** the channels would drift apart and off the beat.

## Consequences

- Without a host tempo (the standalone), a synced LFO runs at 120 BPM.
- The shape's `#[id]`s (`triangle`, `sine`) are saved by hosts. Add new shapes beside them rather than renaming.
