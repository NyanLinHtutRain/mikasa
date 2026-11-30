# AGENTS.md

Rules for every contributor, human or AI agent. Read this file fully before writing code.

## Read first

1. This file.
2. The GitHub issue you are working on. It is the scope of your change.
3. The docs the issue links to. Usually [ARCHITECTURE.md](docs/ARCHITECTURE.md) and the relevant section of [FEATURES.md](docs/FEATURES.md).
4. [DEVELOPMENT.md](docs/DEVELOPMENT.md) for commands.

Each fact lives in exactly one doc. If two docs seem to disagree, the owner wins:

| Topic | Owner |
|---|---|
| What a feature does, its formats and options | `docs/FEATURES.md` |
| Behavior rules and quality targets | `docs/REQUIREMENTS.md` |
| Code layout, modules, engines, data flow | `docs/ARCHITECTURE.md` |
| Commands, setup, CI, testing | `docs/DEVELOPMENT.md` |
| Why something was chosen | `docs/DECISIONS.md` |
| Order of work, issue list | `docs/ROADMAP.md` |

## Workflow

1. One issue per pull request. Do not fix unrelated things in the same PR; open an issue instead.
2. Branch name: `issue-<number>-<short-slug>`, for example `issue-14-image-convert`.
3. Commits use [Conventional Commits](https://www.conventionalcommits.org): `feat(image): add WebP output`.
4. Before opening a PR, run `npm run check` and make sure it passes. CI runs the same checks.
5. PR description: link the issue with `Closes #<number>`, list what changed, and say how you tested it.
6. Every acceptance criterion in the issue must be met, or the PR must say which one is not and why.
7. If an issue depends on another issue that is not merged, stop and say so.

## Code rules

### Keep it clean

- Write code that explains itself through names. Comments only for *why*, never for *what*.
- No comment longer than two lines. No banner comments, no commented-out code, no TODOs without an issue number (`// TODO(#42): ...`).
- Doc comments (`///`, `/** */`) only on public items whose purpose is not obvious from the name and signature. One line is the norm.
- Small functions, small files. If a file passes about 300 lines, split it by responsibility.
- No dead code, unused dependencies or speculative abstractions. Build what the issue asks for.

### No duplication

Before adding anything, search the codebase (`rg <term>`) for an existing implementation. Reuse or extend it.

These have exactly one source of truth. Never redefine them elsewhere:

| Thing | Single source |
|---|---|
| File formats and families | `crates/core/src/catalog/formats.rs` |
| Which conversions exist and which engine runs them | `crates/core/src/catalog/conversions.rs` |
| Operation descriptors (tools and conversions shown in the grid) | The operation registry in `crates/core/src/operations/` |
| Output file naming and conflict handling | `crates/core/src/output.rs` |
| Settings shape and defaults | `crates/core/src/settings.rs` |
| Running external tools (sidecars) | `crates/core/src/sidecar.rs` |
| Encoder presets for FFmpeg | `crates/engines/src/ffmpeg/presets.rs` |
| HTML cleaning | `crates/clean` |
| Types shared with the UI | Rust types, exported to `ui/src/bindings.ts` by tauri-specta |

The UI never hardcodes format lists, operation lists or option fields. It renders what the backend describes.

`ui/src/bindings.ts` is generated. Never edit it by hand.

### Rust

- Stable Rust, edition 2024. `cargo fmt` and `cargo clippy -- -D warnings` must pass.
- Errors: `thiserror` in library crates, never `unwrap()` or `expect()` outside tests and startup code.
- No `unsafe` outside `src-tauri/src/platform/`. Each `unsafe` block gets a one-line `// SAFETY:` note.
- Platform-specific code lives only in `src-tauri/src/platform/{macos,windows,linux}.rs` behind one shared interface.
- Long work runs in the job runner, never on the Tauri command thread.

### TypeScript and React

- Strict TypeScript. No `any`, no `@ts-ignore`.
- Function components and hooks only. App state in the Zustand store in `ui/src/state/`.
- Styling with CSS Modules and the CSS variables in `ui/src/styles/tokens.css`. No inline style objects except computed values.
- Every interactive element is reachable by keyboard and has an accessible name.
- Biome formats and lints. Do not add ESLint or Prettier.

### Dependencies

- Prefer the standard library and existing dependencies.
- A new dependency needs a reason in the PR description. Its license must be compatible with GPL-3.0.
- A new engine or sidecar also needs a row in the Engines table in `docs/ARCHITECTURE.md`.

## Product rules (never break these)

- **Never modify or overwrite the user's original file.** Outputs are new files.
- **Never send data over the network.** The only allowed network call is the opt-in update check.
- **Never block the UI.** Show progress for anything that can take more than half a second.
- Errors shown to users are plain sentences that say what failed and what to try. No stack traces.

## Tests

- New behavior ships with tests. Bug fixes ship with a test that fails before the fix.
- Rust unit tests sit next to the code. Engine integration tests live in `crates/engines/tests/`.
- Test fixtures are tiny (under 100 KB) and live in `tests/fixtures/`. Prefer generating them in the test over committing binaries.
- Tests that need sidecars are marked `#[ignore = "needs sidecars"]` and run with `npm run test:engines`.

## Docs

- If your change alters behavior described in a doc, update that doc in the same PR. Only the owning doc.
- Do not create new top-level docs without an issue asking for it.
