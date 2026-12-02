# Features

Every feature, format and option. Behavior rules that apply to all features (naming, jobs, metadata) are in [REQUIREMENTS.md](REQUIREMENTS.md). Which engine runs each feature is in [ARCHITECTURE.md](ARCHITECTURE.md#engines).

Feature IDs (`CONV-IMG`, `IMG-3` ...) are referenced from issues.

Platform marks: **all** unless stated. `mac`, `win`, `linux` mean only that platform.

## Home screen

Three parts, top to bottom:

1. A large drop area, "Drop files here or click to choose". Clicking it opens a file picker for any file. Files can also be dropped anywhere on the window.
2. A featured **Clean Paste** card that opens the Clean Paste screen.
3. Category cards. Each has a tinted icon chip, a serif title and a one-line description. Clicking one opens a file picker filtered to that category.

| Category | Description |
|---|---|
| Images | Convert, resize, crop and tidy pictures |
| Video | Convert, trim, join and compress videos |
| Audio | Convert, trim, normalize and change speed |
| PDF | Merge, split, protect and compress PDFs |
| Office files | Word, PowerPoint and Excel to PDF and more |
| Subtitles | Convert subtitles between SRT, VTT and more |
| Archives | Create ZIP and TAR, or open ZIP, RAR and 7Z |

Office files holds the documents (CONV-DOC), slides (CONV-SLD) and spreadsheets (CONV-SHT) formats, and its picker accepts all of them. The category names, icons, descriptions and extensions come from the backend (`list_families`), not from the UI. The arrow keys, Home and End move between the category cards, and each card's accessible name is its title followed by its description.

Clean Paste opens the paste-and-clean screen (CLEAN-8).

## Conversions

Conversions show in the **Convert to** group. One pill per output format; a pill that needs an engine you have not installed says so and still opens the install note. Tools show as cards with a one-line description, and Actions as one compact row. Combined-file behavior is noted where it applies.

### CONV-IMG Images

| | Formats |
|---|---|
| Input | JPG, PNG, WebP, HEIC/HEIF, TIFF, AVIF, BMP, GIF, SVG, camera RAW (DNG, CR2, CR3, NEF, ARW, RAF, ORF, RW2, PEF, SRW) |
| Output | JPG, PNG, WebP, HEIC, TIFF, AVIF, BMP, GIF, PDF |

- SVG and RAW are input only.
- SVG renders at its own width and height. An SVG without its own size renders 2048 px on its longest side. Option: custom width in pixels (height follows the aspect ratio, at most 16384 px per side).
- RAW files are developed with the camera's white balance and color matrix into sRGB, turned upright from their orientation.
- Options: quality (lossy formats, default from Settings, 85 unless changed), keep transparency (formats that support it; otherwise a background color, default white).
- **PDF output:** with several images selected, an option chooses *one PDF per image* or *combine into one PDF* (default: combine). Pages follow the selection order and the combined file is named after the first image (`photo-combined.pdf`). Page size: fit to image (one pixel per point), A4 or Letter. On A4 and Letter the page turns landscape for wide images, and the image is centered and shrunk to fit but never enlarged. JPEG files are embedded without re-encoding; other images are stored losslessly at 8 bits per channel, with transparency.
- Animated GIF and WebP input converts the first frame to still formats.
- EXIF metadata is kept for JPG, PNG, WebP, HEIC and AVIF output (FR-35); TIFF, BMP and GIF output carry none, and SVG and RAW input give none. Pictures are turned upright from their EXIF orientation (HEIC and AVIF: from their rotation and mirror properties).

### CONV-VID Video

| | Formats |
|---|---|
| Input | MP4, MOV, MKV, WebM, AVI, WMV, GIF, M4V, FLV, MPEG/TS, 3GP |
| Output | MP4, MOV, MKV, WebM, AVI, WMV, GIF, MP3 (audio only), M4A (audio only) |

- Options: quality preset (Small file / Balanced / High quality, default Balanced), resolution (Original, 2160p, 1080p, 720p, 480p).
- GIF output options: width (default 480 px), frame rate (default 15), optional start and end time.
- Copies streams without re-encoding when the target container supports the source codecs, so MKV → MP4 of H.264 is near instant.
- The main video and the first audio track are converted. Quality applies to re-encoded streams; a resolution other than Original re-encodes the video. GIF output never enlarges the video.

### CONV-AUD Audio

| | Formats |
|---|---|
| Input | MP3, M4A/AAC, WAV, FLAC, OGG, Opus, AIFF, WMA, ALAC |
| Output | MP3, M4A, WAV, FLAC, OGG, Opus, AIFF, WMA |

- Options: bitrate for lossy formats (default 192 kbps; Opus 128 kbps), sample rate (Original, 48 kHz, 44.1 kHz). Opus is always 48 kHz.
- Audio is always re-encoded. Tags are kept in every output and cover art in MP3, M4A and FLAC. WAV and AIFF keep 24-bit depth from lossless sources.

### CONV-PDF PDF

| Output | Notes |
|---|---|
| JPG, PNG | One image per page, 300 DPI by default (option: 72, 150, 300, 600). Page range option, default all pages. |
| SVG | One SVG per page. |
| TXT | Text of all pages. |
| Markdown | Text with detected headings, lists and paragraphs. |
| EPUB | Reflowable e-book from the text and images. |
| DOCX | Best effort: text and images in reading order, basic paragraph styles. Needs LibreOffice. |
| PPTX | One slide per page, each page placed as a full-slide image rendered at 200 DPI. Slides take the first page's size; pages of another shape are centered. |
| XLSX | Best effort: tables detected from text layout, one sheet per page (`Page 1`, `Page 2`, ...); plain numbers become number cells. Needs LibreOffice. |
| PDF/A | Archival PDF (PDF/A-2b). Listed under Convert to as "PDF/A". |
| Pages | `mac` only, needs Apple Pages installed. Via DOCX. |

Scanned PDFs without a text layer give empty text output; the job says so.
DOCX and XLSX jobs say their result is best effort and should be checked against the PDF.

Markdown and EPUB are made from MuPDF's HTML of the PDF through pandoc. Headings are text larger than the body text, and bulleted lines become lists. A PDF without any text fails with a message suggesting JPG or PNG instead.

### CONV-DOC Documents

| | Formats |
|---|---|
| Input | DOCX, ODT, RTF, RTFD (`mac`), Markdown, TXT, HTML, EPUB, Pages (to PDF only) |
| Output | DOCX, ODT, Markdown, TXT, HTML, EPUB, PDF, Pages (`mac`, needs Apple Pages) |

- PDF output needs LibreOffice.
- Pages input: the preview PDF embedded in the file is extracted. If the file has no preview, the job explains how to export from Pages.
- Pages output goes through DOCX, then Apple Pages converts it. It is hidden when Pages is not installed. The first Pages job asks to allow Mikasa to control Pages (System Settings > Privacy & Security > Automation).
- Option for Markdown output: flavor (GitHub, CommonMark; default GitHub).
- Images in a document are kept. Markdown output embeds them as data URIs, so it stays one file. Images linked from the web stay links and are never downloaded.
- TXT input: blank lines separate paragraphs and line breaks are kept.

### CONV-SLD Slides

| | Formats |
|---|---|
| Input | PPTX, PPT, ODP, Keynote (from its embedded preview) |
| Output | PDF, JPG (one per slide), PNG (one per slide), PPTX (from PPT and ODP) |

All slide conversions need LibreOffice except Keynote, which uses the preview PDF embedded in the file.

### CONV-SHT Spreadsheets

| | Formats |
|---|---|
| Input | XLSX, XLS, ODS, CSV, TSV |
| Output | XLSX, ODS, CSV, TSV, PDF |

- CSV/TSV output of a workbook with several sheets: one file per sheet, named `book-Sheet1.csv`. Empty sheets are skipped.
- CSV input options: delimiter (auto-detect by default), encoding (auto-detect, UTF-8 output). Auto-detect uses a byte order mark, then UTF-8, then Western (Windows-1252); other encodings are chosen in the option.
- Cell values are kept, formatting is not. Formulas become their last calculated values. Dates in CSV/TSV are written as `2024-03-15` or `2024-03-15 09:30:00`.
- CSV/TSV to XLSX or ODS: plain numbers, ISO dates and TRUE/FALSE become typed cells; codes with leading zeros and numbers longer than 15 digits stay text.
- PDF output needs LibreOffice.

### CONV-SUB Subtitles

| | Formats |
|---|---|
| Input | SRT, VTT, ASS/SSA |
| Output | SRT, VTT, TXT (dialogue only, no timestamps) |

- Italic and bold carry over; font color carries over to SRT only. ASS positioning and other styling are dropped.
- TXT has one line per subtitle line, without cue numbers or styling tags.

### CONV-ARC Archives

| | Formats |
|---|---|
| Input (extract) | ZIP, TAR, TAR.GZ/TGZ, GZ, RAR, 7Z |
| Output (create) | ZIP, TAR, TAR.GZ |

- Creating an archive from several files or folders makes one archive, named after the first item or the common parent folder.
  - One item names the archive (`Photos` → `Photos.zip`, `report.pdf` → `report.zip`). Several items are named after the deepest folder that holds them all and stored with their paths inside it; the archive goes in the first item's folder.
  - Folders are included with everything in them, empty folders too. Symbolic links are stored as links, not followed.
- Extracting puts the contents in a new folder next to the archive, named after the archive (`backup.tar.gz` → `backup`). A GZ holds one file, named like the folder (`notes.txt.gz` → `notes.txt/notes.txt`).
  - An entry whose path leads outside the folder (`../`, an absolute path) stops the job and nothing is kept. Links and special files inside an archive are skipped.
- Password-protected ZIP: the job asks for the password. Password-protected RAR and 7Z cannot be opened (libarchive cannot decrypt them); the job says so.
- Zip-bomb protection: extraction pauses if the output passes 20× the archive size or 10 GB, and asks the user to continue.

## Tools

Tools show in the **Tools** group for files of the matching type.

### Compress (COMP)

One **Compress** tool per family, shared options:

- **Mode:** *Preset* (Small / Balanced / High quality, default Balanced) or *Target size* (enter MB or KB).
- Target size is best effort for images and PDFs (iterates quality and scale) and close to exact for video and audio (computed bitrate, two-pass for video).

| ID | File type | How |
|---|---|---|
| COMP-IMG | Images | Re-encode with lower quality, optional downscale. Keeps format unless the user picks another. |
| COMP-VID | Video | Re-encode H.264/H.265 with bitrate or CRF, optional downscale. |
| COMP-AUD | Audio | Re-encode at a lower bitrate. |
| COMP-PDF | PDF | Downsample images and recompress. Text stays sharp. |

COMP-IMG details:

- Presets set the quality of JPG, WebP, HEIC and AVIF output: High quality 85, Balanced 70, Small 50. Small also shrinks the longest side to 1920 px.
- PNG, TIFF, BMP and GIF have no quality setting, so only downscaling makes them smaller. When an output is not smaller than the original, the job says so and suggests Small, a target size or another output format.
- Target size first searches quality from 95 down to 40 at full size, then scales the image down at quality 40 (to 5% of each side at most). The output is the largest one that fits. When even the smallest attempt is too big, the job keeps it and reports the size it reached.
- Output is named `photo-compressed.<ext>`.

COMP-PDF details:

- Presets downsample images to 300 DPI (High quality), 150 DPI (Balanced) or 72 DPI (Small) and recompress them. Text and vector art are kept as they are. When the output is not smaller than the original, the job says so.
- Target size tries image resolutions from 300 down to 36 DPI and keeps the sharpest output that fits. When even 36 DPI is too big, the job keeps it and reports the size it reached.
- Output is named `report-compressed.pdf`. A protected PDF asks for its password; the compressed copy and the PDF/A copy (CONV-PDF) have none.

COMP-VID details:

- Codec is H.264 (default) or H.265, with an optional Resolution (as in CONV-VID). MP4, MOV and MKV keep their container; other videos become MP4. The main video and first audio track are re-encoded, the audio as AAC.
- Presets use CRF levels: H.264 28 / 23 / 18 and H.265 30 / 26 / 22 for Small / Balanced / High quality, with AAC at 96 / 128 / 192 kbps. When the output is not smaller than the original, the job says so.
- Target size aims at 97% of the target: the audio gets one eighth of the bitrate (32 to 128 kbps) and the video the rest, in two passes. When the result misses the 95% to 100% window, the second pass runs once more at a corrected bitrate. The job keeps the largest attempt that fits, or else the smallest and reports its size. A target that leaves the video less than 100 kbps fails and names the smallest target that works.
- Output is named `clip-compressed.mp4`.

COMP-AUD details:

- MP3, M4A, OGG, Opus and WMA keep their format; WAV, FLAC, AIFF and ALAC become MP3. Tags and cover art follow the metadata setting, as in CONV-AUD.
- Presets set the bitrate: 96 / 128 / 192 kbps for Small / Balanced / High quality (Opus 64 / 96 / 128). When the output is not smaller than the original, the job says so.
- Target size computes the bitrate that fills 97% of the target and re-encodes up to three more times, scaling the bitrate by how far each attempt missed, until one lands within 95% to 100% of the target; it keeps the largest attempt that fits, or else the smallest and reports its size. WMA has coarse bitrate steps, so its result can land further under the target. A target below 32 kbps (Opus 24, OGG 48) fails and names the smallest target that works.
- Output is named `song-compressed.mp3`.

### Image tools

| ID | Tool | Options |
|---|---|---|
| IMG-1 | Resize | Width, height, keep aspect ratio (default on), or percentage. Batch-friendly. |
| IMG-2 | Rotate and flip | 90° left, 90° right, 180°, flip horizontal, flip vertical. |
| IMG-3 | Crop | Image editor: free or fixed ratio (1:1, 4:3, 16:9, 3:2). |
| IMG-4 | Adjust | Image editor: brightness, contrast, saturation, exposure sliders with live preview. |
| IMG-5 | Annotate | Image editor: text, rectangle, arrow, freehand pen; color and size. |
| IMG-6 | Redact | Image editor: draw boxes that are filled solid black (or blur) and burned into the pixels. Redacted output never keeps the original pixels or EXIF thumbnail. |
| IMG-7 | Collage | Several images into one: grid, row or column layout, spacing, background color, output format. |
| IMG-8 | Read QR code | Detects QR codes (and common barcodes) in the image and shows the decoded text with a Copy button. No output file. |

Resize, Rotate and flip, and Compress work on JPG, PNG, WebP, HEIC, TIFF, AVIF, BMP and GIF and keep the format (Compress can change it). Animated GIF and WebP keep only the first frame, as in conversions. Resize and Rotate save JPG, WebP, HEIC and AVIF at the image quality from Settings. EXIF follows the metadata setting.

- Resize keeps the aspect ratio by fitting the image inside the width and height, enlarging when the box is bigger. No side may pass 16384 px. Output is named `photo-resized.<ext>`.
- Rotate and flip names outputs `photo-rotated.<ext>` or `photo-flipped.<ext>`.
- Collage takes two or more images and makes one job. Order follows the Order list. A row scales every image to the smallest height and a column to the smallest width; a grid has about as many columns as rows, with equal cells the size of the smallest width and height, each image fitted and centered. Images never grow; the whole collage shrinks to stay within 16384 px a side. Spacing (0 to 1000 px, default 16) goes between images and around the edge, filled with the background color (default white). Output is PNG unless another format is chosen, saved at the image quality from Settings, without metadata, and named after the first image: `photo-collage.<ext>`.
- Crop, Adjust, Annotate and Redact open the image editor on one image of those formats. The editor shows a preview copy of at most 2048 px per side; Save applies every tab's changes to the full-resolution image (adjust, then annotations, then redactions, then the crop), keeps its format and names it `photo-edited.<ext>`. Brightness, contrast and saturation range from 0% to 200%, exposure from −2 to +2 EV. The crop box moves with the arrow keys (Shift for 10 px steps).
- Annotate draws one line of text (in the bundled Tuffy font), rectangles, arrows and freehand lines by dragging or clicking on the preview, in a chosen color and size (1 to 1000 px). Redact draws boxes filled solid black or blurred: the blur first averages the box into blocks of at least 12 px, so no detail survives. Both tabs have Undo, and an "Add to the middle" button for keyboard users. A saved copy with any redaction keeps no metadata or EXIF thumbnail, whatever the metadata setting.
- Read QR code works on images of those formats and finds QR, Data Matrix, Aztec, PDF417, MaxiCode and the common 1D barcodes (EAN, UPC, Code 128, Code 39, Code 93, Codabar, ITF), at any rotation. Several codes are listed top to bottom, then left to right, separated by a blank line. An image with no code says so.

The image editor combines crop, adjust, annotate and redact in one view with tabs, so a user can do several in one save.

### Video tools

| ID | Tool | Options |
|---|---|---|
| VID-1 | Trim | Media editor: start and end. Fast mode (cut at keyframes, no re-encode) or exact mode (re-encode). |
| VID-2 | Split | Media editor: split at chosen points, or every N seconds, or into N equal parts. |
| VID-3 | Join | Several videos into one, in the order shown (drag to reorder). Re-encodes only when the inputs differ. |
| VID-4 | Snapshot | Media editor: save the current frame as PNG or JPG. Can take several. |
| VID-5 | Change speed | 0.25× to 4×. Audio pitch is preserved. |
| VID-6 | Crop | Pick a rectangle on a frame, optional ratio. |
| VID-7 | Mute | Remove the audio track. |
| VID-8 | Rotate | 90° left, 90° right, 180°. |
- Trim, Split and Snapshot open the media editor on one video. Trim keeps the one marked range: `clip-trimmed.mp4`. Split cuts at the marked points, every N seconds (default 60) or into N equal parts (2 to 1000): `clip-part1.mp4`, `clip-part2.mp4` and so on.
- Trim and Split keep the video's format (M4V, FLV, MPEG and 3GP become MP4) with its main video and first audio track. Exact mode (the default) re-encodes at high quality and cuts within one frame. Fast mode copies the streams, so a cut can start up to one keyframe interval early.
- Snapshot saves the frame at each marked point, or at the playhead when no point is marked, as PNG (default) or JPG: `clip-snapshot.png`, or `clip-snapshot1.png`, `clip-snapshot2.png` for several.
- Join, Change speed, Crop, Mute and Rotate keep the format the same way (Join takes the first video's), with the main video and first audio track. Re-encoded video uses high quality; Crop, Mute and Rotate copy the audio.
- Join takes two or more videos and makes one job in the order of the Order list, named after the first: `clip-joined.mp4`. Videos with the same format, codecs, size and encoder settings are copied without re-encoding. Otherwise each picture is fitted inside the first video's size with bars, and videos without sound get silence.
- Change speed defaults to 1.5× and keeps the frame rate and the audio's pitch: `clip-speed.mp4`.
- Crop opens the image editor's crop tab, with the same ratios, on the frame halfway through one video: `clip-cropped.mp4`.
- Mute copies the video without its audio: `clip-muted.mp4`. Rotate: `clip-rotated.mp4`.

### Audio tools

| ID | Tool | Options |
|---|---|---|
| AUD-1 | Trim | Media editor with waveform: start and end, optional fade in and out. |
| AUD-2 | Normalize | Loudness normalize to a target (Podcast −16 LUFS, Music −14 LUFS, Broadcast −23 LUFS). |
| AUD-3 | Bleep | Media editor: mark ranges that are replaced with a beep tone or silence. |
| AUD-4 | Channels | Stereo to mono, mono to stereo, swap left and right. |
| AUD-5 | Change speed | 0.5× to 2×, pitch preserved. |
- Audio tools keep the file's format and re-encode it at the default bitrate of its CONV-AUD output (ALAC stays ALAC). Trim and Bleep open the media editor on one file; Normalize, Channels and Change speed work on several files at once.
- Trim keeps the one marked range, with fades of 0 to 60 seconds that must fit inside it: `song-trimmed.mp3`.
- Normalize measures the loudness in a first pass and applies it in a second, peaking at most at −1.5 dBTP; the gain is linear unless the peaks need limiting. Silent files cannot be normalized. Output: `song-normalized.mp3`.
- Bleep mutes the marked ranges and, unless Silence is chosen, plays a 1 kHz tone over them: `song-bleeped.mp3`.
- Channels needs a stereo file for Stereo to mono (left and right mixed equally) and Swap, and a mono file for Mono to stereo: `song-mono.mp3`, `song-stereo.mp3`, `song-swapped.mp3`.
- Change speed defaults to 1.5×: `song-speed.mp3`.

The media editor is shared by video and audio tools: a player, a timeline (waveform for audio), range and point markers. Space plays and pauses, the arrow keys move the playhead 1 second (10 seconds with Shift), Home and End jump to the start and end, and I and O mark where a range starts and ends. Formats the system webview cannot play get a temporary low-resolution preview copy (360p).

### PDF tools

| ID | Tool | Options |
|---|---|---|
| PDF-1 | Merge | Several PDFs into one, in the order shown (drag to reorder). |
| PDF-2 | Split | By page ranges (`1-3, 4, 5-end`), every N pages, or one file per page. |
| PDF-3 | Organize pages | Page organizer: thumbnail grid to reorder, delete, rotate and extract pages. |
| PDF-4 | Add password | Password to open, optional separate owner password with print and copy restrictions. AES-256. |
| PDF-5 | Remove password | The user enters the current password. Mikasa never tries to crack passwords. |

- Merge takes two or more PDFs and writes one file named after the first in the chosen order (`report-merged.pdf`). A protected PDF asks for its password; the merged PDF has none.
- Split writes `report-part1.pdf`, `report-part2.pdf` and so on: one part per page range, per N pages, or per page. Pages the PDF does not have are skipped. Parts of a protected PDF keep its password.
- Organize pages works on one PDF. Rotate, Delete and Extract act on the selected pages; Save writes all remaining pages in the shown order and Extract writes only the selected ones, both as `report-organized.pdf`. Pages move by drag or with Alt and an arrow key. The organizer cannot show a password-protected PDF and asks the user to remove the password first (PDF-5).
- Add password writes `report-protected.pdf`, encrypted with AES-256. Restricting printing and copying needs an owner password that differs from the open password. Remove password writes `report-unprotected.pdf` without encryption; a missing or wrong password asks again.

Building a PDF from images is the PDF output of CONV-IMG with *combine*. It is not a separate tool.

### Metadata (META)

One **Metadata** tool for images, video, audio and PDF. Opens a panel with three choices:

- **View:** a table of all fields, grouped (Camera, Location, Dates, Author, Software ...).
- **Edit:** change common fields: title, author, date, description, copyright, GPS (images: remove only), keywords (PDF). With different kinds of file selected, Edit shows only the fields they all have.
- **Remove all:** writes a copy with all metadata stripped, including GPS, camera serials and embedded thumbnails.

Edit leaves empty fields as they are and writes `photo-tagged.<ext>`; Remove all writes `photo-stripped.<ext>`. Both change only the metadata blocks, never the image or media data.

Images (JPEG, PNG, WebP) use EXIF. Edit writes Title to XPTitle, Author to Artist, Date to DateTimeOriginal, Description to ImageDescription and Copyright to Copyright. *Remove GPS location* deletes the EXIF GPS fields and the XMP packet, which can hold a copy of them. Remove all drops EXIF, XMP, IPTC, comments, text chunks and embedded previews, and keeps the color profile.

Video and audio (MP4, MOV, MKV, WebM, AVI, WMV, MP3, M4A, WAV, FLAC, OGG, Opus, AIFF, WMA, ALAC) use the container's tags, read with ffprobe and written by FFmpeg copying every video, audio and subtitle stream; data tracks such as timecodes are not kept. View also lists the chapter count and cover art. Edit writes Title to `title`, Author to `artist`, Date to `date`, Description to `comment` and Copyright to `copyright`, and keeps the other tags, chapters and cover art; *Remove GPS location* deletes every location tag. Ogg and Opus tags live on the audio stream; AIFF gets an ID3 chunk. Remove all drops file and stream tags, and also chapters and cover art unless *Remove chapters* or *Remove cover art* is turned off.

PDF uses the Info dictionary and the XMP packet, read and written with MuPDF. View lists both; XMP fields keep their XMP names, such as `dc:title`. Edit offers Title, Author, Description and Keywords, writes them to Info as Title, Author, Subject and Keywords, and replaces `dc:title`, `dc:creator`, `dc:description`, `pdf:Keywords` and `dc:subject` in the XMP packet when there is one. Remove all drops Info, every XMP packet and page thumbnails. A protected PDF asks for its password, and the copy keeps the protection.

### Document tidy (TIDY)

For DOCX, ODT, Markdown and HTML files. Writes a clean copy with the suffix `-tidy`, same format.

Uses the same cleaning rules as Clean Paste (FR-42): removes colors, backgrounds, stray fonts and sizes, empty paragraphs, double spaces and invisible characters. Keeps headings, lists, emphasis, links, tables, images and footnotes. DOCX and ODT output use the font from the Clean Paste settings.

Figure captions become a normal paragraph under the image. Images embedded in HTML as data URIs are not kept. DOCX and ODT document properties such as the title are not kept.

## File actions (ACT)

Shown in the **Actions** group for any selection, including folders and unsupported files.

| ID | Action | Behavior | Platforms |
|---|---|---|---|
| ACT-1 | AirDrop | Opens the AirDrop sheet with the files. | `mac` |
| ACT-2 | Share | Opens the system share dialog. | `win` |
| ACT-3 | Copy | Puts the files on the clipboard so they paste in Finder, Explorer or the file manager. | all |
| ACT-4 | Move | Asks for a folder, then moves the files. The only action that changes the original's location; it asks for confirmation. | all |
| ACT-5 | Copy path | Copies full paths, one per line. | all |
| ACT-6 | Open in Terminal | Opens the default terminal in the file's folder (or the folder itself). | all |
| ACT-7 | Float | Opens a small always-on-top window with a preview of each file. The preview can be dragged into other apps. Closing it changes nothing. | all |

## Clean Paste (CLEAN)

| ID | Feature |
|---|---|
| CLEAN-1 | Advanced way: global hotkey that cleans the clipboard and pastes. Default `Cmd+Shift+V` / `Ctrl+Shift+V`. |
| CLEAN-2 | Advanced way: tray menu item Clean clipboard (no paste). |
| CLEAN-3 | Cleans HTML from AI chats (ChatGPT, Claude, Gemini, Copilot), Word, Google Docs, Notion and web pages. Tables are repaired: short rows are padded with empty cells so every row has the same number of columns, and the first row becomes the header row when the table has none. Tables that use merged rows are left as they are. |
| CLEAN-4 | Turns raw Markdown in plain text into rich text. Ragged Markdown tables are repaired first: missing or extra cells, a missing or malformed separator row, and uneven or missing outer pipes all become a table with equal columns and a header row. A line with a pipe in ordinary prose is not treated as a table. |
| CLEAN-5 | Output style: Clean rich text (default), Plain text or Markdown. Rich text tables keep visible borders, cell padding and even column widths so they stay tables when pasted into Word or Google Docs. Markdown output writes tables as aligned pipe tables. Plain text writes tab-separated rows. |
| CLEAN-6 | Font for rich output: System default (default), or any installed font; font size (default: none, so the target app decides). |
| CLEAN-7 | Fixes: non-breaking and double spaces, zero-width characters, soft hyphens, hard line breaks inside paragraphs, mixed bullet characters, smart quotes left as-is. |
| CLEAN-8 | The Clean Paste screen: a big paste box (a rich editable area that keeps the HTML of what is pasted, and also takes typed text or Markdown) and the cleaned result next to it, updated about 250 ms after each change. Above the result: font (System default or an installed font), font size and style (Rich text, Plain text, Markdown). They start from the Clean Paste settings and changing them here does not change the settings. **Copy cleaned** puts rich HTML and its plain text on the clipboard (the plain text or Markdown for those styles); **Copy as plain text** puts text only. The clipboard changes only when a copy button is pressed. A note under the screen names the hotkey (CLEAN-1) and the tray item (CLEAN-2) as the advanced way and links to Settings. |
| CLEAN-9 | **Save as Word (.docx)** on the Clean Paste screen turns the cleaned rich result into a Word file with the bundled pandoc, whatever style is selected. It is saved as `Clean Paste.docx` in the output folder from Settings, or in a folder chosen in a dialog when Settings keeps outputs next to the original (pasted content has no original file). A name that exists gets `(2)`, `(3)` and so on, and nothing is overwritten. The export shows as a job in the Jobs panel. Tables keep thin grey borders in Word. The Word file does not use the font and size controls. |

Platform note: on Linux with Wayland, global hotkeys and simulated paste may be unavailable depending on the desktop. The tray item always works, and Settings explains how to bind a desktop shortcut to `mikasa --clean-clipboard`.

macOS note: pasting needs Accessibility permission. The first use shows a one-time guide. Without permission, the hotkey still cleans the clipboard and shows "Cleaned. Press Cmd+V to paste."

## App

| ID | Feature |
|---|---|
| APP-1 | Jobs panel: progress, cancel, open output, reveal in folder, error details. Clear finished jobs. |
| APP-2 | Settings window (see FR-52). |
| APP-3 | Tray icon and menu. Runs in the background after the window closes. |
| APP-4 | Launch at login (off by default). |
| APP-5 | Opt-in update check from GitHub Releases. |
| APP-6 | About window with version, license and third-party notices. |
| APP-7 | Command line: `mikasa <files>` opens the app with those files selected; `mikasa --clean-clipboard` runs Clean Paste once. |

## Not in v1

Ideas kept out of scope so v1 ships. Each needs its own issue before work starts.

- OCR for scanned PDFs and images.
- Batch rename.
- Translations.
- Windows on ARM and Linux ARM builds.
- Finder, Explorer and file manager context-menu integration.
