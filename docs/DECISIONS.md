# Decisions

Short records of choices that shape the project. Add a new entry instead of editing an old one when a decision changes; mark the old one **Superseded by D-n**.

## D-1 Tauri 2 with a Rust backend and React UI

**Context:** one codebase for macOS, Windows and Linux, small downloads, native file and process access.
**Decision:** Tauri 2. Rust for all file work, React with TypeScript for the UI.
**Why not others:** Electron bundles Chromium (150 MB+ before any engine). Swift is macOS only. Flutter and Qt have weaker web-style UI tooling and smaller contributor pools for this kind of app.

## D-2 GPL-3.0 license

**Decision:** the project is GPL-3.0.
**Why:** it lets us bundle the GPL builds of FFmpeg and pandoc and the AGPL tools MuPDF and Ghostscript, and it keeps forks of a free app free.

## D-3 Fully offline

**Decision:** no servers, accounts or telemetry. The only network call is an opt-in update check against GitHub Releases.
**Why:** privacy is the main reason people choose a local converter, and it keeps running costs at zero.

## D-4 Grids instead of drag gestures

**Decision:** a normal window with tile grids: pick files, pick an operation.
**Why:** discoverable, works the same on every platform, accessible by keyboard, and needs no global mouse monitoring or special permissions.

## D-5 Engines: crates first, sidecars for heavy tools, one engine per job

**Decision:** use Rust crates compiled into the app where a good one exists. Use bundled command-line tools for FFmpeg, MuPDF, Ghostscript and pandoc. Each job has exactly one engine (see the Engines table in ARCHITECTURE.md).
**Why:** crates are fast and simple to ship. The sidecar tools have no Rust equivalent of similar quality, and running them as child processes isolates crashes (NFR-11) and keeps license boundaries clear.
**Trade-off:** sidecars make the download large (estimated 250–350 MB installed). Accepted for v1 so everything works offline from the first launch.

## D-6 LibreOffice is not bundled

**Decision:** Office-to-PDF and PDF-to-Office use a LibreOffice the user installs. The UI explains how when it is missing.
**Why:** LibreOffice is over 500 MB. Bundling it would more than double the download for features many users never use.

## D-7 No code signing for now

**Decision:** releases are unsigned. The README explains the one-time "Open Anyway" / "Run anyway" step.
**Why:** signing costs money on macOS ($99 per year) and Windows. It can be added later without code changes. Free signing for open source (SignPath Foundation) can be applied for once the project has releases.

## D-8 Typed IPC with tauri-specta

**Decision:** Rust types and commands are exported to `ui/src/bindings.ts`.
**Why:** one definition of every shared type. The UI cannot drift from the backend.

## D-9 Backend-described UI

**Decision:** the backend sends operation descriptors and option schemas; the UI renders them generically.
**Why:** adding an operation is a Rust-only change, and format knowledge lives in one place.

## D-10 Biome and npm

**Decision:** Biome for TypeScript lint and format. npm as the only package manager.
**Why:** one fast tool instead of ESLint plus Prettier, and npm ships with Node so contributors install nothing extra.

## D-11 App identifier

**Decision:** bundle identifier `io.github.nyanlinhtutrain.mikasa`.
**Why:** tied to the GitHub account the project lives under; it does not claim a domain we do not own.

## D-12 HEIC and AVIF through a prebuilt static libheif with libaom

**Context:** `libheif-sys` links a libheif found by pkg-config (vcpkg on Windows), and its embedded build still links the codecs dynamically. dav1d needs Meson and rav1e's C API needs cargo-c, two extra build tools.
**Decision:** `scripts/build-heif.sh` builds static libde265, x265, libaom and libheif into `.deps/heif`, and `.cargo/config.toml` points pkg-config at it. libaom does both AV1 encode and decode instead of dav1d and rav1e.
**Why:** every codec builds with CMake alone, the app has no runtime library dependencies, and one script serves developers, CI and release builds.
**Trade-off:** a one-time native build of a few minutes before the first `cargo build`, and Windows uses vcpkg's libheif instead of the script.

## D-13 Archive extraction through a prebuilt static libarchive

**Context:** `compress-tools` links a libarchive found by pkg-config (vcpkg on Windows) and probes it without `--static`. System and Homebrew builds pull in many optional libraries.
**Decision:** `scripts/build-libarchive.sh` builds a static libarchive with only zlib, bzip2, liblzma (built static too), iconv and the platform crypto into `.deps/heif`, and moves its private libraries into `Libs` so the non-static probe links them.
**Why:** no runtime libarchive dependency, same approach as D-12, and sharing the libheif prefix keeps one `PKG_CONFIG_PATH` without rebuilding libheif.
**Trade-off:** libarchive cannot decrypt RAR or 7Z, so only password-protected ZIP files open.
## D-14 Fonts through fontsource packages
**Context:** The redesign needs Fraunces (titles) and Figtree (body and controls) inside the offline app. Both are SIL OFL 1.1.
**Decision:** Install `@fontsource-variable/fraunces` and `@fontsource-variable/figtree` as dev dependencies and import their default-axis CSS in `global.css`. Vite copies the woff2 files into the app bundle. Both fonts are listed in `scripts/sidecars.json` `libraries`, so the About screen shows their OFL notices.
**Why:** versions are pinned in `package-lock.json`, no font binaries live in git, and the woff2 files keep the OFL notice in their name tables. The wrappers are MIT, which is compatible with GPL-3.0.
**Trade-off:** the latin, latin-ext and vietnamese subsets of each font are bundled (about 100 KB of woff2 in total), and only the weight axis is used, with no italics.
## D-15 Clean Paste screen: editable area and inline style attributes
**Context:** The screen must keep the clipboard's HTML, which a plain textarea does not show or edit, and the result must show the font the cleaner sets as an inline `style`.
**Decision:** The paste box is a `contenteditable` element. On a paste into an empty or fully selected box, the clipboard's `text/html` and `text/plain` are sent as they are. After any edit, the box's own HTML is sent if rich content was pasted, otherwise its text. The result is shown in a `sandbox=""` iframe. The CSP gets `style-src-attr 'unsafe-inline'`.
**Why:** the HTML survives edits and every cleaning step stays in `mikasa-clean`. Without the directive the browser drops the font style in the iframe, which a headless run confirmed.
**Trade-off:** inline `style` attributes are allowed everywhere in the app. Scripts and `<style>` elements stay blocked.
