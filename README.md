# Mikasa

A free, open-source, offline file converter and toolbox for macOS, Windows and Linux.

Pick files, pick what you want from a grid, get the result next to the original. Nothing is uploaded. Everything runs on your computer.

> **Status:** planning. The app is not usable yet. See the [roadmap](docs/ROADMAP.md).

## What it does

- **Convert** images, video, audio, PDFs, documents, slides, spreadsheets, subtitles and archives between common formats.
- **Tools** for each file type: compress (including to a target size), crop, resize, trim, split, merge, rotate, redact, normalize audio, edit or remove metadata, read QR codes and more.
- **File actions:** AirDrop or Share, Copy, Move, Copy Path, Open in Terminal, Float.
- **Clean Paste:** press one hotkey to paste text copied from AI chats, Word or web pages without the dark backgrounds, odd fonts and messy spacing. Headings, lists, bold and links stay.
- **Document tidy:** drop a messy `.docx`, `.md` or `.html` file and get a clean copy.

The full list is in [docs/FEATURES.md](docs/FEATURES.md).

## Install

Releases will be published on the [Releases page](../../releases) for:

- macOS 13 or later (Apple silicon and Intel)
- Windows 10 and 11 (x64)
- Linux x64 (AppImage, `.deb`, `.rpm`)

Mikasa is not code-signed, so the first launch shows a warning:

- **macOS:** open the app once, then go to System Settings > Privacy & Security and click **Open Anyway**.
- **Windows:** in the SmartScreen dialog, click **More info**, then **Run anyway**.

## Build from source

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## Documentation

| Document | Purpose |
|---|---|
| [AGENTS.md](AGENTS.md) | Rules for anyone, human or AI agent, writing code here |
| [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) | What the app must do and how well |
| [docs/FEATURES.md](docs/FEATURES.md) | Every feature, format and option |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | How the code is organized and why |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Setup, commands, testing, CI |
| [docs/DECISIONS.md](docs/DECISIONS.md) | Key decisions and their reasons |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Milestones and the issue for each task |

## License

[GPL-3.0](LICENSE). Bundled third-party tools keep their own licenses, listed in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#engines).
