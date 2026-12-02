# Development

Setup, commands, testing and CI. Code rules are in [AGENTS.md](../AGENTS.md).

## Prerequisites

| Tool | Version | Notes |
|---|---|---|
| Rust | stable, pinned in `rust-toolchain.toml` | Install with [rustup](https://rustup.rs). |
| Node.js | 22 LTS or later | npm comes with it. No other package manager. |
| CMake, Ninja, NASM, pkg-config, a C/C++ compiler | recent | Needed by crates that build C libraries (libheif, libwebp, libarchive). |

Per platform:

- **macOS:** Xcode Command Line Tools (`xcode-select --install`), then `brew install cmake ninja nasm pkg-config`.
- **Windows:** Visual Studio 2022 Build Tools with "Desktop development with C++", WebView2 (preinstalled on Windows 11), CMake, Ninja and NASM.
- **Linux (Debian/Ubuntu):**
  ```sh
  sudo apt install build-essential curl wget file cmake ninja-build nasm pkg-config \
    libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
  ```

Optional: LibreOffice, to work on Office conversions.

## First run

```sh
npm install
npm run heif            # builds static libheif with its codecs into .deps/heif (once, a few minutes)
npm run libarchive      # builds static libarchive and liblzma into .deps/heif (once, about a minute; after npm run heif)
npm run sidecars        # downloads FFmpeg, MuPDF, Ghostscript, pandoc for your platform
npm run dev             # starts the app with hot reload
```

`npm run heif` runs `scripts/build-heif.sh`, which builds libde265, x265, libaom and libheif from checksummed sources. `.cargo/config.toml` points pkg-config at the result, so `cargo` links it statically; a build without it fails with "libheif not found". The script skips the work when `.deps/heif` already matches it. On Windows, libheif comes from vcpkg instead: `vcpkg install libheif[hevc,aom]:x64-windows-static-md`, with `VCPKG_ROOT` set and `VCPKGRS_TRIPLET=x64-windows-static-md`.

`npm run libarchive` runs `scripts/build-libarchive.sh` the same way for libarchive and liblzma; zlib, bzip2, iconv and (on Linux) OpenSSL come from the system. It installs into `.deps/heif` so one pkg-config path finds both, and a rebuild of libheif removes it, so run it after `npm run heif`. On Windows, `compress-tools` uses vcpkg: `vcpkg install libarchive[core,bzip2,lzma]:x64-windows-static-md`.

`npm run sidecars -- --stub` creates empty placeholder sidecars. Use it when you only need the app to compile, for example for lint and unit tests.

## Commands

| Command | What it does |
|---|---|
| `npm run dev` | Run the app in development mode. Regenerates `ui/src/bindings.ts`. |
| `npm run build` | Build a release bundle for the current platform. |
| `npm run check` | Everything CI checks: `check:rust` and `check:ui`. Run before every PR. |
| `npm run check:rust` | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` |
| `npm run check:ui` | `biome ci`, `tsc --noEmit`, `vitest run` |
| `npm run fix` | `cargo fmt` and `biome check --write` |
| `npm run test:engines` | Sidecar integration tests (`cargo test -p mikasa-engines -- --ignored`). Needs real sidecars. |
| `npm run bindings` | Regenerate `ui/src/bindings.ts` without starting the app. |
| `npm run sidecars` | Download sidecars listed in `scripts/sidecars.json`. |

## Sidecars

`scripts/sidecars.json` is the single list of bundled tools. Each entry has a name, version, license, source-code URL, and per-target download URL with SHA-256 checksum (or `"build"` where no usable prebuilt binary exists; those targets get an empty stub, which counts as missing at runtime). Pass `--target <triple>` to fetch for another platform.

`scripts/fetch-sidecars.mjs` downloads, verifies checksums, and places binaries at `src-tauri/binaries/<name>-<rust-target-triple>[.exe]`, the layout Tauri's `externalBin` expects. It also writes the third-party notices file bundled with the app, from the tools and from the `libraries` list (the C libraries linked into the app, built by `scripts/build-heif.sh`, `scripts/build-libarchive.sh` and the `webp` crate, and the bundled fonts, which carry an optional `copyright` line). Add a library there when a build script gains one or the UI bundles a new font.

Tools without official binaries for a target are built from source by `scripts/build-sidecar.sh <tool>`, which checks the source against `sourceSha256`, builds for the host (on Windows, from Git Bash with Visual Studio's MSVC) and fails if the result links non-system libraries. The manually triggered `Sidecars` workflow (`.github/workflows/sidecars.yml`) runs it on each runner and publishes the binaries to the release `sidecars-<name>-<version>`, adding only assets the release does not have yet; the matching `sidecars.json` targets point at those assets with `"archive": "none"`.

To update a sidecar: change its version, URLs and checksums in `sidecars.json` (for built tools, also `sourceSha256`, then run the `Sidecars` workflow and take the new asset checksums from its log), run `npm run sidecars`, run `npm run test:engines`.

## Testing

- Run `npm run check` before pushing.
- Put small fixtures in `tests/fixtures/`, under 100 KB each. Where possible, generate inputs inside the test instead (for example, create a 16×16 PNG in code).
- Clean Paste samples: copy real content from the source app, save the clipboard HTML as `crates/clean/tests/samples/<source>-<case>.input.html`, write the expected clean result next to it as `.expected.html`.
- The Clean Paste speed test (NFR-4) only runs in a release build: `cargo test -p mikasa-clean --release`.
- Engine tests that need sidecars: mark with `#[ignore = "needs sidecars"]`.
- Engine tests that need LibreOffice: mark with `#[ignore = "needs LibreOffice"]` and return early when `libreoffice::find_soffice` finds nothing, so `npm run test:engines` passes without it.
- UI tests: Vitest with Testing Library. Mock Tauri commands with the helpers in `ui/src/test/`.

## CI

`.github/workflows/ci.yml` runs on every push to `main` and every pull request, on Ubuntu:

1. Rust: install toolchain and Linux packages, build libheif and libarchive (`scripts/build-heif.sh`, `scripts/build-libarchive.sh`, cached by the scripts' hashes), stub sidecars, `npm run check:rust`.
2. UI: `npm ci`, `npm run check:ui`.
3. Bindings: regenerate and fail if `ui/src/bindings.ts` changed.

Each job skips itself until the files it checks exist, so CI is green before the project is scaffolded.

## Releases
Pushing a tag `v<version>` (the version in `Cargo.toml`) runs `.github/workflows/release.yml`:
1. Creates a draft GitHub release with generated notes. Tags with a suffix, such as `v0.1.0-rc.1`, make a pre-release.
2. Builds on macOS arm64 (`macos-15`), macOS x64 (`macos-15-intel`), Windows x64 (`windows-2022`, libheif and libarchive from vcpkg) and Linux x64 (`ubuntu-22.04`, so the AppImage runs on the oldest supported glibc), each with its real sidecars.
3. `tauri-action` uploads `.dmg`, `.msi`, setup `.exe`, `.AppImage`, `.deb` and `.rpm` to the draft. When the repository secret `TAURI_SIGNING_PRIVATE_KEY` is set, it also uploads the signed updater bundles and `latest.json`.
4. `scripts/package-manifests.mjs` writes the Homebrew cask (`Casks/mikasa.rb`) and the winget manifests (`manifests/n/NyanLinHtutRain/Mikasa/<version>/`) from the draft's asset digests, and the run uploads them as the workflow artifact `packages-<tag>`.
macOS builds are ad-hoc signed (`signingIdentity: "-"`), nothing else is signed (D-7). A maintainer checks the artifacts and publishes the draft by hand. The update check (FR-53) reads `latest.json` from the latest published, non-pre-release release.

### Updater key
Updates are verified with a Tauri updater key pair, set up once:
1. `npx tauri signer generate -w ~/.tauri/mikasa.key` and keep the private key and its password safe. A lost key means existing installs can no longer update.
2. Put the public key (`~/.tauri/mikasa.key.pub`) in `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`.
3. Add the repository secrets `TAURI_SIGNING_PRIVATE_KEY` (the private key file's content) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

Without the public key, Mikasa still finds updates but refuses to install them.

### Homebrew and winget
After publishing a release, copy the files from its `packages-<tag>` artifact:
- Homebrew: commit `Casks/mikasa.rb` to the `NyanLinHtutRain/homebrew-tap` repository. Users then run `brew install --cask nyanlinhtutrain/tap/mikasa`.
- winget: run `winget validate <version folder>` on Windows, then open a pull request with the folder in `microsoft/winget-pkgs`.

## Branches and pull requests

- `main` is always releasable. Work happens on `issue-<number>-<slug>` branches.
- Squash-merge PRs. The squash title is a Conventional Commit.
- A PR needs green CI before merge.

## Debugging

- Logs: macOS `~/Library/Logs/io.github.nyanlinhtutrain.mikasa/`, Windows `%LOCALAPPDATA%\io.github.nyanlinhtutrain.mikasa\logs\`, Linux `~/.local/share/io.github.nyanlinhtutrain.mikasa/logs/`.
- Set `RUST_LOG=mikasa=debug` for verbose logs in development.
- Open the webview developer tools with right-click > Inspect in development builds.
