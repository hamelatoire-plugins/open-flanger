---
status: accepted (built)
---

# Factory presets are applied by the editor through the host

The editor has a preset menu with eleven factory presets: Gentle Sweep, Jet Plane, Hollow Tube, Wide Swirl, Metal Comb, Quick Shimmer, Tape Pass, Vanishing Point, and three synced to the host's tempo, One-Bar Sweep, Quarter Throb and Four-Bar Pass. A preset is a list of parameter IDs and plain values in `src/presets.rs`; any parameter it leaves out goes back to its default, so applying a preset always gives the same sound. Only the output level is left where it is, so a preset can be auditioned at the user's level. The mix is part of each preset, unlike in the other plugins of the family: a flanger's notches are deepest at 50% and Through-zero only works at 100%, so the mix is part of the sound rather than a blend.

Applying a preset sets each parameter through the host like a knob move, so it's undoable and recorded by automation. There's no preset parameter and nothing extra saved with the session: the menu shows a preset's name for as long as every parameter matches it, and "Custom" once something moves.

The same menu also holds the user's own presets, saved as files; they're described in [ADR 0013](0013-user-presets.md). The factory presets are unchanged by them.

## Considered Options

- **A preset parameter the host can automate:** switching it would have to set every other parameter from the audio thread, which hosts don't expect, and its saved value could disagree with the knobs.
- **The host's own preset system:** it differs per format and host, and CLAP presets need a preset-discovery factory nice-plug doesn't provide.
- **Keeping the mix too, as the other plugins do:** Tape Pass and Vanishing Point would sound wrong at the user's mix, and the classic presets would lose their deepest notches.

## Consequences

- Adding a preset is a new entry in `PRESETS`. Tests check that every value names a real parameter and fits its range, that applying a preset sets its values and resets the rest, and that an applied preset is recognised until a knob moves.
- Choices are stored by index, so the order of `ModeParam`, `ShapeParam` and `DivisionParam` variants is now relied on by the presets as well as by hosts.
- The presets only use generic names. Don't name them after products or brands.
