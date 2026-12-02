# Architecture

How Mikasa is built. Read the section for the area you are changing before writing code. The reasons behind the main choices are in [DECISIONS.md](DECISIONS.md).

## Overview

Mikasa is a [Tauri 2](https://v2.tauri.app) desktop app.

- **UI:** React and TypeScript, rendered in the system webview.
- **Backend:** Rust. A thin Tauri shell over plain Rust library crates.
- **Engines:** Rust crates compiled into the app, plus a few bundled command-line tools ("sidecars") run as child processes. LibreOffice is the only engine the user installs separately; on macOS, Apple Pages is also used when installed.

```
┌──────────────── UI (React, ui/) ────────────────┐
│ Home grid · File view · Editors · Jobs · Settings│
└───────────────▲──────────────┬───────────────────┘
        events  │              │ commands (typed, tauri-specta)
┌───────────────┴──────────────▼───────────────────┐
│ App shell (src-tauri/)                            │
│ commands · events · tray · hotkey · clipboard     │
│ windows · platform/{macos,windows,linux}          │
└───────────────▲──────────────┬───────────────────┘
                │              │
┌───────────────┴──────────────▼───────────────────┐
│ mikasa-core (crates/core/)                        │
│ catalog · detect · operations registry · jobs     │
│ output paths · settings · sidecar runner · errors │
└───────────────▲──────────────┬───────────────────┘
                │ implements   │ calls
┌───────────────┴──────────────▼───────┐  ┌──────────────────┐
│ mikasa-engines (crates/engines/)     │  │ mikasa-clean     │
│ image · heif · raw · svg · pdfwrite  │  │ (crates/clean/)  │
│ ffmpeg · mupdf · ghostscript · pandoc│  │ HTML cleaning    │
│ libreoffice · sheets · archive · qr  │  │ pure, no I/O     │
│ subtitles · pptx · metadata · tidy   │  └──────────────────┘
└──────────────────────────────────────┘
```

Dependency direction is strictly downward. `core` and `clean` never depend on Tauri. `engines` depends on `core` and `clean`. `src-tauri` depends on all three.

## Repository layout

```
.
├── AGENTS.md, README.md, LICENSE
├── Cargo.toml                 Rust workspace
├── rust-toolchain.toml
├── package.json               npm scripts, UI dependencies
├── biome.json, tsconfig.json, vite.config.ts
├── crates/
│   ├── core/                  mikasa-core
│   ├── clean/                 mikasa-clean
│   └── engines/               mikasa-engines
├── src-tauri/                 mikasa-app (Tauri shell)
│   ├── src/
│   │   ├── main.rs, lib.rs
│   │   ├── commands/          one file per command group
│   │   ├── events.rs
│   │   ├── tray.rs, hotkey.rs, clipboard.rs, windows.rs
│   │   └── platform/          mod.rs (interface), macos.rs, windows.rs, linux.rs
│   ├── capabilities/          Tauri permission files
│   ├── binaries/              fetched sidecars (git-ignored)
│   └── tauri.conf.json
├── ui/
│   ├── index.html, float.html
│   └── src/
│       ├── main.tsx, App.tsx, float.tsx
│       ├── bindings.ts        generated, do not edit
│       ├── strings.ts
│       ├── state/             Zustand store
│       ├── screens/           Home, Files, Settings, About, CleanPaste
│       ├── components/        Grid, FormatPill, ToolCard, ActionButton, CategoryCard, OptionsPanel, OptionField, JobsPanel, DropZone, ...
│       ├── editors/           ImageEditor, MediaEditor, PageOrganizer
│       └── styles/            tokens.css, global.css
├── scripts/
│   ├── sidecars.json          sidecar versions, URLs, checksums, licenses
│   └── fetch-sidecars.mjs
├── tests/fixtures/
└── docs/
```

## mikasa-core

### Catalog (`src/catalog/`)

- `formats.rs`: the `Format` enum (Jpg, Png, Heic, Mp4, Pdf, Docx ...) and `Family` enum (Image, Video, Audio, Pdf, Document, Slides, Spreadsheet, Subtitle, Archive). Each format has a stable id, label, extensions, MIME types and family.
  The same file also holds the `Category` enum (Image, Video, Audio, Pdf, Office, Subtitle, Archive), which is what Home shows. Each category has a label, icon, one-line description and one or more families (Office is Document, Slides and Spreadsheet). `Family::category()` is an exhaustive match, so a new family must be placed in a category. `list_families` returns `CategoryInfo` for every category.
- `conversions.rs`: the conversion table. Each row is `(inputs, output, steps, option set)`. Usually one step names one engine. A row can chain steps through intermediate formats in a temporary folder, for example PPTX → PDF (LibreOffice) → PNG (MuPDF). This table is the only place that decides which conversions exist. Adding a conversion means adding a row and, if needed, engine support. A row can also name a combine engine that joins several inputs into one file, such as images into one PDF. The last step's engine can write one file per page instead, such as PDF pages to PNG.

### Detection (`src/detect.rs`)

`inspect(path) -> FileInfo` reads the first bytes, matches signatures (the `infer` crate plus our own signatures for formats it lacks), and falls back to the extension. Container formats that share a signature (ZIP-based DOCX, XLSX, PPTX, EPUB, ODF, Pages) are told apart by reading the archive's entry list. Our signature checks live in `src/detect/`, one file per container kind (ZIP, OLE, ISO media, TIFF and RAW, text).

`FileInfo { path, name, size, format: Option<Format>, family: Option<Family>, is_dir, reason: Option<String> }`. `reason` says in a plain sentence why a file has no format: unsupported type, content that does not match its extension, empty or unreadable.

### Operations (`src/operations/`)

Everything in the Convert and Tools groups is an `Operation`.

```rust
pub trait Operation: Send + Sync {
    fn descriptor(&self) -> &OperationDescriptor;
    fn descriptor_for(&self, files: &[FileInfo]) -> OperationDescriptor; // defaults to descriptor()
    fn accepts(&self, files: &[FileInfo]) -> bool;
    fn grouping(&self, files: &[FileInfo], options: &OptionValues) -> Grouping; // PerFile or Combined
    async fn run(&self, ctx: &JobContext, inputs: &[FileInfo], options: &OptionValues)
        -> Result<JobOutput, OpError>;
}
```

`JobOutput { files: Vec<PathBuf>, text: Option<String>, table: Option<Vec<(String, String)>> }`. Most operations return files; QR reading returns text and metadata view returns a table (FR-27).

- The registry stores `Arc<dyn Operation>`, so the trait uses `#[async_trait]`.
- `OperationDescriptor { id, group, label, icon, description, options: Vec<OptionField>, editor: Option<EditorKind>, requires: Vec<EngineId>, platforms }`.
- `OptionField { key, label, kind, default, visible_if }`. Kinds: `Select`, `Number { min, max, step, unit }`, `Toggle`, `Text`, `Password`, `Color`, `FileSize`, `PageRanges`, `Order` (reorderable file list), `Edit` (an `EditSpec` produced by an editor).
- IDs are stable strings: `convert.png`, `image.resize`, `video.trim`, `pdf.merge`, `meta.edit`, `doc.tidy`.
- `Registry` holds all operations. `registry.for_files(&[FileInfo])` returns the descriptors the grid shows, already filtered by `accepts`, platform and engine availability.
- Conversions are not hand-written one by one. `operations/convert.rs` builds one `convert.<format>` operation per output format from the conversion table and dispatches each input to the engine its row names. Its `descriptor_for` lists only the options of rows that convert the selected files, so the SVG width shows only when an SVG is selected. Its `requires` likewise lists only the user-installed engines those rows' steps need (`ConvertEngine::requires`), so DOCX to PDF shows the LibreOffice note while PNG to PDF does not. An engine can also give a `note` for an output (`ConvertEngine::note`), which the job shows with its result, such as the best-effort warning on PDF to DOCX. When several files are selected and their rows share a combine engine, it adds a *Combine into one <format>* toggle (default on); with the toggle on, the operation runs as one Combined job named after the first file (`photo-combined.pdf`).
- `mikasa_engines::register_all(&mut Registry)` builds the conversion table from every engine's rows, registers the convert operations, and registers the engines' tool operations.

### Jobs (`src/jobs/`)

- `JobRunner` owns a queue and a `tokio::sync::Semaphore` sized from settings (FR-21).
- `JobContext` gives an operation: `progress(fraction, Option<stage>)`, `ask_password(prompt) -> Option<String>` and `ask_to_continue(prompt) -> bool` (FR-26, pause the job until the UI answers), a `CancellationToken`, the `OutputPlanner`, the `Sidecars` handle and a settings snapshot.
- `JobEvents` is a trait the app implements to emit `job:update` events. Core never imports Tauri.
- Cancellation kills child processes and deletes temporary outputs (FR-22).

### Output (`src/output.rs`)

`OutputPlanner` is the only code that decides output paths. It implements FR-31 to FR-34: location from settings, naming patterns, conflict numbering, and temp-file-then-rename commits. Operations ask it for a path, write to the temp path it returns, then call `commit`; `plan_folder` and `commit_folder` do the same for a folder output.

### Settings (`src/settings.rs`)

One `Settings` struct with serde defaults, stored as JSON in the OS app-config folder. Unknown or invalid fields fall back to defaults instead of failing. The app loads it once and passes snapshots to jobs. Options whose default follows a setting (image quality) get it from `Settings::apply_option_defaults`, both when operations are listed and when a job starts.

### Sidecars (`src/sidecar.rs`)

`Sidecars` resolves each tool's path once at startup (bundled path from the app; for LibreOffice, the `soffice` that `libreoffice::find_soffice` finds from the settings override, standard install paths or `PATH`; for Apple Pages, whether `iwork::pages_installed` finds it in an Applications folder, driven through `/usr/bin/osascript`) and runs it with `tokio::process`:

- arguments as a list, never through a shell;
- stdout and stderr streamed, with an optional line parser for progress;
- killed on cancellation;
- the last 4 KB of stderr attached to `OpError::EngineFailed` for the Details view, or returned by `run_for_log` on success for tools that print what they measured (ffmpeg's loudnorm).

### Errors (`src/errors.rs`)

`OpError` variants: `Unsupported`, `InvalidOptions`, `EngineMissing`, `EngineFailed`, `PasswordRequired`, `WrongPassword`, `Cancelled`, `FolderNotWritable`, `Io`. Each variant has one user message (NFR-8). The UI receives `{ code, message, details }`.

## mikasa-clean

Pure function crate for Clean Paste and Document tidy. No file, clipboard or process access.

```rust
pub enum Input { Html(String), Text(String) }
pub struct Options { pub style: Style, pub font: Option<String>, pub font_size: Option<f32> }
pub struct Output { pub html: Option<String>, pub text: String, pub markdown: Option<String> }
pub fn clean(input: Input, options: &Options) -> Output;
```

Pipeline:

1. **Parse:** HTML with `html5ever`. Plain text is checked for Markdown (`src/markdown/`) and rendered with `pulldown-cmark`, keeping raw HTML in it as literal text, then sanitized like any HTML; plain text that is not Markdown becomes paragraphs.
2. **Source fixes:** small rule sets for known sources, for example Word `MsoListParagraph` to real lists, the Google Docs `<b style="font-weight:normal">` wrapper, chat UI code-block wrappers and copy buttons. One module per source family (AI chats, Word, Google Docs, Notion) in `src/source/`. They run only when the HTML carries that family's markers, so HTML from other sources reaches the sanitizer unchanged.
3. **Sanitize:** `ammonia` with an allowlist of structural tags and the attributes `href`, `src`, `alt`, `colspan`, `rowspan`. All `style`, `class`, `id`, `font`, `color` and `bgcolor` are removed.
4. **Normalize:** unwrap meaningless `span` and `div`, repair tables (pad short rows, promote the first row to a header; `normalize/tables.rs`), merge adjacent identical inline tags, drop empty elements, fix whitespace and invisible characters (CLEAN-7).
5. **Render:** clean HTML (with the chosen font as a single wrapper style if set), plain text, and Markdown (via `htmd`). Rich HTML gets table borders and cell padding here, after sanitizing, so source styles still never survive. Markdown tables, whether typed or produced by `htmd`, are rewritten as aligned tables by `markdown/tables.rs`, which also repairs ragged Markdown before it is parsed.

Each step is a module with its own tests. Golden tests use real copied samples in `crates/clean/tests/samples/` (`<name>.input.html` and `<name>.expected.html`; text samples `<name>.input.md` with `.expected.html`, `.expected.md` and `.expected.txt`).

## mikasa-engines

One module per engine. A module contains the engine's adapter, its conversion support and the tool operations that use it. Tools that need two engines live with the engine that does most of the work and call the other through its public functions.

### Engines

| Engine | Kind | Used for | License |
|---|---|---|---|
| `image`, `imageproc`, `ab_glyph`, Tuffy font (`crates/engines/fonts/`) | crate, bundled font | JPG, PNG, TIFF, BMP, GIF; resize, rotate, crop, adjust, annotate, redact, collage | MIT / Apache-2.0, public domain (Tuffy) |
| `webp` (libwebp) | crate, builds C | WebP encode and decode | MIT / BSD-3 |
| `libheif-rs` (libheif + libde265 + x265 + libaom) | crate, static C build (`scripts/build-heif.sh`) | HEIC and AVIF encode and decode | LGPL-3.0, GPL-2.0+ (x265), BSD-2 (libaom) |
| `resvg` | crate | SVG rendering | Apache-2.0 / MIT |
| `rawler` | crate | Camera RAW decode | LGPL-2.1 |
| `little_exif` | crate | Image EXIF read, edit, remove | MIT / Apache-2.0 |
| `rxing` | crate | QR and barcode reading | Apache-2.0 |
| `pdf-writer` | crate | Images to PDF | MIT / Apache-2.0 |
| FFmpeg, ffprobe | sidecar | All video and audio conversions and tools, media metadata, subtitles, previews, waveforms | GPL-3.0 build |
| MuPDF `mutool` | sidecar | PDF render to images and SVG, text and HTML extraction, merge, split, reorder, rotate, delete pages, passwords, PDF metadata, thumbnails | AGPL-3.0 |
| Ghostscript `gs` | sidecar | PDF compression and PDF/A | AGPL-3.0 |
| pandoc | sidecar | Document conversions, RTF clipboard fallback, Clean Paste to DOCX, DOCX/ODT tidy input and output, PDF to Markdown and EPUB (from MuPDF HTML) | GPL-2.0+ |
| LibreOffice `soffice` | external, user-installed | DOCX, ODT, slides and spreadsheets to PDF; PPT and ODP to PPTX; PDF to DOCX and XLSX | MPL-2.0 |
| Apple Pages (through `osascript`) | external, macOS only, user-installed | DOCX to Pages, the last step of every Pages output | Proprietary, not bundled |
| `calamine` | crate | Read XLSX, XLS, ODS | MIT |
| `rust_xlsxwriter` | crate | Write XLSX | MIT / Apache-2.0 |
| `spreadsheet-ods` | crate | Write ODS | MIT / Apache-2.0 |
| `csv` | crate | Read and write CSV and TSV | MIT / Unlicense |
| `zip`, `tar`, `flate2` | crate | Create ZIP, TAR, TAR.GZ; read Pages and Keynote previews; write PPTX | MIT / Apache-2.0 |
| libarchive (`compress-tools`) | crate, static C build (`scripts/build-libarchive.sh`) | Extract ZIP, TAR, GZ, RAR, 7Z | BSD-2 / MIT |
| `html5ever`, `ammonia`, `pulldown-cmark`, `htmd` | crate | Clean Paste and tidy (in `mikasa-clean`) | MIT / Apache-2.0 |

Only one engine does each job. If you think a second engine is needed for a format that already has one, open an issue first.

### Engine modules

| Module | Contents |
|---|---|
| `image/` | Raster conversions, resize, rotate, compress, editor apply (crop, adjust, annotate, redact), collage |
| `heif/`, `raw/`, `svg/` | Decoders and encoders that feed `image/` |
| `pdfwrite/` | Images to PDF |
| `ffmpeg/` | Probe, progress parser, `presets.rs`, `containers.rs` (stream copy or re-encode per output container), video and audio conversions and tools, previews, waveform, subtitles |
| `mupdf/` | PDF rendering, extraction, page operations, passwords |
| `ghostscript/` | PDF compress, PDF/A |
| `pandoc/` | Document conversions |
| `libreoffice/` | Detection, headless conversion runner (a fresh user profile per job, so jobs run in parallel; 10-minute limit), PDF to DOCX through the Writer PDF import, PDF to XLSX from tables rebuilt out of MuPDF's text layout (Calc has no PDF import) |
| `sheets/` | Spreadsheet read and write |
| `archive/` | Create and extract |
| `pptx/` | PDF pages to PPTX |
| `iwork/` | Pages and Keynote preview extraction, Pages export on macOS |
| `metadata/` | The Metadata tool: dispatches view, edit and remove to `little_exif`, FFmpeg or MuPDF by family |
| `tidy/` | Document tidy: reads through pandoc or `pulldown-cmark`, cleans with `mikasa-clean`, writes back |
| `qr/` | QR reading |

### Editors and specs

Editor-based tools (crop, adjust, annotate, redact, trim, split, bleep, snapshot, video crop, page organize) receive an `EditSpec` as an option value. Specs are plain data defined in `crates/core/src/edit.rs`, for example `ImageEdit { crop, adjust, shapes, redactions }`, `MediaRanges { ranges, points }`, `PageEdit { pages: Vec<PageOp> }`. The UI builds them; engines apply them. Neither side duplicates the other's logic.

### Previews

Commands in `src-tauri/src/commands/preview.rs` produce preview files in the app cache folder: downscaled images, low-resolution media proxies (MP4 H.264 on macOS and Windows, WebM on Linux), audio waveforms (JSON peaks), and PDF page thumbnails. The UI loads them through Tauri's asset protocol, scoped to the cache folder. Previews are keyed to the file's path, size and modification time, so unchanged files reuse them; the folder is emptied at every launch.

## App shell (src-tauri)

### Commands

Grouped by file in `src/commands/`: `files` (inspect, list operations), `jobs` (start, cancel, list, answer password), `preview`, `settings`, `actions` (list and run file actions), `float` (a Float window's item and thumbnail), `clean` (Clean Paste: `clean_clipboard`, `paste_support`, and for the screen `clean_input`, `copy_cleaned` and `save_cleaned_docx`), `system` (engine availability, installed fonts, open, reveal), `update` (pending update, install and restart; also the background update check).

File actions are not operations: they run instantly and create no job. `actions.rs` describes them as `ActionDescriptor` lists filtered by platform, so the UI renders the Actions group the same generic way. All are exported with tauri-specta, which generates `ui/src/bindings.ts` in debug builds.

Commands return quickly. Anything slow is a job.

### Events

`job:update` (progress, status, outputs, error), `files:opened` (from CLI or second instance), `clean:done` (notice text), `update:available` (version of a found release). Event payload types are also exported with tauri-specta.

### Windows

- `main`: the app.
- `float-<n>`: Float windows (ACT-7), one per item, loading `ui/float.html`. Always on top, small, no decorations. `float_preview` returns the window's item with a thumbnail (an image, or a PDF's first page); other items show a file or folder icon and drag the app icon. Drag-out uses `tauri-plugin-drag` and copies the item.

### Platform layer

`platform/mod.rs` defines one interface; each OS file implements it:

```rust
pub trait Platform {
    fn share(&self, window: &WebviewWindow, paths: &[PathBuf]) -> Result<()>; // AirDrop on macOS, Share on Windows
    fn open_terminal(&self, dir: &Path) -> Result<()>;         // default terminal app
    fn paste(&self) -> Result<()>;                              // simulated Cmd/Ctrl+V
    fn can_paste(&self) -> PasteSupport;                        // permission or Wayland checks
    fn request_paste_permission(&self);                         // macOS Accessibility prompt
}
```

macOS uses `objc2` bindings, Windows uses the `windows` crate, Linux uses XTest through `x11rb` for paste and D-Bus and desktop conventions for the rest. All `unsafe` code in the project lives here.

Copy (ACT-3) and Copy path (ACT-5) write through the app's `SystemClipboard` (`clipboard.rs`) rather than this interface, since `clipboard-rs` already puts file lists on the clipboard on all three systems and Linux needs its kept-open clipboard. Move (ACT-4) lives in `src/moving.rs`: it checks every item before moving any, never replaces an existing item, and copies then deletes when the target is on another drive.

### Clean Paste flow

1. Hotkey (`tauri-plugin-global-shortcut`) or tray item fires.
2. `clipboard.rs` reads HTML, then RTF, then text (`clipboard-rs`). Blank formats are skipped. RTF-only content goes through pandoc to HTML (`mikasa-engines` `pandoc::rtf_to_html`).
3. `mikasa_clean::clean` runs.
4. `clipboard.rs` writes HTML and plain text, or text only (the Markdown style writes Markdown as text). If the result has no text, the clipboard is left unchanged.
5. For the hotkey, `platform.paste()` sends the paste keystroke after releasing the hotkey's modifiers. When `can_paste()` is not ready (macOS without Accessibility permission, Linux on Wayland), the clipboard is still cleaned and the notice asks the user to paste. On macOS the first refusal in a session shows the system permission prompt.
6. `clean:done` carries the notice. For the tray item and `--clean-clipboard`, the notice is also shown as a system notification (`tauri-plugin-notification`), since the window may be hidden. The hotkey shows a notification only when it did not paste.

From the screen: the UI sends what the paste box holds (`html` from the clipboard event when present, plus `text`) and the chosen style, font and size to `clean_input`, which runs `mikasa_clean::clean` off the command thread. It cleans the HTML, and falls back to the text (which detects Markdown) when the HTML has no text. The UI renders the result unchanged. `copy_cleaned` repeats the same cleaning and writes through the same `SystemClipboard` write path as the hotkey, with `plain_only` dropping the HTML. The UI does no cleaning.

Save as Word: `save_cleaned_docx` cleans the request as rich text, writes the HTML to `Clean Paste.html` in a fresh folder under the preview cache (emptied at launch), and starts the `clean.docx` operation (`CleanDocx` in `pandoc/`) with `JobRunner::start_with`, which runs an operation that is not in the registry, so it appears in no file grid. The operation plans `Clean Paste.docx` through `OutputPlanner`, runs pandoc through `Sidecars`, then adds table borders to the `Table` style in `word/styles.xml`, because pandoc's own style has none. The output goes to the folder the UI passes, which is the output folder from Settings or one picked in a dialog.

### Plugins

`dialog`, `opener` (open, reveal), `notification` (Clean Paste notices), `global-shortcut`, `single-instance` (pass CLI files to the running app), `autostart`, `updater`, `log`, `drag`.

### Security

- Capabilities grant each window only the commands it uses. Float windows get `float_preview`, drag, and moving and closing their own window only.
- App commands are listed in the app manifest in `src-tauri/build.rs`, so the ACL checks them too. Each needs its `allow-<command>` permission in a file in `src-tauri/capabilities/`; a test fails when one is missing.
- Strict CSP, no remote URLs, no `eval`. `style-src-attr 'unsafe-inline'` allows inline `style` attributes only, so the sandboxed Clean Paste result (an iframe that inherits the CSP) can show the font the cleaner sets. Scripts and `<style>` elements stay blocked.
- The asset protocol is scoped to the cache folder. User files reach the UI only as preview copies, except media the webview plays as it is: `preview_media` adds that one selected file to the scope instead of copying it.
- Paths from the UI are validated in commands: they must exist and be files or folders the user selected in this session.

## UI

- **State:** one Zustand store with slices for `files`, `jobs`, `settings`, `ui`. Components read with selectors.
- **Screens:** Home (drop area, featured Clean Paste card and category cards built from `list_families`), Files (selected files plus the Convert, Tools and Actions grids), Settings, About, CleanPaste.
- **Generic rendering:** `Grid` (roving focus) with `FormatPill`, `ToolCard` and `ActionButton` render any descriptor list; a tool card shows `description` from the descriptor. `OptionsPanel` renders any `OptionField` list. Adding an operation in Rust makes it appear in the UI with no UI change, unless it needs a new editor.
- **Editors:** `ImageEditor` (canvas; its crop tab alone on a video frame for video crop), `MediaEditor` (player, timeline, waveform), `PageOrganizer` (thumbnail grid). Each outputs one `EditSpec`.
- **Styling:** CSS Modules, tokens in `styles/tokens.css` (spacing, radius, shadows, fonts, and a mahogany palette built from `#8E1523` and `#F3B6B6` for light and dark). Fraunces (`--font-serif`, headings) and Figtree (`--font-sans`, everything else) are bundled from fontsource packages (D-14). The logo is `ui/src/assets/logo.svg`, and the app icons are generated from it with `tauri icon`. Convert targets are pills, tools are cards with an icon chip (`lucide-react`), a title and a description, and actions are one compact row of small buttons; all use warm borders, soft shadows and a gentle hover.
- **Keyboard:** grids use roving focus with arrow keys; Enter activates; Escape closes the top panel.

## Data flow example: HEIC to JPG

1. User drops `photo.heic`. UI calls `inspect_files`, then `list_operations`.
2. Backend detects `Format::Heic`, asks the registry, returns descriptors including `convert.jpg`.
3. User clicks **JPG**, keeps the default quality, presses Start. UI calls `start_job("convert.jpg", [path], options)`.
4. `JobRunner` queues the job. The convert operation finds the row `Heic → Jpg` in the conversion table; engine `image` decodes the HEIC through `heif/` and encodes the JPG to the temp path from `OutputPlanner`, then commits `photo.jpg`.
5. `job:update` events drive the progress bar. On completion the UI shows **Open** and **Show in folder**.

## Testing layers

| Layer | Where | Runs in CI |
|---|---|---|
| Rust unit tests | next to code | yes |
| Clean golden tests | `crates/clean/tests/` | yes |
| Engine integration tests (crate engines) | `crates/engines/tests/` | yes |
| Engine integration tests (sidecars) | `crates/engines/tests/`, `#[ignore = "needs sidecars"]` | no, run locally with `npm run test:engines` |
| UI unit and component tests | `ui/src/**/*.test.tsx` (Vitest, Testing Library) | yes |
