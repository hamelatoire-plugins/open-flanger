---
status: accepted (built)
---

# The swept delay is read with 4-point Hermite interpolation

A flanger moves its delay continuously, so every read lands between two samples. Rounding to the nearest sample makes the notches jump and crackle (zipper noise), and linear interpolation dulls the highs by an amount that changes as the delay moves, which a flanger, whose whole sound is in the top octaves, makes easy to hear. `src/delay.rs`, taken from Open Chorus, reads each tap with 4-point, 3rd-order Hermite (Catmull-Rom) interpolation: smooth, flat enough across the audio band, cheap, and stateless, so the swept tap and the through-zero reference tap ([ADR 0006](0006-through-zero-with-a-reference-tap.md)) can read the same line. It returns the stored sample exactly at a whole delay, which is what makes a zero-depth flanger an exact delayed copy.

## Considered Options

- **Linear interpolation:** cheapest, but the moving high-frequency loss is audible on cymbals and noise, the material people flange most.
- **First-order allpass interpolation:** flat magnitude, but it's recursive, so each tap needs its own state, and its phase error grows towards Nyquist, which shifts the highest notches.
- **Oversampling:** cleanest, but several times the cost for a difference the ear can't pick out at these delays.

## Consequences

- The taps are read before the new sample goes into the line, so a tap is one sample nearer in the line than its delay, and the feedback loop is exactly as long as the delay ([ADR 0004](0004-sweep-up-from-manual-and-feedback.md)). Hermite needs one sample newer than the one it starts from, so the shortest delay that works is 2 samples. The 0.1 ms minimum is 4.4 samples at 44.1 kHz; below about 20 kHz sample rates the line clamps it to 2 samples.
- The buffer is a power of two, sized in `Flanger::new` from the longest delay (`longest_delay_ms`, 10 ms), so nothing allocates while processing.
