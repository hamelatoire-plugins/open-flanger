---
status: accepted (built)
---

# Simple and advanced views

The window has two views, picked with SIMPLE and ADVANCED at the top:

- **Simple** (the default) shows Rate, Depth, Feedback, Mix and Output in one row, with a Hz / SYNC switch for the rate beside them. The graphs take the height the second row of knobs gave up.
- **Advanced** adds the LFO shape, Manual, Stereo phase and Invert, and puts the Hz / SYNC switch in the modulation row with the shape. It's the layout the plugin had before the views, so nothing moved for anyone who used it.

The mode (Flange or Through-zero) and the factory preset menu sit in the top bar in both views.

The view only changes what's drawn. Every parameter stays the same in both views: hidden ones keep their values, keep shaping the sound, and stay automatable. Switching views never changes the audio.

When a control the simple view hides is away from its default, the simple view says so in orange under its rate switch ("Also set in Advanced: Shape, Manual"). Clicking that line opens the advanced view. `FlangerParams::hidden_changes` decides what counts: the shape (when it's not Triangle), Manual, Stereo phase and Invert, each when it's away from its default.

The view is saved with the session in a `#[persist = "advanced_view"]` field, not a parameter, so hosts don't list it among the automatable parameters.

Why these controls are in the simple view: Rate, Depth, Feedback and Mix are what makes a flanger sound like a flanger, and Output is the level after it. Sync is a rate choice, so it sits with Rate. Manual, the shape, Stereo phase and Invert change the character of the sweep rather than its basics, and a preset that sets them is shown with its change named.

## Considered Options

- **Hide the advanced controls behind a collapsible panel that grows the window:** hosts handle a plugin resizing itself unevenly, and the window size is the user's choice.
- **Reset the hidden controls when switching to simple:** switching views would change the sound, and switching back would lose settings.
- **A parameter for the view:** it would show up in the host's automation list, and automating a view makes no sense.
- **Open sessions saved before this change in the advanced view:** sessions don't record which view they were made in, so they can't be told apart from new instances. The hidden-settings warning covers them instead: a session that uses a non-default shape, Manual, Stereo phase or Invert opens in the simple view with those named.

## Consequences

- `advanced_view` is a saved identity like the parameter IDs: renaming it resets every saved session to the simple view.
- A new control has to be put in one view or the other. If it goes in the advanced view only, add it to `hidden_changes`.
- `simple_view_flags_hidden_controls_that_shape_the_sound` and `the_view_is_saved_with_the_session` cover the warning and the saving. How the views look still needs checking in a host or the standalone.
- The simple view's bottom row is shorter than the advanced one, so the graphs are taller there. The window size is unchanged in both views.
