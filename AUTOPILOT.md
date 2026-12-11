# AUTOPILOT.md

Project-wide direction for the unattended agent working on TokenCat. This guide sets priorities and taste. The repository's own rules files (README, contributor notes, any CLAUDE.md or AGENTS.md, CI config) win over this guide wherever they disagree.

## Goals and roadmap

TokenCat is a free, open-source tray app: a pixel cat that shows what AI agents and apps (Claude Code, Codex, omp, Antigravity, Momo and anything that speaks GenAI OpenTelemetry) are doing right now, with sessions, token usage, measured speeds and cost estimates. Since v2 it is one Rust workspace (`crates/`) with a Tauri v2 + React app (`app/`) for the macOS menu bar and the Windows notification area. Data stays local; privacy is a core promise. The v0.x Swift and .NET apps live only in Git history (tag `v0.26.0`).

Direction:
- Make the live status trustworthy: correct attribution, honest timestamps and live/stale state, speeds that are measured, never guessed.
- Keep the flyout and dashboard readable as the number of projects and sessions grows.
- Keep macOS and Windows behavior in step through the shared Rust core and app.
- Keep builds fast and the app light on CPU, memory and battery.

## Area priorities

1. **Bugs (highest):** wrong or stale data undermines the whole product. Fix correctness first, and add a regression test with the fix.
2. **Tests:** write a failing test first, then fix. Keep `--self-test` covering the end-to-end hub path.
3. **Performance:** a tray app must stay near-idle. Avoid polling creep and redundant file reads.
4. **Design/UI:** polish on a small surface (tray, flyout, dashboard, settings). Keep `app/previews/` consistent with real UI changes.
5. **Features:** welcome when they serve "what are my agents doing right now." Prefer small, local, privacy-preserving additions.
6. **Refactoring:** only when it unblocks a fix or a measurable speed or clarity gain.
7. **Docs:** keep README.md and README.ko.md in sync with user-visible changes. Keep it brief.

## Do not touch

- `LICENSE`, and release or signing credentials of any kind.
- The release contract in `.github/workflows/release.yml` (tag, asset names, zip layout, digests, `ProductVersion`): installed v0.x and v2 updaters depend on it.
- Anything that sends user data off the machine: no new network calls, telemetry or uploads. The ingest server stays on loopback.
- Reading or modifying agents' credential or token contents beyond what existing code already does. Never log secrets.
- Version bumps and release publishing unless a rules file explicitly tells you to.
- Generated files and binary assets except when a change genuinely requires regenerating them.
- Deleting or weakening existing checks to make them pass.

## Done means

All of these pass before a commit (see README › Development):

```sh
cd app && npm ci && npm run build && cd ..
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo build --release -p tokencat-app --locked
target/release/TokenCat --self-test
```

New or changed behavior has a test that fails without the change. Commit style: one focused change per commit, short subject stating what changed and why, following the language and prefix convention of recent commits (`fix:`, `ci:`, `feat:` …).

## Taste

- Small, readable diffs; match the surrounding Rust and TypeScript style.
- The UI is calm and compact: a pixel-cat identity, restrained color, short labels. Group by project rather than repeating names.
- Accessibility counts: keep labels meaningful.
- Comments explain why, not what. No dead code, no speculative abstractions.
- User-facing strings go through the existing English and Korean localization.

## Release

Follow README › Releasing: set the same `X.Y.Z` in `Cargo.toml`, `app/src-tauri/tauri.conf.json` and `app/package.json` (with `package-lock.json`), refresh `Cargo.lock`, add `## X.Y.Z` on top of `CHANGELOG.md`, and merge to `main`; `release.yml` builds, checks and publishes. Prerelease versions are never published. A failed run is fixed in a new commit, never published by hand.
