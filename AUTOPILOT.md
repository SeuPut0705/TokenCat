# AUTOPILOT.md

Project-wide direction for the unattended agent working on TokenCat. This guide sets priorities and taste. The repository's own rules files (README, contributor notes, any CLAUDE.md or AGENTS.md, CI config) win over this guide wherever they disagree.

## Goals and roadmap

TokenPet shows live sessions, token usage, measured speeds and cost estimates for AI agents and apps. It reads local sources for Claude Code, Codex, omp, Antigravity and Momo and accepts GenAI OpenTelemetry. Session data stays local.

The Rust workspace in `crates/` owns collection, aggregation, system metrics, configuration and updates. Both native clients call it through `tokencat-ffi`. Windows uses .NET 10 WPF and WinForms in `ui/windows/`. macOS uses SwiftUI and AppKit in `ui/macos/`. The clients share design tokens, translations and pet frames in `ui/kit/`.

Direction:
- Make the live status trustworthy: correct attribution, honest timestamps and live/stale state, speeds that are measured, never guessed.
- Keep the flyout and dashboard readable as the number of projects and sessions grows.
- Keep macOS and Windows behavior in sync through the shared Rust core and UI kit.
- Keep builds fast and the app light on CPU, memory and battery.

## Area priorities

1. **Bugs (highest):** wrong or stale data undermines the whole product. Fix correctness first, and add a regression test with the fix.
2. **Tests:** write a failing test first, then fix. Keep `--self-test` covering the end-to-end hub path.
3. **Performance:** a tray app must stay near-idle. Avoid polling creep and redundant file reads.
4. **Design/UI:** keep the tray, widget, popover and settings easy to scan. Refresh `ui/windows/previews/` with `--render-previews` when the Windows UI changes.
5. **Features:** welcome when they serve "what are my agents doing right now." Prefer small, local, privacy-preserving additions.
6. **Refactoring:** only when it unblocks a fix or a measurable speed or clarity gain.
7. **Docs:** keep README.md and README.ko.md in sync with user-visible changes. Keep it brief.

## Do not touch

- `LICENSE`, and release or signing credentials of any kind.
- The release contract in `.github/workflows/rust.yml` and `.github/workflows/release.yml`. Installed v0.x and v2 updaters depend on the tag format, asset names, ZIP layouts, digests, executable names, bundle identity and version metadata.
- Anything that sends user data off the machine: no new network calls, telemetry or uploads. The ingest server stays on loopback.
- Reading or modifying agents' credential or token contents beyond what existing code already does. Never log secrets.
- Version bumps and release publishing unless a rules file explicitly tells you to.
- Generated files and binary assets except when a change genuinely requires regenerating them.
- Deleting or weakening existing checks to make them pass.

## Done means

Before committing, run the shared checks and the native checks for your host from the repository root. The Rust workflow runs both platforms for code changes.

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

On Windows, use the Rust MSVC toolchain and .NET 10 SDK. The packaging script builds the release DLL, embeds it in `TokenCat.exe`, verifies `ProductVersion`, runs `--self-test` and checks the ZIP entries.

```powershell
./ui/windows/package.ps1
```

On macOS, use Xcode, rustup and Python 3. Build the universal app before running the Swift tests so the static Rust library is available.

```sh
./ui/macos/build-app.sh
swift test --package-path ui/macos
ui/macos/dist/TokenCat.app/Contents/MacOS/TokenCat --self-test
```

New or changed behavior has a test that fails without the change. Commit style: one focused change per commit, short subject stating what changed and why, following the language and prefix convention of recent commits (`fix:`, `ci:`, `feat:` …).

## Taste

- Keep diffs small and match the surrounding Rust, C#, XAML and Swift style.
- Keep the UI compact with pixel pets, restrained colors and short labels. Group sessions by project.
- Accessibility counts: keep labels meaningful.
- Comments explain why, not what. No dead code, no speculative abstractions.
- Keep English and Korean strings in `ui/kit/i18n.json`.

## Release

Follow [README › Releasing](README.md#releasing) for authorized releases.

1. Set `[workspace.package].version` in the root `Cargo.toml`. Both native builds derive their versions from it. Run `cargo check --workspace` to refresh `Cargo.lock` and add a bilingual `## X.Y.Z` entry to `CHANGELOG.md`.
2. Merge to `main` and push. The Release workflow calls the Rust workflow to build and verify both packages. It checks the three draft asset digests before publishing. Prerelease versions only run the build and checks.
3. Watch the Release run with `gh run watch <run-id> --exit-status`. Confirm that the latest release contains `TokenCat-Windows.zip`, `TokenCat-macOS.zip` and the identical Mac copy `TokenCat.zip`.

If a build fails, inspect `gh run view <run-id> --log-failed`, commit the fix and push it. If the fix leaves `Cargo.toml` unchanged and the tag is still absent, trigger `gh workflow run release.yml --ref main`. Never publish by hand.
