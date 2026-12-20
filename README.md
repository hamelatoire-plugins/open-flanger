# Open Flanger

A stereo flanger in VST3 and CLAP formats (plus Audio Units, v2 and v3, on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui: a very short delay swept by an
LFO, locked to your song's tempo if you like, blended with the dry sound into a moving comb
filter, with feedback for the jet-plane whoosh and a through-zero mode for the tape-flange
sound.

<img src="docs/screenshots/simple.png" alt="Open Flanger in Flange mode in the simple view: the comb filter's response, the swept delay over time, the LFO, input and output meters with a dry/wet bar, and the rate, depth, feedback, mix and output knobs with the Hz or SYNC switch" width="760">

The advanced view, with the shape, manual, stereo phase and invert, is the same window with the
bottom row widened:

<img src="docs/screenshots/plugin.png" alt="Open Flanger in Flange mode in the advanced view: the comb filter's response across the spectrum with its notches, the swept delay over time for the left and right channels, the LFO's triangle with a dot for each channel, input and output meters with a dry/wet bar, and the modulation, delay and output controls" width="760">

- **Simple and advanced views**: SIMPLE (the default) shows the rate, depth, feedback, mix and
  output, with the Hz or SYNC switch. ADVANCED adds the LFO shape, manual, stereo phase,
  invert and the sweep law. The view only changes what's drawn: hidden settings keep working as set, and the
  simple view says which ones are away from their defaults. See
  [ADR 0012](docs/adr/0012-simple-and-advanced-views.md).
- **Two modes**: **Flange** (the swept delay against the dry signal) and **Through-zero** (the
  swept delay against a fixed reference delay in the middle of the sweep, so the delay between
  them passes through zero, as when two tape machines pass each other). Through-zero sounds
  fullest at 100% mix, and with **Invert** it cancels at the zero point.
- **Rate** from 0.02 to 10 Hz, or **synced** to the host's tempo from 8 bars to 1/32
  (straight, dotted or triplet). Synced, the LFO follows the song position, so it sweeps the
  same way on every playback. A **triangle** LFO for the classic even sweep, or a **sine**.
- **Manual** (0.1 to 5 ms), the shortest delay, where the highest notches sit, and **Depth**
  (0 to 5 ms), how far the LFO sweeps the delay up from there. At 0 depth it's a static comb.
- **Sweep**: LINEAR moves the delay evenly in ms; LOG moves it evenly in octaves, so the notches
  keep an even pace. See [ADR 0017](docs/adr/0017-log-sweep.md).
- **Stereo phase**: how far ahead the right channel's LFO runs of the left's, up to 180°.
- **Feedback** from -90% to +90% for sharper, ringing peaks, through a high-cut and a soft clip
  in the loop, so it stays musical and can't run away. Negative feedback gives the hollower
  sound.
- **Invert** flips the swept delay's polarity, swapping the notches and peaks.
- **Mix** with the dry sound (50% gives the deepest notches, and at 0% the dry signal comes
  through bit for bit) and **Output** gain.
- **Factory presets**: Gentle Sweep, Jet Plane, Hollow Tube, Wide Swirl, Metal Comb, Quick
  Shimmer, Tape Pass, Vanishing Point, and the tempo-synced One-Bar Sweep, Quarter Throb and
  Four-Bar Pass. They set everything but the output level. The menu shows a preset's name
  until a knob moves.
- **User presets**: save the current settings under a name, load them later from the same
  menu, and delete them. Each is a JSON file in `Documents\Hamelatoire\Open Flanger\Presets`
  (on macOS, `~/Library/Audio/Presets/Hamelatoire/Open Flanger/Presets`), so you can copy or
  share it. The Folder button opens the folder. See [ADR 0013](docs/adr/0013-user-presets.md).
- The **comb filter's response** right now across the spectrum, the **sweep** of the delay over
  time for both channels (with the zero point in Through-zero mode), the **LFO's shape** with
  where each channel is in it, the mix, and **input and output meters**.
- Mono or stereo, with no latency. Drag the corner to resize the window. Drag a knob up or down
  to turn it, hold Shift for fine steps, and double-click to reset it.
- **Keyboard**: Tab moves between controls; a focused knob turns with the arrow keys and Page Up
  or Down (Shift for fine steps). See [ADR 0018](docs/adr/0018-accessibility.md).
- **Update notice**, off by default: turn **Check for updates** on in the **Updates** menu and the
  plugin asks GitHub at most once a day whether a newer release is out. It sends your IP address
  and the plugin's version, and downloads nothing. See [ADR 0015](docs/adr/0015-update-notice.md).

<img src="docs/screenshots/through-zero.png" alt="Open Flanger in Through-zero mode with Invert at 100% mix: the response with deep notches, and the sweep crossing a dashed reference line marked as the zero point" width="760">

## How it works

Each channel writes into its own delay line, up to 10 ms long. The swept tap reads it at a delay
the LFO moves up from Manual by up to the Depth, using 4-point Hermite interpolation between
samples, so the notches glide without zipper noise. In Through-zero mode a second, fixed
reference tap reads the middle of the sweep and the wet signal is the average of the two, so
the swept tap passes it without the dry signal ever being delayed. The wet signal goes back
into the line through a one-pole high-cut and a soft clip, then is mixed with the dry signal.
[`src/delay.rs`](src/delay.rs) and [`src/lfo.rs`](src/lfo.rs) are the building blocks, each
with its own tests; [`src/flanger.rs`](src/flanger.rs) wires them together, and its `magnitude`
draws the response view. Nothing is allocated on the audio thread.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle flanger --release
```

This writes `target/bundled/OpenFlanger.vst3` and `OpenFlanger.clap`. On Windows, copy them to
`C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS (universal:
Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are attached to each run
as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`,
`.claude/`, `.github/workflows/pages.yml` or any `.md` file) skips the build steps, so its
required checks pass at once.

The macOS build also has `OpenFlanger.component`, an Audio Unit for Logic, GarageBand and other
hosts that only load Audio Units. It's the CLAP wrapped with
[clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP inside it, so it works
on its own. To build it on a Mac, run `./au/build.sh` after
`cargo xtask bundle-universal flanger --release`. CI checks it with Apple's `auval`.

It also has `OpenFlanger AUv3.app`, the same plugin as an AUv3 extension, for hosts that load only
AUv3. Put it in `/Applications` and open it once. Build it with `./au/build-auv3.sh`, which needs
Xcode. See [ADR 0019](docs/adr/0019-auv3.md).

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag with
`xattr -dr com.apple.quarantine` on each bundle.

There's also a standalone app:

```sh
cargo run --release --bin flanger-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to process it. If
WASAPI complains about the buffer size, pass `--sample-rate` and `--period-size` to match the
interface, such as `--sample-rate 44100 --period-size 1024`. The standalone has no transport,
so a synced LFO runs at 120 BPM.

### Installing on Windows with the wizard

Download `open-flanger-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-flanger/releases/latest) and run
it. It asks for administrator rights, then has a checkbox for each format: VST3 goes to
`C:\Program Files\Common Files\VST3` and CLAP to `C:\Program Files\Common Files\CLAP`. Run it
again to update. The installer isn't signed, so SmartScreen may warn about it. Choose
"More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6,
bundle the plugin, then run `installer/windows/build.ps1`:

```powershell
cargo xtask bundle flanger --release
./installer/windows/build.ps1
```

It writes the installer to `target/installer/`.

### Installing on macOS with the installer

Download `open-flanger-<version>-macos.pkg` from the
[latest release](https://github.com/hamelatoire-plugins/open-flanger/releases/latest) and open it.
Choose **Customize** to untick formats. The plugin (universal: Apple Silicon and Intel) goes to
`/Library/Audio/Plug-Ins/VST3`, `.../CLAP` and `.../Components` (the Audio Unit), and the AUv3 app to
`/Applications`, so the installer asks for an administrator password. Open a newer one to update.

The package isn't signed or notarized yet, so macOS refuses to open it at first:

- **macOS 15 Sequoia and later:** click **Done**, open **System Settings → Privacy & Security**,
  scroll down to the message about the package and click **Open Anyway**, then confirm with your
  password.
- **macOS 14 and earlier:** Control-click (or right-click) the package in Finder, choose
  **Open**, then **Open** again in the dialog.

Plugins installed by the package aren't quarantined, so they load without the `xattr` step the
zip needs. If you copied the plugin to `~/Library/Audio/Plug-Ins` before, delete that copy so
your host doesn't list it twice. macOS has no uninstaller for packages: to remove the plugin,
delete its bundles from the folders above, then forget its receipts:

```sh
pkgutil --pkgs | grep com.hamelatoire.open-flanger
sudo pkgutil --forget com.hamelatoire.open-flanger.vst3   # and .clap, .au, .auv3
```

To build the package yourself on a Mac, bundle the plugin and the Audio Unit as above, then run
`./installer/macos/build.sh`. It writes the package to `target/installer/`. See
[ADR 0012](docs/adr/0012-macos-installer-with-pkgbuild.md).

### Installing on Linux with a package

Each release has a package for each distribution family, from the
[latest release](https://github.com/hamelatoire-plugins/open-flanger/releases/latest):

- Debian and Ubuntu: `open-flanger-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-flanger-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-flanger-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

The plugins go to `/usr/lib/vst3/OpenFlanger.vst3` and `/usr/lib/clap/OpenFlanger.clap`, where hosts
look by default. Installing needs root. Remove the plugin with the same package manager:
`sudo apt remove open-flanger`, `sudo dnf remove open-flanger` or `sudo pacman -R open-flanger`.

Without root, copy the bundles into `~/.vst3` and `~/.clap` from the zip instead. Then your host
may list the plugin twice if the package is installed too.

To build the packages yourself, bundle the plugin, then run `./installer/linux/build.sh`. It
builds whichever of `dpkg-deb`, `rpmbuild` and `makepkg` is installed, and writes to
`target/installer/`. Run `makepkg` as a normal user. See
[ADR 0014](docs/adr/0014-linux-packages.md).

## Tests

```sh
cargo test --lib
```

The tests check that mix 0 passes the input through bit for bit (negative zero, denormals and
loud peaks included) in both modes, that depth 0 is a pure delayed copy, that Hermite
interpolation is exact on whole delays and straight lines, that the LFO sweeps the delay from
Manual up by the Depth, that Stereo phase offsets the right channel, that the comb's notches
and the gain the engine measures match the response the editor draws (with feedback, invert
and through-zero), that through-zero crosses the reference tap and cancels at the zero point
when inverted, that nothing produces NaNs or denormals at extreme settings or from NaN and
infinite input and the tail decays to silence, that it stays bounded at maximum positive and
negative feedback, the soft clip, the synced rates and the phase locked to the song position,
mono input, that switching mode or polarity doesn't click, that every preset names real
parameters in range, sets them when applied and is recognised until a knob moves, that
processing never allocates, that the simple view names the advanced settings that are away from
their defaults, and that the view is saved with the session. They also check that the output doesn't depend on
the host's block size, the log sweep, the update check without any network request, the text
contrast and the keyboard steps.

## Releases

To publish a [release](https://github.com/hamelatoire-plugins/open-flanger/releases), add a
label to the pull request before merging it:

| Label           | Example         |
| --------------- | --------------- |
| `release:patch` | 0.1.4 → 0.1.5   |
| `release:minor` | 0.1.4 → 0.2.0   |
| `release:major` | 0.1.4 → 1.0.0   |

A merge without one of these labels publishes nothing. The release has the VST3 and CLAP
bundles for Windows, Linux and macOS attached, the Audio Units in the macOS zip, and the Windows and macOS
installers, and the Linux packages (.deb, .rpm and Arch). To publish a specific version, push a tag such as `v0.2.0`. See
[ADR 0008](docs/adr/0008-release-label-on-the-pull-request.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains,
then opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
