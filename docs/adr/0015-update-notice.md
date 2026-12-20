---
status: accepted (built)
---

# An opt-in notice that a newer version is out

Ported from Open Bass Pedalboard's ADR 0051. An **Updates** menu in the top bar can, if the user turns **Check for updates** on, ask GitHub once a day for the latest release and show **New version** with a link to the release page.

- **Off by default.** The plugin makes no network request until the user turns the setting on. The menu says what a request sends: the IP address and, in the User-Agent, `OpenFlanger/<version>`. No identifiers, host name or plugin state.
- **Source:** `latest.json`, attached to each release by `.github/workflows/build.yml` and read from `releases/latest/download/latest.json`. The REST API is the fallback only when that file is missing. A page URL outside this repository is refused.
- **Threading:** one background thread, started when the editor opens, with a 5-second timeout and a 64 KiB limit. The UI reads the answer with `try_lock`. `process` and `activate` never touch it, and every error is silent.
- **State:** `update.json` in the per-user data folder (`open-flanger`), shared by every instance: the setting, the last attempt, the skipped version and the last answer. It isn't a parameter and isn't saved in sessions.
- **Never downloads or installs anything.**
- `ureq` 3 (MIT OR Apache-2.0, GPL-compatible) makes the request.

## Considered options

Opt-out, so more users hear about updates: rejected, since the plugin otherwise makes no network calls. The other options (where the version comes from, HTTP crates) are weighed in the pedalboard's ADR.

## Consequences

- The `releases/latest/download/latest.json` link can only be confirmed once a release carries the file. Until then the check falls back to the API.
- A host that sandboxes the plugin without network access shows no notice and nothing else changes.
