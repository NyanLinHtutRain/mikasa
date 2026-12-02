# Requirements

What Mikasa must do and how well. Feature details (formats, options) are in [FEATURES.md](FEATURES.md). Requirement IDs are referenced from issues and tests.

## Goals

- One free app on macOS, Windows and Linux that replaces online file converters.
- Simple interface: a drop area, a featured Clean Paste card and category cards with a one-line description. No hidden gestures.
- Every file is processed locally.

## Non-goals

- Cloud sync, accounts, telemetry or analytics.
- A full editor for images, video or documents. Mikasa does quick, focused edits.
- Paid tiers or usage limits.
- Mobile apps.

## Platforms

| ID | Requirement |
|---|---|
| PLAT-1 | macOS 13 or later, Apple silicon and Intel. |
| PLAT-2 | Windows 10 (22H2) and Windows 11, x64. |
| PLAT-3 | Linux x64: Ubuntu 22.04+, Fedora 39+ and equivalents. Shipped as AppImage, `.deb` and `.rpm`. |
| PLAT-4 | A feature that cannot work on a platform is hidden there, not shown disabled. Platform limits are listed in FEATURES.md. |
| PLAT-5 | Light and dark mode follow the operating system. |

## Functional requirements

### Files and selection

| ID | Requirement |
|---|---|
| FR-1 | Users can add files by clicking a category card (opens a file picker filtered to that category), by the "Add files" button, or by dropping files anywhere on the window. |
| FR-2 | File type is detected from file content first and the extension second. A file whose content does not match a supported format is listed as unsupported with the reason. |
| FR-3 | When several files are selected, only operations that accept all of them are shown. Mixed selections still show file actions. |
| FR-4 | Folders can be added for archive creation and file actions. Other operations ignore folders. |

### Operations grid

| ID | Requirement |
|---|---|
| FR-10 | After files are added, the grid shows three groups: **Convert to**, **Tools** and **Actions**. Empty groups are hidden. |
| FR-11 | Grid contents come from the backend operation registry. The UI holds no format or operation lists. |
| FR-12 | Operations with options open an options panel before running. Options have sensible defaults, so the user can press **Start** right away. |
| FR-13 | Operations that need a visual editor (crop, redact, annotate, trim, page organize) open that editor instead of the options panel. |
| FR-14 | An operation that needs an engine that is not installed (only LibreOffice can be missing) is shown with an "Install LibreOffice" note and a link to libreoffice.org instead of a Start button. |

### Jobs

| ID | Requirement |
|---|---|
| FR-20 | Each run creates a job. Jobs appear in a jobs panel with file name, operation, progress and status. |
| FR-21 | Jobs run in the background with limited concurrency (default: half the CPU cores, minimum 1). The UI stays responsive. |
| FR-22 | Every job can be cancelled. Cancelling stops the work and removes partial output. |
| FR-23 | When a job finishes, the user can open the output or reveal it in Finder, Explorer or the file manager. |
| FR-24 | A failed job shows a plain-language error and keeps the original file untouched. Other jobs in the batch continue. |
| FR-25 | Batch: one operation on many files creates one job per file, except operations that combine files (merge, join, collage, archive, images to one PDF), which create one job. |
| FR-26 | A job that needs input to continue (a password for a protected PDF or archive, or whether to go on past the zip-bomb limit) pauses and asks in the jobs panel. The user answers or cancels. A wrong password asks again. |
| FR-27 | Some operations produce text instead of a file (QR reading, metadata view). The jobs panel shows the text with a Copy button. |

### Output files

| ID | Requirement |
|---|---|
| FR-30 | The original file is never modified, moved or deleted. |
| FR-31 | Default output location is the original file's folder. Settings can switch to a fixed folder. If the original folder is not writable, the job asks for a folder. |
| FR-32 | Naming: conversions keep the name and change the extension (`photo.heic` → `photo.jpg`). Tools add a suffix (`photo-compressed.jpg`, `clip-trimmed.mp4`). Split outputs are numbered (`report-part1.pdf`). Several outputs of one tool are numbered after its suffix (`clip-snapshot2.png`). Conversions that write one file per page are numbered by page (`report-page3.png`), and those that write one file per sheet add the sheet name (`book-Sales.csv`); a single page or sheet keeps the plain name. Combined outputs use the first file's name plus a suffix (`report-merged.pdf`). |
| FR-33 | Name conflicts never overwrite. A number is added: `photo (2).jpg`. |
| FR-34 | Outputs are written to a temporary file (or folder, for extracted archives) in the target folder and renamed when complete, so a crash never leaves a half-written output under the final name. |
| FR-35 | Metadata is kept by default where the target format supports it. A setting turns this off globally. |

### Clean Paste

| ID | Requirement |
|---|---|
| FR-40 | A global hotkey (default `Cmd+Shift+V` on macOS, `Ctrl+Shift+V` on Windows and Linux) cleans the clipboard and pastes the result into the focused app. |
| FR-41 | The tray menu item **Clean clipboard** cleans the clipboard without pasting. |
| FR-42 | Cleaning keeps structure (headings, paragraphs, bold, italic, underline, strikethrough, lists, links, block quotes, tables with equal columns and a header row, inline code, code blocks) and removes visual noise (background and text colors, font families, font sizes, line heights, margins, classes, inline styles, empty elements, zero-width and other invisible characters). |
| FR-43 | Plain text that is Markdown (headings, lists, emphasis, code fences, tables, including ragged ones) is converted to the matching rich structure. Rich output keeps visible table borders so tables survive pasting into Word and Google Docs. |
| FR-44 | Output style is a setting: **Clean rich text** (default, in the font chosen in Settings), **Plain text** or **Markdown**. Rich output always also writes a plain-text version to the clipboard. |
| FR-45 | The hotkey can be changed or disabled in Settings. |
| FR-46 | If the clipboard holds no text, nothing changes and a short notice is shown. |
| FR-47 | The Clean Paste screen cleans pasted content live with the same cleaner as the hotkey and writes the clipboard only when a copy button is pressed. |

### App shell

| ID | Requirement |
|---|---|
| FR-50 | Mikasa has a tray (menu bar) icon with: Open Mikasa, Clean clipboard, Quit. |
| FR-51 | Closing the main window keeps the app running in the tray so the hotkey keeps working. Quit exits fully. |
| FR-52 | Settings: output location, keep metadata, default image quality, job concurrency, LibreOffice location (found automatically unless set), Clean Paste style, font and hotkey, launch at login, update check. |
| FR-53 | Update check is off by default. When enabled, it checks GitHub Releases at most once a day and asks before installing. |

## Non-functional requirements

| ID | Requirement |
|---|---|
| NFR-1 | **Offline.** No network access except the opt-in update check (FR-53). No telemetry. |
| NFR-2 | **Privacy.** No file contents or paths are logged at info level or above. Logs stay on the device. |
| NFR-3 | **Startup.** Main window is interactive within 2 seconds on a 2020-era laptop. |
| NFR-4 | **Clean Paste speed.** Hotkey to paste in under 300 ms for 100 KB of HTML. Clean Paste never starts a sidecar except for RTF-only clipboard content. |
| NFR-5 | **Responsiveness.** No UI freeze over 100 ms while jobs run. |
| NFR-6 | **Memory.** Idle in tray under 150 MB. |
| NFR-7 | **Accessibility.** Full keyboard use: arrow keys move in grids, Enter runs, Escape closes panels. Visible focus. Screen-reader labels on all controls. Text contrast meets WCAG AA. |
| NFR-8 | **Errors.** User-facing errors are one or two plain sentences. Technical details are in an expandable "Details" section and the log. |
| NFR-9 | **Language.** English only for v1. UI text lives in `ui/src/strings.ts`. Operation, option and error text is defined in the backend next to the descriptor or error that uses it. No text is scattered through components. |
| NFR-10 | **Licensing.** All bundled code is GPL-3.0 compatible. Third-party notices and source links ship with the app. |
| NFR-11 | **Reliability.** A crash in an engine fails only that job, never the app. Sidecars run as child processes. |
