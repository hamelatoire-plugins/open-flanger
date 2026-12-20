---
status: accepted (built)
---

# Accessibility: keyboard, screen-reader labels, contrast and colour vision

Ported from Open Bass Pedalboard's ADR 0068.

- **Keyboard:** Tab reaches every control. A focused knob shows a ring, and steps by 1% on an arrow key, 10% on Page Up or Down, a tenth as far with Shift. A knob with coarser steps (a note length, whole degrees) moves one step. The knob keeps the arrow keys, so they don't move the focus. Space and Enter already click the buttons.
- **Screen-reader labels:** each knob gives egui its name and value. The buttons and menus are egui widgets, which carry their own. **Nothing reaches the operating system yet:** egui's accessibility tree needs a bridge into the host's window that nice-plug and baseview don't have, so a plugin window is still opaque to a screen reader.
- **Contrast:** the dim grey used for axis text and captions is 136 (was 80), so it passes WCAG AA 4.5:1 on every panel. `text_colours_pass_contrast_on_every_panel` checks the text colours.
- **Colour vision:** left and right are also told apart by line weight and by dot against ring, the reference tap by a dashed line and a label, and negative feedback by its sign. No colour was changed.

## Not built

The screen-reader bridge (per OS, its own decision) and a text-size setting. Hosts may take some keys for their own shortcuts before the plugin sees them; that isn't tested per host.
