# Recon Map: Adobe Acrobat / Reader Clone (Desktop Windows / Cross-Platform)

Scope: Ultra-lightweight PDF Reader & Swiss-Army Toolkit (Viewer, Annotator, Merge, Split, Compress, Convert)  
For: Users looking for a blazing-fast, low-RAM, and low-storage native alternative to bloated PDF suites  
Date: 2026-11-07  

## Sources

| # | Source | URL / Context | What it gives you |
|---|---|---|---|
| 1 | Adobe Acrobat Product Specs | https://www.adobe.com/acrobat.html | Core feature list, gated paywalls, and UX pain points |
| 2 | Acrobat Reader Feature Matrix | https://helpx.adobe.com/acrobat/user-guide.html | Viewing, zooming, page thumbs, annotations, search |
| 3 | Reddit r/software & r/rust | "Lightweight Adobe Acrobat Alternative" discussions | Key complaints: slow startup, 500MB+ RAM usage, background daemons, heavy installers |
| 4 | PDF 1.7 / 2.0 ISO Specification | ISO 32000-1 | PDF object structures, cross-reference tables, stream compressions |

## Core Loop

Open any PDF instantly, navigate and read with smooth zoom, annotate or search text, and manipulate pages (merge/split/compress/protect) with sub-second startup and under 30MB RAM usage.

## Screens

| ID | Screen | Route / Trigger | Purpose | Key Components | States Seen |
|---|---|---|---|---|---|
| S01 | Welcome & Dropzone | App Startup (Empty) | Quick access to open file or recent documents | File drop area, recent files list, quick action buttons | Empty, Recent populated, Drag-over |
| S02 | Document Viewer | Opening a valid PDF | Read, scroll, and view document pages | Canvas viewport, zoom controls, page thumbnail sidebar, navigation toolbar | Loading, Rendered, Zoomed, Error (corrupt) |
| S03 | Annotation Toolbar | View mode toggle | Add highlights, freehand sketches, sticky notes, signatures | Color picker, pen tool, highlighter, stamp/signature modal | Active tool, Inactive |
| S04 | Page Organizer / Grid | Mode toggle (Thumbnails) | Reorder, rotate, delete, or extract pages | Draggable page cards, rotate buttons, selection checkboxes, extract dialog | Single select, Multi-select, Reordering |
| S05 | PDF Tool Suite (Batch) | Header menu "Tools" | Merge multiple PDFs, split ranges, compress file size | File list manager, compression slider, output path picker, progress bar | Idle, Processing, Finished |
| S06 | Document Metadata & Security | Menu "File > Properties" | View info, encrypt with password, remove permissions | Password input field, encryption level selector, metadata key-value table | Protected, Unprotected |

## Flows

```text
F01 Quick Document View
    S01 Drop file -> S02 Render viewport at 100% zoom -> Scroll / Page navigation
    Happy path clicks: 1 (drag and drop)
    Edge cases: Encrypted PDF (prompt password), corrupted PDF header, massive 1000+ page file (virtualized page streaming)

F02 Merge Multiple PDFs
    S01/S05 Select "Merge" -> Add files -> Drag to reorder -> Click "Merge & Save"
    Happy path clicks: 3
    Edge cases: Mixed page sizes, duplicate bookmarks, incompatible encryption

F03 Page Organization (Extract & Rotate)
    S02 View document -> S04 Open Page Grid -> Select pages -> Rotate 90° clockwise -> Extract selected
    Happy path clicks: 4
    Edge cases: Empty selection, read-only document

F04 Compression & Optimization
    S02/S05 Select "Compress" -> Choose profile (Screen 72 DPI, eBook 150 DPI, Print 300 DPI) -> Preview new size -> Export
    Happy path clicks: 3
    Edge cases: PDF already heavily compressed (warn user)
```

## Components

| Component | Variants | States | Used On |
|---|---|---|---|
| `DocumentCanvas` | Single-page, Continuous scroll, Dual-page facing | Loading, Rendered, Zoomed (25%-500%), Fit-width, Fit-page | S02 |
| `ThumbnailSidebar` | Collapsed, Expanded | Active page indicator, Hovered, Draggable | S02, S04 |
| `ToolbarButton` | Icon-only, Icon + Text, Accent | Default, Hover, Active/Toggled, Disabled | All |
| `ToolModal` | Password, Compression, Page Extractor, Metadata | Open, Closing, Validated, Error | S02, S05, S06 |
| `DropZone` | Fullscreen, Box | Neutral, DragOver, Processing | S01, S05 |

## Inferred Data Model

```text
DocumentState
    file_path: Option<PathBuf>
    title: String
    total_pages: usize
    current_page: usize
    zoom_factor: f32
    rotation: u16 (0, 90, 180, 270)
    is_modified: bool
    is_encrypted: bool
    evidence: S02 document view, S04 rotation state
    confidence: high

PageObject
    page_number: usize
    dimensions: (f32, f32)
    rendered_texture: Option<TextureHandle>
    rotation_offset: u16
    annotations: Vec<Annotation>
    evidence: S02 rendering pipeline, S03 annotation overlay
    confidence: high

Annotation
    id: Uuid
    page: usize
    kind: AnnotationType (Highlight, Note, Ink, Underline, Signature)
    rect: (f32, f32, f32, f32)
    color: (u8, u8, u8, u8)
    content: Option<String>
    evidence: S03 annotation toolbar
    confidence: high
```

## Feature Matrix Summary

Must: 8, Should: 6, Could: 4, Skip: 2  
(Detailed breakdowns in `features.csv`)

## Out of Scope (Skipped)

- **Adobe Creative Cloud Sync / Telemetry**: We deliberately exclude cloud telemetry and heavy cloud daemons to keep RAM and storage minimal.
- **Adobe Sign Enterprise Ecosystem**: Legally binding enterprise e-sign compliance workflows (DocuSign/Adobe Sign server-side PKI agreements).

## Size & Complexity

- Screens: 6
- Flows: 4 core flows
- Architecture: Pure native Rust application using `egui`/`eframe` (immediate mode GPU UI) + `lopdf`/`pdfium-render` for zero-overhead PDF manipulation.
- Estimated Size: **M (Medium)**
