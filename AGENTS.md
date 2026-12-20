# Open Flanger

A stereo flanger plugin (VST3 and CLAP, plus Audio Units, v2 and v3, on macOS) in Rust, built with nice-plug and egui: a short delay (0.1 to 10 ms) swept by a tempo-synced LFO against the dry signal, or against a fixed reference tap in Through-zero mode, with feedback, invert, stereo phase and a dry/wet mix. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                              # delay line, filter, LFO and engine tests
cargo xtask bundle flanger --release          # target/bundled/OpenFlanger.vst3 and .clap
cargo run --release --bin flanger-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the delay, the modulation, the feedback or the modes on real material too (drums, cymbals, guitar, pads): the tests check delays, the comb's response and stability, not how it sounds.

## Where things are

- `src/delay.rs`: the delay line with Hermite interpolation (ADR 0003) and the one-pole high-cut.
- `src/lfo.rs`: the shapes, the synced note lengths, and the phase locked to the song position (ADR 0005).
- `src/flanger.rs`: the engine: the sweep and feedback (ADR 0004), through-zero with its reference tap (ADR 0006), the mode and polarity crossfades, the mix and output gain, and `magnitude`, the response the editor draws.
- `src/presets.rs`: the factory presets and how the editor applies and recognises them (ADR 0011).
- `src/update_check.rs`: the opt-in update notice (ADR 0015); it never runs on the audio thread.
- `src/accessibility.rs`: keyboard steps and the contrast checks (ADR 0018). `src/host_tests.rs`: block-size and sample-rate checks (ADR 0016).
- `au/`: the AUv2 and AUv3 wrappers (ADRs 0010 and 0019).
- `src/user_presets.rs`: user presets as JSON files, copied unchanged from Open Lo-fi (ADR 0013, which follows open-lofi's ADR 0016). Its file access is GUI-thread only; don't call it from `process`.
- `installer/`: the Windows wizard (`windows/`, ADR 0009), the macOS package (`macos/`, ADR 0012) and the Linux packages (`linux/build.sh`: .deb, .rpm and Arch, system-wide, ADR 0014).
- `src/lib.rs`: parameters, the host transport and what the editor reads. `src/editor.rs`: the window.

## Rules the code depends on

- **Latency is reported only from `activate()`** and never changes from a parameter (ADR 0016).
- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`, and `processing_never_allocates` makes the same check in the tests; keep it passing.
- **Mix 0 is bit-transparent and there's no latency:** the dry path is never delayed or filtered, including in Through-zero mode (`mix_zero_is_bit_transparent`, ADRs 0004 and 0006).
- **The taps are read before the sample is written:** so the feedback loop is exactly the delay long and `magnitude` matches the engine (`the_comb_notches_where_the_response_says`). Change both together.
- **No NaNs or denormals out:** non-finite input is treated as silence, states are flushed, feedback is capped at ±90% and soft-clipped (`no_nans_or_denormals_at_extreme_settings`, `stable_at_max_feedback`).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, the AU's and AUv3's manufacturer and subtype codes and the AUv3's bundle identifiers in `au/CMakeLists.txt` (ADRs 0010 and 0019), the installer's `AppId` (ADR 0009) and the macOS package identifiers (ADR 0012) and the Linux package names (ADR 0014). Renaming one breaks every saved session or install, so add new ones beside the old ones.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Adding user presets to another plugin

`src/user_presets.rs` is copied unchanged into every plugin (ADR 0013, after open-lofi's ADR 0016):

1. Copy the file and add `pub mod user_presets;` to `lib.rs`.
2. Add `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"` and `dirs = "6"` to `Cargo.toml`.
3. Add `#[persist = "user-preset"] pub user_preset: Arc<RwLock<String>>` to the params (default empty).
4. In the editor: keep `PresetMenu::new(Plugin::NAME, CLAP_ID, &KEPT, params.user_preset.clone())`, call `refresh()` in `build`, and replace the preset `ComboBox` with `presets.ui(ui, params, gui, &factory, current_factory)`, applying the factory preset whose index it returns (see `top_bar` in `src/editor.rs`).
5. Add the ADR, the README's User presets bullet and this checklist, then `cargo test`.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset. Auto-merge is on, so a pull request can be set to merge once those checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0008). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
