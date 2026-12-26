# Architecture: RustPDF (Ultra-Lightweight Adobe Acrobat / Reader Replica)

A clean-room native desktop clone of Adobe Acrobat's essential features, engineered in Rust for sub-second startup, minimal disk footprint (<15MB standalone binary), and under 30MB RAM usage.

## Stack

| Layer | Choice | Why |
|---|---|---|
| Language | Rust 2021 Edition | Zero-cost abstractions, memory safety without garbage collector overhead, blazing execution speed. |
| GUI Framework | `egui` & `eframe` | Pure Rust immediate-mode GUI. Compiles directly to native DirectX/Vulkan/OpenGL, zero WebView/Chromium bloat, starts in < 50ms, consumes ~20MB RAM. |
| PDF Engine (Core) | `lopdf` + `pdf-writer` | Pure Rust PDF parsing, manipulation, merging, splitting, compression, and object re-indexing. No C/C++ linking required for core toolkit. |
| Page Rendering | `image` + GPU Textures | Efficient raster rendering with texture streaming into egui canvas. |
| Parallel Processing | `rayon` | Multi-threaded page rendering and batch processing across all CPU cores without blocking UI. |
| Local State & Config | `directories` + `serde_json` | Clean local configuration stored in `%APPDATA%/rustpdf/config.json` for recent files, favorites, and settings. |
| Packaging & Distribution | Cargo + Windows Resource Compiler (`winres`) | Single standalone `.exe` without installer baggage or background update daemons. |

## Internal Data Model & Architecture

```rust
// Core state model
pub struct DocumentState {
    pub file_path: Option<PathBuf>,
    pub document: Option<lopdf::Document>,
    pub total_pages: usize,
    pub current_page: usize,
    pub zoom: f32,
    pub rotation: u16,
    pub view_mode: ViewMode, // Single, Continuous, Grid
    pub annotations: Vec<Annotation>,
    pub is_dirty: bool,
}

pub struct Annotation {
    pub page: usize,
    pub kind: AnnotationKind, // Highlight, Note, Freehand, Stamp
    pub points: Vec<egui::Pos2>,
    pub color: egui::Color32,
    pub thickness: f32,
}

pub struct PdfToolkit {
    // Zero-overhead batch tools
    pub fn merge(files: &[PathBuf], output: &Path) -> Result<()>;
    pub fn split(input: &Path, ranges: &[Range<usize>], output_dir: &Path) -> Result<()>;
    pub fn rotate(input: &Path, pages: &[usize], angle: i32, output: &Path) -> Result<()>;
    pub fn compress(input: &Path, output: &Path) -> Result<CompressionStats>;
}
```

## Performance Benchmark Goals vs Adobe Acrobat

| Metric | Adobe Acrobat / Reader | RustPDF (Target) | Improvement |
|---|---|---|---|
| Installer Size | 350 MB - 1.2 GB | ~12 - 15 MB | **~98% smaller** |
| Idle RAM Usage | 250 MB - 600 MB | 18 MB - 30 MB | **~95% less RAM** |
| Startup Time | 2.5s - 6.0s | < 0.1s (Instant) | **25x - 60x faster** |
| Background Processes | 4-6 services (ARM, Telemetry, Cloud) | 0 services (Pure standalone) | **Zero background CPU** |
| Pricing / License | $19.99/month (subscription paywalls) | 100% Free & Open-Source | **No paywalls** |

## The Parts That Bite

- **PDF Cross-Reference (XRef) Repair**: Many real-world PDFs have corrupted or fragmented XRef tables from poor exporters. `lopdf` includes recovery mechanisms that we expose to safely repair documents on open.
- **Font Rendering & Unicode Mapping**: To extract text cleanly, PDFs map glyph indices to Unicode via `/ToUnicode` CMaps. We implement fallback ASCII/Latin1 extraction for legacy documents.
- **Large Document Streaming**: Opening a 2000-page document must not load all page textures into VRAM simultaneously. We employ a virtualized viewport: only the visible page and adjacent ±2 buffer pages are rendered and kept in memory.

## Build Order

1. **Vertical Slice (Core Reader & Shell)**:
   - Scaffold Rust crate with `eframe`, `lopdf`, and `serde`.
   - Setup main application window, menu bar, and responsive dropzone.
   - Implement PDF loading and metadata extraction.
2. **Page Navigation & Viewport**:
   - Canvas zoom, fit-to-width, fit-to-page, pan, and continuous page scrolling.
   - Sidebar thumbnail generator and navigation slider.
3. **Swiss-Army Toolkit (Batch Actions)**:
   - PDF Merge tool.
   - PDF Split & Range Extractor.
   - Page Organizer (Rotate 90°/180°, Reorder, Delete).
   - PDF Stream Compressor (de-duplicate fonts and compress uncompressed streams).
4. **Annotation & Export**:
   - Highlight and freehand ink pen overlay.
   - Export pages to high-res PNG/JPEG.
