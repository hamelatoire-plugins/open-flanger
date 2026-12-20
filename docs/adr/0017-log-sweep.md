---
status: accepted (built)
---

# A log sweep beside the linear one

Open Bass Pedalboard's ADR 0038 researched what analogue flangers do. Open Flanger already had most of it: 4-point Hermite reads (ADR 0003), a filtered and softly clipped feedback loop and negative feedback, which is the inverted regen (ADR 0004), and through-zero (ADR 0006). The one gap was the sweep's law.

A new **Sweep** choice, LINEAR or LOG, in the advanced view. LOG moves the delay evenly in octaves between the same two ends: `manual × (1 + depth / manual)^((lfo + 1) / 2)`. A linear sweep rushes the notches at the short end and crawls at the long end; a log one moves them at an even pace in pitch. ADR 0004 turned an exponential sweep down as the *only* law; as a choice it keeps Manual and Depth reading directly in ms, and they still set the ends.

- The parameter is `sweep` with variant ids `linear` and `log`. **Linear is the default**, so saved sessions and factory presets sound as they did.
- The through-zero reference tap sits where the chosen sweep is halfway, so the swept tap still passes it twice per cycle.
- Switching crossfades over 20 ms, like mode and Invert.

## Not taken from the pedalboard

- **A 4.5 kHz low-pass in the loop.** It was voiced for bass, where little is above it; on cymbals or guitar it would dull the resonance. The 12 kHz high-cut stays (ADR 0004).
- **A 150 Hz high-pass on the wet signal**, a bass guard that also moves the notches.
- **Modelling the delay chip's clock, noise or compander**, which the research recommended against.

## Consequences

The log law needs Manual above 0, which its 0.1 ms minimum gives. The sweep changes need a listen on real material (drums, guitar, pads): the tests check the ends, the pace and clicks, not the sound.
