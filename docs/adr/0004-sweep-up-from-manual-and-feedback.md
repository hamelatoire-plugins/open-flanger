---
status: accepted (built)
---

# The sweep goes up from Manual, the dry path is untouched, and feedback is soft-clipped

The swept delay is `Manual + Depth × (LFO + 1) / 2`: the LFO sweeps it from the Manual knob (0.1 to 5 ms) up by the Depth (0 to 5 ms), so it stays between 0.1 and 10 ms. Manual sets where the highest notches sit and Depth how far they travel, each knob alone; Depth 0 is a static comb, a plain delayed copy against the dry signal.

The dry signal never passes through anything but the output gain, so the plugin reports no latency (`set_latency_samples(0)` in `activate`), and at Mix 0 the dry signal comes out bit for bit, since 0 dB is exactly a gain of 1. Mix crossfades dry and wet, so 50% gives the deepest notches.

Feedback (±90%) takes the wet signal through a one-pole 12 kHz high-cut and a tanh-like soft clip back into the line. Negative feedback flips its polarity, which moves the resonant peaks between where positive feedback puts them, for the hollower sound. The soft clip is linear at low levels, so the comb is exact on ordinary material, and holds what's fed back below 1, so the loop can't run away however loud the input. Invert flips the swept tap's polarity in the wet signal only, which swaps notches and peaks without touching the feedback.

## Considered Options

- **Sweeping around Manual (± Depth / 2):** the shortest delay then depends on two knobs, and a large depth with a short manual delay runs into the 0.1 ms floor and flattens the sweep.
- **An exponential sweep (Depth in octaves of notch movement):** the notches would move evenly on a log scale, but Manual and Depth in ms read directly off the sweep view, and a triangle LFO on a linear delay is the sound people expect from a flanger.
- **Feedback with a hard cap and no clip, as in Open Chorus:** above about 80% a flanger's resonances reach +20 dB, so a loud input can clip the output; the soft clip keeps it musical instead.

## Consequences

- `stable_at_max_feedback` checks that the output stays bounded at ±90% in both modes, and `no_nans_or_denormals_at_extreme_settings` that tails decay to exact zero (states below 1e-20 are flushed).
- `magnitude` in `src/flanger.rs` gives the comb's gain at any frequency, including the high-cut but not the clip, for the editor's response view; `the_comb_notches_where_the_response_says` checks it against what the engine measures to within 1%.
