# Roadmap

Milestones in build order. Each row is one GitHub issue and one pull request. An issue can start when everything in its **Depends on** column is merged. Issues inside a milestone with no dependency between them can be built in parallel.

The issue body is the task. This file is only the index.

## M1 Foundation

Project skeleton, core model, job runner, sidecars, app shell and the main screens.

| Issue | Task | Depends on |
|---|---|---|
| #1 | Scaffold the Tauri app, Rust workspace and tooling | None |
| #2 | Core: format catalog and file detection | #1 |
| #3 | Core: operation registry, descriptors and option schema | #2 |
| #4 | Core: conversion table and convert operations | #3 |
| #5 | Core: output planner and errors | #1 |
| #6 | Core: settings model and storage | #1 |
| #7 | Core: job runner with progress, cancellation and password prompts | #3, #5, #6 |
| #8 | Sidecar runner and provisioning script | #1 |
| #9 | Build sidecars that have no official binaries | #8 |
| #10 | App: commands, events and typed bindings | #4, #6, #7 |
| #11 | UI: app shell, home grid and adding files | #10 |
| #12 | UI: file view with operation grids and options panel | #11 |
| #13 | UI: jobs panel | #12 |
| #14 | UI: settings screen and launch at login | #11 |
| #15 | App: tray, background mode, single instance and command line | #10 |
| #16 | UI: About window with license and third-party notices | #8, #11 |

## M2 Clean Paste

The clipboard cleaner with hotkey and tray item. First public release.

| Issue | Task | Depends on |
|---|---|---|
| #17 | Clean: parse, sanitize, normalize and render | #1 |
| #18 | Clean: source fixes for AI chats, Word, Google Docs and Notion | #17 |
| #19 | Clean: Markdown input and output styles | #17 |
| #20 | App: clipboard adapter and Clean clipboard | #8, #15, #19 |
| #21 | App: Clean Paste hotkey, simulated paste and platform layer | #14, #20 |
| #22 | UI: Clean Paste screen | #14, #20 |

## M3 Images

Every image conversion and tool, the image editor, metadata and QR reading.

| Issue | Task | Depends on |
|---|---|---|
| #23 | Images: raster conversions | #4, #7 |
| #24 | Images: HEIC and AVIF | #23 |
| #25 | Images: SVG and camera RAW input | #23 |
| #26 | Images: PDF output and combining images into one PDF | #23 |
| #27 | Images: resize, rotate and flip, compress | #23 |
| #28 | Image editor: crop and adjust | #12, #27 |
| #29 | Image editor: annotate and redact | #28 |
| #30 | Images: collage | #12, #23 |
| #31 | Metadata tool: framework and images | #12, #23 |
| #32 | Images: read QR codes | #13, #23 |

## M4 Video and audio

FFmpeg conversions, the media editor and every media tool.

| Issue | Task | Depends on |
|---|---|---|
| #33 | FFmpeg adapter: probe, progress and presets | #7, #8 |
| #34 | Video conversions | #4, #33 |
| #35 | Audio conversions | #4, #33 |
| #36 | Media editor and previews | #12, #33 |
| #37 | Video tools: trim, split, snapshot | #36 |
| #38 | Video tools: join, speed, crop, mute, rotate | #28, #36 |
| #39 | Audio tools: trim, normalize, bleep, channels, speed | #36 |
| #40 | Video and audio compression with target size | #34, #35 |
| #41 | Metadata tool: video and audio | #31, #33 |

## M5 PDF

Rendering, page tools, passwords, compression and PDF/A.

| Issue | Task | Depends on |
|---|---|---|
| #42 | MuPDF adapter: render and extract | #4, #8 |
| #43 | PDF page organizer | #12, #42 |
| #44 | PDF merge and split | #42 |
| #45 | PDF passwords | #13, #42 |
| #46 | Ghostscript: PDF compression and PDF/A | #4, #8 |
| #47 | Metadata tool: PDF | #31, #42 |

## M6 Documents, spreadsheets, subtitles and archives

Pandoc, document tidy, spreadsheets, subtitles, archives, Pages and Keynote.

| Issue | Task | Depends on |
|---|---|---|
| #48 | Pandoc adapter and document conversions | #4, #8 |
| #49 | PDF to Markdown and EPUB | #42, #48 |
| #50 | Document tidy | #19, #48 |
| #51 | Spreadsheet conversions | #4, #7 |
| #52 | Subtitle conversions | #4, #33 |
| #53 | Archive creation | #4, #7 |
| #54 | Archive extraction including RAR and 7Z | #13, #53 |
| #55 | Pages and Keynote input from embedded previews | #4, #42 |
| #56 | Pages export on macOS | #21, #48 |

## M7 Office via LibreOffice

Office to PDF, slides to images, PDF to Office.

| Issue | Task | Depends on |
|---|---|---|
| #57 | LibreOffice detection and headless runner | #6, #8 |
| #58 | Office documents, slides and spreadsheets to PDF | #57 |
| #59 | Slides to images | #42, #58 |
| #60 | PDF to PPTX | #42 |
| #61 | PDF to DOCX and XLSX | #57 |

## M8 File actions and Float

Actions group, AirDrop and Share, Float windows.

| Issue | Task | Depends on |
|---|---|---|
| #62 | File actions: copy, move, copy path, open in Terminal | #12, #21 |
| #63 | File actions: AirDrop on macOS and Share on Windows | #62 |
| #64 | Float windows | #62 |

## M9 Release

Installers, updates, package managers, final quality pass.

| Issue | Task | Depends on |
|---|---|---|
| #65 | Release workflow for macOS, Windows and Linux | #9 |
| #66 | Opt-in update check | #14, #65 |
| #67 | Homebrew tap and winget manifests | #65 |
| #68 | Accessibility and performance pass | All issues in M1 to M8 |
## M10 Redesign
Mahogany theme, new Home and file screens, a Clean Paste paste box with table repair and Word export.
| Issue | Task | Depends on |
|---|---|---|
| #142 | Mahogany theme tokens, bundled fonts and new logo | None |
| #143 | Home layout, Office files category and card descriptions | #142 |
| #144 | File screen with format pills, tool cards and compact actions | #142, #143 |
| #145 | Clean Paste screen with paste box and live result | #142 |
| #146 | Clean Paste table repair and Word export | #145 |
