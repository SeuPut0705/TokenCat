English · [한국어](README.ko.md)

<p align="center">
  <img src="docs/images/icon.png" width="128" height="128" alt="TokenPet">
</p>

<h1 align="center">TokenPet</h1>

<p align="center">
  <b>A pixel pet in your menu bar or notification area that tells you<br>what every AI agent and LLM app on your computer is doing right now.</b>
</p>

<p align="center">
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/seuput-inc/TokenCat?style=flat-square&label=release&color=4b55c8"></a>
  <img alt="Rust · WPF · SwiftUI" src="https://img.shields.io/badge/Rust-WPF%20%2B%20SwiftUI-3b4252?style=flat-square">
  <img alt="macOS · Windows" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows-4b55c8?style=flat-square">
  <img alt="Privacy: local data" src="https://img.shields.io/badge/privacy-local%20data-4b55c8?style=flat-square">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-3b4252?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest/download/TokenCat-macOS.zip"><img alt="Download for macOS" src="https://img.shields.io/badge/Download-macOS-4b55c8?style=for-the-badge"></a>
  &nbsp;
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest/download/TokenCat-Windows.zip"><img alt="Download for Windows" src="https://img.shields.io/badge/Download-Windows%2010%2F11-3b4252?style=for-the-badge"></a>
  <br>
  <sub>Free and open source · <a href="#install">Install</a> · <a href="#updating-tokencat">Updating TokenCat</a></sub>
</p>

<p align="center">
  <a href="ui/windows/previews/widget-dark.png"><img src="ui/windows/previews/widget-dark.png" width="368" alt="Floating Windows widget"></a>
</p>

<p align="center">
  <a href="ui/windows/previews/flyout-dark.png"><img src="ui/windows/previews/flyout-dark.png" width="340" alt="Session dashboard and measured token speed"></a>
  &nbsp;
  <a href="ui/windows/previews/settings-dark.png"><img src="ui/windows/previews/settings-dark.png" width="340" alt="Themes, languages and six pets"></a>
</p>

<p align="center">
  <a href="ui/windows/previews/motion-dark.png"><img src="ui/windows/previews/motion-dark.png" width="640" alt="Pet motion at different speeds and on click"></a>
  <br>
  <sub>Native Windows previews rendered with sample data.</sub>
</p>

<p align="center">
  <a href="#what-tokenpet-detects">Detection</a> ·
  <a href="#privacy-and-honest-numbers">Privacy</a> ·
  <a href="#install">Install</a> ·
  <a href="#updating-tokencat">Updating TokenCat</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#development">Development</a> ·
  <a href="#releasing">Releasing</a>
</p>

---

**TokenPet v2.1.0** helps you keep track of several AI agents at once. Click the pet in the Windows tray or macOS menu bar to see which sessions are working, which need your input, how many tokens they used and the measured speed. Choose one of six pets and click it in the dashboard to see it jump.

Windows uses WPF and macOS uses SwiftUI. Both connect directly to the same Rust core and run without a WebView. Existing TokenCat users can [update in place](#updating-tokencat).

## What TokenPet detects

TokenPet doesn't need a list of supported apps to notice that something is talking to an LLM. Four sources feed the hub, from most to least detailed:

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

- **Local only.** The hub listens on loopback (`127.0.0.1:16493`) and refuses non-loopback binds, non-loopback `Host` headers and non-local browser `Origin`s. Nothing is uploaded; TokenPet goes online only to check GitHub for updates (can be turned off).
- **No prompt storage.** Sessions carry counts, states, labels and host names only — there is no field for prompt or response text. OTLP attributes are read through an allowlist, and prompt/completion/message keys (`gen_ai.prompt*`, `gen_ai.completion*`, `gen_ai.input.messages`, …) are dropped explicitly. Endpoints are reduced to a bare host, so URL paths, queries and credentials never reach a snapshot.
- **Honest measurement.** A tok/s speed appears only when it was genuinely measured (streaming, OTLP or telemetry timing with a positive duration and positive output tokens). Nothing is estimated from log timestamps, and OS-detected sessions have no usage. Anything unmeasured is shown as `—`.
- **Reads only.** TokenPet doesn't edit your agents' configuration. Settings from v0.x are imported read-only once.

## Install

Releases are on the [latest release page](https://github.com/seuput-inc/TokenCat/releases/latest), with the SHA-256 of every file in the notes.

### macOS

macOS 13 or later on Apple silicon and Intel Macs (universal binary).

1. Download **TokenCat-macOS.zip**, unzip it and move `TokenCat.app` to **Applications**.
2. The app is ad-hoc signed without Apple notarization, so allow it once: on macOS 15 and later, open it, then **System Settings › Privacy & Security › Open Anyway**; on earlier versions, Control-click the app and choose **Open**.

### Windows

Windows 10 and 11 (x64). The single executable includes the .NET 10 runtime and the Rust core.

1. Extract **TokenCat-Windows.zip** (`TokenCat.exe` and `LICENSE`) to `%LOCALAPPDATA%\Programs\TokenCat` and run `TokenCat.exe` from there. Run from inside the zip or a temporary folder, it can't update itself.
2. The app isn't code-signed: if SmartScreen appears, click **More info › Run anyway**. With Smart App Control on (Windows 11), unsigned apps can't run.
3. Windows 11 puts new tray icons under **^**: drag the pet onto the taskbar to keep it in view.

### Settings and data

| | Windows | macOS |
|---|---|---|
| v2 settings | `%LOCALAPPDATA%\TokenCat\v2-config.json` | `~/Library/Application Support/TokenCat/v2-config.json` |

Choose your pet, theme and language and check for updates in Settings. The shared configuration file stores collector settings, automatic update checks, timeouts and agent home overrides.

## Updating TokenCat

In TokenCat v2.0.x or v0.26.0, use **Update** or follow the automatic update prompt. The app replaces itself in the same location and relaunches. TokenPet reuses v2 settings and imports the language and automatic update preference from v0.x once. Local telemetry continues to use `127.0.0.1:16493`.

The download names and layouts stay compatible with installed updaters. The Windows ZIP contains `TokenCat.exe` and `LICENSE` at the root. The Mac ZIP contains `TokenCat.app` with bundle ID `dev.seuput.TokenCat`. The legacy `TokenCat.zip` is identical to `TokenCat-macOS.zip`. Updates verify each download against its SHA-256 digest before installation.

## Architecture

```text
                 ┌──────────────── tokencat-daemon (CentralRuntime) ────────────────┐
 agent logs ───► │ tokencat-parsers   ─┐                                            │
 OTLP / events ► │ tokencat-ingest    ─┼──► tokencat-core CentralHub ──► snapshots ─┼──► tokencat-ffi → WPF / SwiftUI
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
| `crates/tokencat-ffi` | C interface for runtime startup and shutdown, snapshots, system metrics, settings and updates |
| [`ui/kit/`](ui/kit/) | Shared design tokens, English and Korean labels and pixel pet frames |
| [`ui/windows/`](ui/windows/) | .NET 10 WPF widget and flyout, WinForms tray icon and [previews](ui/windows/previews/) |
| [`ui/macos/`](ui/macos/) | AppKit status item and SwiftUI popover |

## Development

Run these commands from the repository root with stable Rust and Cargo. The last command tests the headless hub on its own.

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo run --locked -p tokencat-daemon --bin tokencatd -- --self-test
```

### Windows · .NET 10 SDK + Rust MSVC

```powershell
./ui/windows/package.ps1
```

The script embeds `tokencat_ffi.dll` in a self-contained executable, checks its version, runs `--self-test` and produces `ui/windows/dist/TokenCat-Windows.zip`. See the [Windows guide](ui/windows/README.md) for preview rendering.

### macOS · Xcode + rustup + Python 3

```sh
./ui/macos/build-app.sh
swift test --package-path ui/macos
ui/macos/dist/TokenCat.app/Contents/MacOS/TokenCat --self-test
```

The build script combines arm64 and x86_64 Rust static libraries and Swift executables, bundles `ui/kit/*.json` and verifies the ad-hoc signature.

## Releasing

1. Change the `[workspace.package]` version in the root `Cargo.toml`. Windows `ProductVersion` and macOS `CFBundleShortVersionString` both come from this value.
2. Run `cargo check --workspace` to refresh `Cargo.lock` and add a `## X.Y.Z` entry to the [changelog](CHANGELOG.md).
3. Merge to `main`. [Release](.github/workflows/release.yml) calls [Rust](.github/workflows/rust.yml) to build, self-test and check both native packages. It verifies the SHA-256 digests of all three draft assets before publishing the latest release.

Only a new `X.Y.Z` higher than the latest release is published. Prerelease versions run the builds and checks only.

## License

The source and the TokenPet-generated assets in this repository are released under the [MIT License](LICENSE). TokenPet uses no images or code from RunCat, and isn't an official tool of any AI provider or agent.
