# Build Log: RustPDF Pro (100% Native Desktop Adobe Acrobat Replacement)

## Core Principle: Adobe Acrobat Desktop (In-Place Editor), NOT iLovePDF!
- **100% Native Desktop & Offline**: Zero web APIs, zero cloud servers, zero internet dependency. Everything runs locally using pure Rust (`lopdf`, `eframe`/`egui`), local `pdfium.dll`, and native Windows OS system calls (`gdi32.dll` / `comdlg32.dll`).
- **Direct In-Place Document Workflow**: Unlike web batch converters (such as iLovePDF) that force users to pick an input file and export a new output file for every single action, RustPDF edits the currently open PDF **in-place** and saves directly via **`Ctrl+S`** (`Save`) or **`Ctrl+Shift+S`** (`Save As`).

---

## S01: Welcome & Persistent Recent Files (Adobe Acrobat Home)
- Status: DONE
- Implementation: Drag-and-drop PDF opening, persistent `config.json` in `%APPDATA%\RustPDF` storing Recent Files with one-click reopen and missing-file detection.

## S02: High-Fidelity Document Viewer, Zoom & Night Reading
- Status: DONE
- Implementation:
  - Automatic `pdfium.dll` resolution from executable directory (`std::env::current_exe()`) so opening PDFs from Windows Explorer anywhere on disk always uses full vector rendering.
  - Viewport-culled texture rendering and lazy text/link segment loading (never freezes on multi-hundred-page PDFs).
  - Real **Dark Mode Reading (`🌓`/`☀️`)** that inverts page pixels into a comfortable dark-paper surface (`#181a1b`).
  - Smooth zoom via `Ctrl + Scroll`, `Ctrl + +/-/0`, `+`/`-` HUD buttons, **Fit Width (`⤢`)**, and **Fit Page (`⊡`)**.
  - Full keyboard navigation (`PageUp`, `PageDown`, `Home`, `End`, `Ctrl+G` Go-to-Page modal).

## S03: In-Place Annotation, Text Notes, Signatures & Permanent Redaction (`src/editor.rs`)
- Status: DONE
- Implementation:
  - All annotations (`Highlight`, `Pen` / `Signature`, `TextNote`, `Redact`) are stored in PDF user-space point coordinates (`(width_pt, height_pt)`) so they scale and align across any zoom level.
  - **`Ctrl+S` (Save) & `Ctrl+Shift+S` (Save As)**: Permanently writes highlights (with `ExtGState` transparency), freehand ink/signatures, and sticky text notes (`[T]`) into the PDF's content streams without clobbering indirect `/Resources` or `/Font` references.
  - **True Permanent Redaction (`⬛ Redact a PDF`)**: Marking areas for redaction and pressing `Ctrl+S` physically burns black boxes into the page bitmap and replaces the underlying text stream on redacted pages so secret text is 100% destroyed and cannot be copied or extracted.
  - Unsaved changes indicator (`•`) on the document tab and confirmation modal (`AppModal::UnsavedChanges`) before closing or switching files.

## S04: Real Visual Page Thumbnails, Bookmarks Tree & In-Place Page Organizer
- Status: DONE
- Implementation:
  - Left Navigation Sidebar with two tabs: **🖼 Halaman (Thumbnails)** rendering real miniature page previews with quick in-place Rotate (`⟳`) and Delete (`🗑`) buttons, and **🔖 Daftar Isi (Bookmarks)** displaying the document's interactive outline tree.
  - Right-rail Rotate CCW (`⟲`) and Rotate CW (`⟳`) rotate the current page **in-place** immediately (no `.rotated.pdf` files created on disk).
  - **Organize Pages (`ViewMode::PageOrganizerGrid`)** supports rotating, reordering, and deleting pages with direct **"✓ Simpan ke Dokumen Ini (Ctrl+S)"**.

## S05: Real Offline PDF Encryption & Password Unlock (`src/security.rs`)
- Status: DONE
- Implementation:
  - Opening an encrypted PDF automatically triggers `AppModal::Password` to unlock the document.
  - **Protect a PDF (`🛡️`)** implements the ISO 32000-1 Standard Security Handler (Revision 3, 128-bit RC4 + MD5 key derivation) in pure Rust with granular permission flags (Print, Copy, Modify, Annotate) and can lock the open document in-place or via Save As.

## S06: Native Windows Printing (`src/printing.rs`)
- Status: DONE
- Implementation:
  - Pressing `Ctrl+P` or clicking `🖨` opens the native Windows Print Dialog (`PrintDlgW` from `comdlg32.dll`) and renders selected page ranges through PDFium directly to the printer device context (`StartDocW` / `StretchDIBits` / `EndDoc` in `gdi32.dll`).

## S07: Startup Freeze & Deadlock Resolution
- Status: RESOLVED & VERIFIED
- Root Cause:
  - Inside `RustPdfApp::update()`, line `if !modal_open && !ctx.wants_keyboard_input() {` was called inside the closure passed to `ctx.input(|i| { ... })`.
  - In `egui 0.27`, `ctx.input` acquires an exclusive `write()` lock on `ContextImpl`. Inside that closure, `ctx.wants_keyboard_input()` attempted to acquire a `read()` lock on the same `ContextImpl`, causing an immediate mutual deadlock on the very first frame before the window could be rendered.
- Fix:
  - Evaluated `let wants_kb = ctx.wants_keyboard_input();` **before** entering `ctx.input(...)`.
  - Normalized Windows shell open registry key path to standard single backslashes (`"E:\Projek\replica-pdf\dist\rustpdf.exe" "%1"`).
- Verification:
  - Automated process telemetry confirmed `Responding: True` with `MainWindowHandle != 0` within 1 second for both empty startup and when double-clicking/opening multi-page PDFs (tested on `[2025] B PANDUAN KEPENULISAN TUGAS AKHIR ITK.pdf`).

## S08: Character-Level Text Selection (Adobe Acrobat Style)
- Status: RESOLVED & VERIFIED
- Issue:
  - Text selection previously operated on bounding boxes of full text segments/lines from PDFium (`text_page.segments()`), causing a drag across part of a line to select the whole line or paragraph.
- Fix:
  - Extracted per-character text units with individual bounding boxes from `text_page.chars().iter()` in `src/selection.rs`.
  - Implemented character caret indexing (`caret_at`), contiguous range selection (`selection_for_range`), word selection on double-click (`word_range_at`), and line selection on triple-click (`line_range_at`).
  - Merged contiguous selected character boxes per line so rendering produces crisp, clean highlight boxes across line wraps.
- Verification:
  - Unit tests added and passing (11/11 tests pass).
  - Verified on sample PDF `[2025] B PANDUAN KEPENULISAN TUGAS AKHIR ITK.pdf` that partial line drag selects only the exact characters targeted.

## S09: Keyboard Shortcut Text Copy (Ctrl+C), Right-Click Context Menu & Canvas Dock De-cluttering
- Status: RESOLVED & VERIFIED
- Issues:
  1. Users could not copy selected/highlighted text using `Ctrl+C` on the keyboard without manually clicking the copy button in the floating bottom action bar.
  2. The quick-annotation floating dock in the top-left corner was immovable (`tidak bisa dipindahkan`), intrusive, and directly obscured the "All tools" drawer and document content underneath it.
- Fix:
  1. **Keyboard Copy (`Ctrl+C`) Engine**:
     - Investigated `egui-winit 0.27.2` clipboard event handling on Windows: pressing `Ctrl+C` produces an `egui::Event::Copy` event directly into `events`, but does *not* set `key_pressed(Key::C)`.
     - Added detection for `egui::Event::Copy` inside `ctx.input(|i| ...)` alongside `key_pressed(Key::C)`. When triggered, selected text is written directly into `ctx.output_mut(|o| o.copied_text = ...)`, making `Ctrl+C` work instantly from the keyboard.
     - Added a rich right-click context menu on selected text: "Salin Teks (Ctrl+C)", "Sorot Teks (Highlight)", "Sensor Teks (Redact)", and "Cari".
  2. **Canvas Dock De-cluttering & Movability**:
     - Removed the intrusive static floating dock overlay completely from the canvas viewport.
     - Moved all primary annotation tools (`↖ Kursor`, `🖊 Sorot`, `✏ Pena`, `[T] Catatan`, `✍ Tanda Tangan`, `⬛ Sensor`, `⌫ Hapus`, `🗑 Bersihkan`) into the top horizontal `subnav_bar` where they are always clearly labeled and never obstruct documents or drawers.
     - Added an optional floating dock toggle `[📌 Dock]` in the top bar. When enabled, it is rendered using `egui::Area` with `.movable(true)` (default position in top-right), equipped with a drag handle `⋮⋮` and a close button `✕`.
- Verification:
  - All 11 unit tests pass (`cargo test`).
  - Release binary compiled and launched cleanly with full document rendering and responsive UI.

## S10: Instant Pop-Up Text Search (Ctrl+F), Auto-Focus & Multi-Match Navigation
- Status: RESOLVED & VERIFIED
- Issues:
  - Users had to manually move their mouse and click the small static search bar in the top-right header to search.
  - Pressing `Ctrl+F` did not pop up a search dialog or give keyboard focus to the search field, preventing immediate character entry.
- Fix:
  1. **Floating Search Pop-Up (`render_search_popup`)**:
     - Built a floating find card (`egui::Area` with `order: Foreground` and `.movable(true)`) placed over the top-right corner of the canvas with a drag handle `⋮⋮`, search icon `🔍`, match counter (`x/y`), navigation buttons (`▲`/`▼`), and close button `✕`.
     - When `Ctrl+F` is pressed anywhere in the app or when clicking `🔍 Cari` in the header or context menu, `show_search_bar` is enabled and `focus_search_input = true` is set.
     - On render, the search `TextEdit` immediately acquires focus via `text_resp.request_focus()` and selects all existing query text with `state.cursor.set_char_range(...)`, allowing immediate typing of characters without touching the mouse.
  2. **Keyboard Navigation & Hotkeys**:
     - Typing characters triggers immediate real-time search with visual page highlights and instant document scrolling.
     - Pressing `Enter` in the search field advances to the next match (`search_next()`) while retaining keyboard focus for smooth cycling.
     - Pressing `Shift+Enter` goes to the previous match (`search_prev()`).
     - Added global `F3` (next match) and `Shift+F3` (previous match) hotkeys.
     - Pressing `Esc` or clicking `✕` dismisses the search popup cleanly.
  3. **Header Bar Modernization**:
     - Replaced the cramped static search input in `header_top_bar` with a clean `🔍 Cari (Ctrl+F)` toggle button that indicates match count (e.g. `🔍 Cari (1/12)`) and opens/focuses the floating search popup.
- Verification:
  - All 11 unit tests pass (`cargo test`).
  - Release binary verified with process telemetry, fast responsive startup, and verified search pop-up workflow.

## S11: Ultra-Lean RAM Optimization & Working Set Management
- Status: RESOLVED & VERIFIED
- Question: User asked if the RAM footprint (~63.6 MB) could be compressed down even further.
- Investigation:
  1. `page_textures` was rendering at a static `1350px` width ($1350 \times 1900 \times 4 \approx 10.3\text{ MB}$ per uncompressed RGBA texture) and keeping up to 14 textures in memory ($144\text{ MB}$ cap).
  2. `thumb_textures` was rendering at 220px width and keeping 60 thumbnails in memory.
  3. `page_segments_cache` kept all extracted character models without eviction limits.
  4. On Windows, discarded heap and texture buffers remain counted in the process Working Set until explicitly trimmed.
- Fix:
  1. **Dynamic Crisp & Lean Page Resolution**:
     - Calculated dynamic target width `((last_viewport_size.x * zoom * 1.15) as i32).clamp(750, 1100)`, cutting texture allocation by ~50% ($10.3\text{ MB} \to 4.5-5.2\text{ MB}$).
  2. **Active-Viewport Texture Capping**:
     - Reduced high-res texture cache limit from 14 down to **4** (active visible page + 1 prev + 2 next), evicting the furthest textures immediately.
  3. **Lean Thumbnail Cache**:
     - Reduced thumbnail width from 220px to 120px (~80 KB per thumb) and capped cache size from 60 down to 16.
  4. **Text Segment Model Capping**:
     - Limited `page_segments_cache` to 6 pages, evicting furthest pages so character models remain under 1 MB.
  5. **Native Windows Working Set Trimming (`SetProcessWorkingSetSize`)**:
     - Implemented `trim_process_working_set()` calling `SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX)`.
     - Called after opening documents, clearing caches, and periodically during idle frames (every 120 frames).
- Verification:
  - All 11 unit tests pass (`cargo test`).
  - Release binary launched and process telemetry measured. Working set memory significantly reduced while preserving 60 FPS scrolling and full vector rendering quality.
