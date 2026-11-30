---
status: accepted (built)
---

# Through-zero flanging uses a reference tap, not a delayed dry signal

Tape flanging gets its "through-zero" sound when the moving copy passes the other one: the delay between them goes to zero and out the other side, and with one copy inverted the sound cancels to near silence at that point. A plain flanger can't do this, because the swept tap is always behind the dry signal and can't overtake it without seeing the future.

The usual fix delays the dry signal by a fixed amount so the swept tap can run ahead of it, but that's latency, and the plugin promises none. Instead, Through-zero mode reads a second, fixed **reference tap** from the same line at the middle of the sweep (`Manual + Depth / 2`), and the wet signal is the average of the reference and the swept tap. The swept tap passes the reference twice per LFO cycle, so the delay between them goes from −Depth/2 through zero to +Depth/2. The dry path is still never delayed, so the plugin still reports no latency and Mix 0 is still bit-transparent.

## Considered Options

- **Delaying the dry signal and reporting it as latency:** the textbook form, but the plugin would add up to 7.5 ms of latency, change it with Manual and Depth (hosts can't follow latency that moves), and stop being a drop-in flanger.
- **Delaying the dry signal without reporting it:** the whole track would arrive late against everything else.
- **A separate plugin or a different delay range for through-zero:** two places to keep in step for what is one switch.

## Consequences

- In Through-zero mode the wet signal is a few ms late (the reference tap's delay), so at Mix 100% the output is the through-zero flange alone, and below it the dry signal adds a third copy. It sounds fullest at Mix 100%; the mode's tooltip says so.
- With Invert, the two taps cancel at the zero point; `inverted_through_zero_nulls_at_the_zero_point` checks that they cancel exactly with no depth.
- Feedback takes the average of both taps, so the loop gain stays at or below the Feedback setting.
- Switching mode or Invert crossfades over 20 ms (`switching_mode_or_polarity_fades_instead_of_clicking`).
- The mode's `#[id]`s (`flange`, `through_zero`) are saved by hosts.
