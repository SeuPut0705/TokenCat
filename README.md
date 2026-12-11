English · [한국어](README.ko.md)

<p align="center">
  <img src="docs/images/icon.png" width="128" height="128" alt="TokenCat app icon">
</p>

<h1 align="center">TokenCat</h1>

<p align="center">
  <b>A pixel cat in your menu bar or notification area that tells you<br>what every AI agent and LLM app on your computer is doing right now.</b>
</p>

<p align="center">
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/seuput-inc/TokenCat?style=flat-square&label=release&color=4b55c8"></a>
  <img alt="Rust · Tauri v2" src="https://img.shields.io/badge/Rust-Tauri%20v2-3b4252?style=flat-square">
  <img alt="macOS · Windows" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows-4b55c8?style=flat-square">
  <img alt="Privacy: local data" src="https://img.shields.io/badge/privacy-local%20data-4b55c8?style=flat-square">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-3b4252?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest/download/TokenCat-macOS.zip"><img alt="Download for macOS" src="https://img.shields.io/badge/Download-macOS-4b55c8?style=for-the-badge"></a>
  &nbsp;
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest/download/TokenCat-Windows.zip"><img alt="Download for Windows" src="https://img.shields.io/badge/Download-Windows%2010%2F11-3b4252?style=for-the-badge"></a>
  <br>
  <sub>Free and open source · <a href="#install">Install</a> · <a href="#updating-from-v0x">Updating from v0.x</a></sub>
</p>

<p align="center">
  <img src="app/previews/flyout-dark.png" width="320" alt="TokenCat v2 tray flyout in the dark theme: the cat's mood, live sessions with their source and state, and output tokens">
  &nbsp;
  <img src="app/previews/dashboard-light-en.png" width="460" alt="TokenCat v2 dashboard in the light theme (English)">
</p>

<p align="center">
  <img src="app/previews/widget-dark.png" width="380" alt="TokenCat floating mini widget in the dark theme">
  &nbsp;
  <img src="app/previews/widget-light.png" width="380" alt="TokenCat floating mini widget in the light theme">
</p>

<p align="center">
  <img src="app/previews/cat-skins.png" width="560" alt="The four TokenCat cat skins">
</p>

<p align="center">
  <a href="#what-tokencat-detects">Detection</a> ·
  <a href="#privacy-and-honest-numbers">Privacy</a> ·
  <a href="#install">Install</a> ·
  <a href="#updating-from-v0x">Updating from v0.x</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#development">Development</a> ·
  <a href="#releasing">Releasing</a>
</p>

---

Run a few coding agents, an IDE assistant and a Python script that calls an LLM API, and it's easy to lose track of which one is working and which one is waiting for you. TokenCat gathers all of it into one tray icon. A walking cat means work is in progress; a cat facing you means a session needs input. Click it for each session's state, output tokens and — only when it was really measured — the current speed.

**TokenCat v2** is a rewrite: one central hub written in Rust collects every source into a single session list, and a native Tauri v2 app (macOS menu bar, Windows notification area) shows it. The same release updates every existing v0.x install in place.

## What TokenCat detects

TokenCat doesn't need a list of supported apps to notice that something is talking to an LLM. Four sources feed the hub, from most to least detailed:

| Source | What it gives | How |
|---|---|---|
| **Known agents** | Sessions, titles, states, token usage | Local session logs of Claude Code, Codex, omp and Antigravity (native homes and running WSL distributions on Windows), plus the Momo CLI session list |
| **GenAI OpenTelemetry** | Token usage and measured speed for any instrumented app | OTLP/HTTP JSON on `http://127.0.0.1:16493/v1/{logs,metrics,traces}`, mapping the `gen_ai.*` semantic conventions and the Claude Code, Codex, Gemini CLI and Qwen Code attribute names |
| **Local event push** | Whatever your own script wants to report | `POST http://127.0.0.1:16493/v1/events` — one `curl` is enough (below) |
| **OS-level LLM connections** | "`<process>` · AI working" for anything else | Established TCP connections to known LLM API hosts (Anthropic, OpenAI, Google, OpenRouter, xAI, DeepSeek, Groq, Mistral, …) or local runtimes (Ollama `11434`, LM Studio `1234`, `11435`), matched to the owning process. No packet capture, TLS interception or admin rights |

Point any OpenTelemetry GenAI exporter at the hub:

```sh
export OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:16493
export OTEL_EXPORTER_OTLP_PROTOCOL=http/json
```

Or push an event from any script:

```sh
curl -s http://127.0.0.1:16493/v1/events -H 'content-type: application/json' \
  -d '{"session_id": "nightly-eval", "provider": "my-agent", "state": "working", "output_tokens": 120}'
```

Pushed events also accept native hub events, `{"events": [...]}` batches and bare arrays. They are always labeled as a local push, so a script can't outrank log parsers or OTLP. The hub API also serves `GET /v1/health`, `GET /v1/snapshot` and a live `GET /v1/stream` (Server-Sent Events).

## Privacy and honest numbers

- **Local only.** The hub listens on loopback (`127.0.0.1:16493`) and refuses non-loopback binds, non-loopback `Host` headers and non-local browser `Origin`s. Nothing is uploaded; TokenCat goes online only to check GitHub for updates (can be turned off).
- **No prompt storage.** Sessions carry counts, states, labels and host names only — there is no field for prompt or response text. OTLP attributes are read through an allowlist, and prompt/completion/message keys (`gen_ai.prompt*`, `gen_ai.completion*`, `gen_ai.input.messages`, …) are dropped explicitly. Endpoints are reduced to a bare host, so URL paths, queries and credentials never reach a snapshot.
- **Honest measurement.** A tok/s speed appears only when it was genuinely measured (streaming, OTLP or telemetry timing with a positive duration and positive output tokens). Nothing is estimated from log timestamps, and OS-detected sessions have no usage. Anything unmeasured is shown as `—`.
- **Reads only.** TokenCat doesn't edit your agents' configuration. Settings from v0.x are imported read-only once.

## Install

Releases are on the [latest release page](https://github.com/seuput-inc/TokenCat/releases/latest), with the SHA-256 of every file in the notes.

### macOS

Apple silicon and Intel Macs (universal binary).

1. Download **TokenCat-macOS.zip**, unzip it and move `TokenCat.app` to **Applications**.
2. The app is ad-hoc signed without Apple notarization, so allow it once: on macOS 15 and later, open it, then **System Settings › Privacy & Security › Open Anyway**; on earlier versions, Control-click the app and choose **Open**.

### Windows

Windows 10 and 11 (x64). There's no installer. TokenCat uses the Microsoft Edge WebView2 Runtime, which Windows 11 already includes.

1. Extract **TokenCat-Windows.zip** (`TokenCat.exe` and `LICENSE`) to `%LOCALAPPDATA%\Programs\TokenCat` and run `TokenCat.exe` from there. Run from inside the zip or a temporary folder, it can't update itself.
2. The app isn't code-signed: if SmartScreen appears, click **More info › Run anyway**. With Smart App Control on (Windows 11), unsigned apps can't run.
3. Windows 11 puts new tray icons under **^**: drag the cat onto the taskbar to keep it in view.

### Settings and data

| | Windows | macOS |
|---|---|---|
| v2 settings | `%LOCALAPPDATA%\TokenCat\v2-config.json` | `~/Library/Application Support/TokenCat/v2-config.json` |

The Settings screen turns the OS detector, OTLP ingest, the Momo collector and automatic update checks on or off and picks the language (Korean/English). Idle and stale timeouts and environment overrides for agent homes (`idle_timeout_secs`, `stale_timeout_secs`, `env_overrides`) are in the same file.

## Updating from v0.x

Nothing to do. When a v2 release is published, TokenCat 0.9.0 or later offers it like any other update (the **Update** button or the automatic check), because v2 keeps the release contract the v0.x updaters verify:

- the same tag format (`v<X.Y.Z>`), asset names (`TokenCat-macOS.zip`, `TokenCat-Windows.zip`, and `TokenCat.zip` for Mac apps up to 0.18.1) and zip layouts (`TokenCat.app` at the root; flat `TokenCat.exe` + `LICENSE`);
- the same identity and version checks: bundle ID `dev.seuput.TokenCat` and `CFBundleShortVersionString` on macOS, `ProductVersion` on Windows, a universal and code-signature-valid bundle, and the GitHub SHA-256 digest of every asset.

The app is replaced in the same place (`/Applications/TokenCat.app` or `%LOCALAPPDATA%\Programs\TokenCat\TokenCat.exe`), relaunched, and v2 cleans up the leftovers of the v0.x update (`TokenCat.exe.old`, `TokenCat.update\`). The language and automatic-update settings are imported once from v0.x; the v0.x files are only read. OTLP settings v0.x added to your clients keep working, since v2 listens on the same `127.0.0.1:16493`. v2 updates itself the same way, with mandatory SHA-256 verification, backup and rollback.

## Architecture

```text
                 ┌──────────────── tokencat-daemon (CentralRuntime) ────────────────┐
 agent logs ───► │ tokencat-parsers   ─┐                                            │
 OTLP / events ► │ tokencat-ingest    ─┼──► tokencat-core CentralHub ──► snapshots ─┼──► app/ (Tauri v2 tray + dashboard)
 OS sockets ───► │ tokencat-detectors ─┤        (one session list)                  │    tokencatd (headless)
 GitHub ───────► │ tokencat-updater   ─┘                                            │
                 └──────────────────────────────────────────────────────────────────┘
```

| Path | Contents |
|---|---|
| `crates/tokencat-core` | Domain model, the thread-safe `CentralHub` that fuses every source, list-price cost estimates, collector/parser/updater traits, the privacy and honest-speed guarantees |
| `crates/tokencat-ingest` | Loopback HTTP server: OTLP/HTTP JSON (`gen_ai.*`), `POST /v1/events`, `/v1/health`, `/v1/snapshot`, `/v1/stream` (SSE) |
| `crates/tokencat-detectors` | OS-level LLM connection detector, known endpoints and local runtime ports, home and WSL path resolution |
| `crates/tokencat-parsers` | Session log parsers (Claude Code, Codex, omp, Antigravity) with a file watcher, and the Momo collector |
| `crates/tokencat-updater` | GitHub release client, SHA-256 verification, safe extraction and in-place swap with rollback, v0.x settings migration |
| `crates/tokencat-daemon` | `CentralRuntime` that wires the collectors into one hub, config store, and the headless `tokencatd` binary |
| `app/` | Tauri v2 + React app: tray icon, flyout and dashboard (`app/src-tauri` is the `tokencat-app` crate, binary `TokenCat`). See [`app/README.md`](app/README.md) (Korean) |
| `app/previews/` | Screenshots rendered from demo data |
| `Assets/` | Source pixel art (runner sheets, heads, icons) and its deterministic generator |
| `v0.26.0` tag | The v0.x apps (Swift for macOS, .NET for Windows), removed from v2 and kept in Git history |

Previews (rendered with `?demo=1`): [flyout, dark](app/previews/flyout-dark.png) · [flyout, light](app/previews/flyout-light.png) · [dashboard, dark](app/previews/dashboard-dark.png) · [dashboard, light (English)](app/previews/dashboard-light-en.png) · [settings, dark](app/previews/settings-dark.png) · [widget, dark](app/previews/widget-dark.png) · [widget, light](app/previews/widget-light.png) · [cat skins](app/previews/cat-skins.png)

## Development

Needs a stable Rust toolchain (1.88 or later, edition 2024) and Node.js 24. On Windows, the MSVC build tools; on macOS, the Xcode command-line tools.

```sh
# Frontend first: cargo embeds app/dist into the executable.
cd app && npm ci && npm run build && cd ..

cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked

# The desktop app (binary: target/release/TokenCat or TokenCat.exe)
cargo build --release -p tokencat-app --locked
target/release/TokenCat --self-test        # isolated end-to-end hub test + app config/resource checks; prints PASS, exit 0

# Headless hub
cargo run -p tokencat-daemon --bin tokencatd -- --self-test
cargo run -p tokencat-daemon --bin tokencatd -- --daemon     # run the hub until Ctrl+C
cargo run -p tokencat-daemon --bin tokencatd -- --snapshot   # print the current snapshot as JSON
```

UI work: `cd app && npm run dev` opens a browser preview with demo data when there's no Tauri IPC, and `npm run tauri dev` runs the app against the Vite dev server. On macOS, `npx tauri build --bundles app` (in `app/`) makes `TokenCat.app`. Set `TOKENCAT_LOG=debug` for logs on stderr.

CI: [`rust.yml`](.github/workflows/rust.yml) runs the tests, clippy, the release build and `--self-test` on Windows and macOS for every change to `crates/` or `app/`.

## Releasing

[`release.yml`](.github/workflows/release.yml) publishes a release when the version changes on `main`:

1. Set the same version in **all three** files: `Cargo.toml` (`[workspace.package] version`), `app/src-tauri/tauri.conf.json` (`version`) and `app/package.json` (`cd app && npm version --no-git-tag-version <X.Y.Z>`, which also updates `package-lock.json`).
2. Refresh `Cargo.lock` (`cargo check --workspace`) — every build runs with `--locked`.
3. Add a `## <X.Y.Z>` entry to [`CHANGELOG.md`](CHANGELOG.md); it becomes the release notes.
4. Merge to `main`. The workflow checks that the versions agree, that the tag doesn't exist yet and that the version is newer than the latest release, then builds and checks both platforms (tests, clippy, `--self-test`, `ProductVersion`, `Info.plist` bundle ID and version, universal binary, code signature, zip layout), publishes a draft, verifies the GitHub digests and only then makes it the latest release.

Only plain `X.Y.Z` versions are published. A prerelease version such as `2.0.0-alpha.1` runs both builds as a rehearsal but is never released, because v0.x updaters would read it as `2.0.0`.

## License

The source and the TokenCat-generated assets in this repository are released under the [MIT License](LICENSE). TokenCat uses no images or code from RunCat, and isn't an official tool of any AI provider or agent.
