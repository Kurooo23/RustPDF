use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewMode {
    SinglePage,
    Continuous,
    PageOrganizerGrid,
    ToolSuite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnnotationTool {
    None,
    Highlight,
    Pen,
    Eraser,
    TextNote,
    /// Marks an area for permanent removal (applied on save).
    Redact,
}

/// A pending (not yet saved) annotation.
///
/// `points` are in **PDF user-space points** of the original page, so the
/// annotation stays glued to the content regardless of zoom or rotation and
/// can be written into the file as-is.
///
/// - Pen / Highlight (freehand): polyline
/// - Highlight from text selection (`text == Some("")` marker not used):
///   stored as `AnnotationTool::Highlight` with `rect_mode = true`, two corners
/// - TextNote: one point (top-left of the note) + `text`
/// - Redact: two corners
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Annotation {
    pub page: usize,
    pub tool: AnnotationTool,
    pub points: Vec<(f32, f32)>,
    pub color_rgba: [u8; 4],
    /// Stroke width in PDF points.
    pub thickness: f32,
    pub text: Option<String>,
    /// For highlights created from a text selection: points are rectangle corners.
    #[serde(default)]
    pub rect_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub recent_files: Vec<PathBuf>,
    pub default_zoom: f32,
    pub dark_mode: bool,
    pub show_sidebar: bool,
    #[serde(default)]
    pub dark_reading: bool,
    #[serde(default = "default_true")]
    pub continuous_scroll: bool,
}

fn default_true() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            recent_files: Vec::new(),
            default_zoom: 1.0,
            dark_mode: true,
            show_sidebar: true,
            dark_reading: false,
            continuous_scroll: true,
        }
    }
}

impl AppConfig {
    fn config_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("id", "RustPDF", "RustPDF")
            .map(|d| d.config_dir().join("config.json"))
    }

    pub fn load() -> Self {
        Self::config_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(path) = Self::config_path() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(json) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(path, json);
            }
        }
    }

    pub fn push_recent(&mut self, path: &std::path::Path) {
        self.recent_files.retain(|p| p != path);
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(12);
        self.save();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppModal {
    None,
    CombineFiles,
    ExportPdf,
    CreatePdf,
    ProtectPdf,
    CompressPdf,
    Summary,
    DocumentProperties,
    /// The file is password protected and needs a password to open.
    Password,
    /// Asked before closing/replacing a document with unsaved changes.
    UnsavedChanges,
    /// Typing the text of a new note.
    TextNoteInput,
    /// Jump to a page number.
    GoToPage,
}

/// What to do after the "unsaved changes" question is answered.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum PendingAction {
    CloseDocument,
    OpenFile(PathBuf),
    ExitApp,
}

#[derive(Debug, Clone, Default)]
pub struct DocumentMetadata {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub creator: String,
    pub producer: String,
    pub page_count: usize,
    pub file_size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct OutlineItem {
    pub title: String,
    pub depth: usize,
    pub page: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ToolkitStats {
    pub original_size_bytes: u64,
    pub output_size_bytes: u64,
    pub duration_ms: u128,
    pub pages_processed: usize,
}

#[derive(Debug, Clone)]
pub struct SearchHighlightRect {
    pub norm_left: f32,
    pub norm_top: f32,
    pub norm_right: f32,
    pub norm_bottom: f32,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct SearchMatch {
    pub page: usize,
    pub snippet: String,
    pub rects: Vec<SearchHighlightRect>,
}

#[derive(Debug, Clone)]
pub struct PageTextSegmentModel {
    pub norm_rect: SearchHighlightRect,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct PageLinkModel {
    pub norm_rect: SearchHighlightRect,
    pub target_url: Option<String>,
    pub target_page: Option<usize>,
    pub tooltip: String,
}
