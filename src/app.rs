use crate::editor;
use crate::models::{
    Annotation, AnnotationTool, AppConfig, AppModal, PageLinkModel, PageTextSegmentModel,
    PendingAction, SearchHighlightRect, SearchMatch, ViewMode,
};
use crate::pdf_engine::{LoadedDocument, OpenDocError};
use crate::printing;
use crate::security::Permissions;
use crate::selection;
use crate::toolkit::PdfToolkit;
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};
use pdfium_render::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftNavTab {
    Thumbnails,
    Bookmarks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolBadgeIcon {
    Edit,
    Note,
    Sign,
    Organize,
    Combine,
    Export,
    Create,
    Redact,
    Protect,
    Watermark,
    Compress,
    Ocr,
    Stats,
    Suite,
}

fn draw_tool_badge_icon(painter: &egui::Painter, rect: Rect, icon: ToolBadgeIcon) {
    let c = rect.center();
    let w = Color32::WHITE;
    let stroke = Stroke::new(1.5_f32, w);
    let thin = Stroke::new(1.2_f32, w);
    let pt = |dx: f32, dy: f32| Pos2::new(c.x + dx, c.y + dy);

    match icon {
        ToolBadgeIcon::Edit => {
            // Diagonal pencil body + tip
            painter.line_segment([pt(-2.8, 3.2), pt(3.2, -2.8)], Stroke::new(2.6_f32, w));
            painter.line_segment([pt(3.8, -3.4), pt(4.8, -4.4)], Stroke::new(2.6_f32, w));
            painter.add(egui::Shape::convex_polygon(
                vec![pt(-5.2, 5.2), pt(-4.2, 2.2), pt(-2.2, 4.2)],
                w,
                Stroke::NONE,
            ));
        }
        ToolBadgeIcon::Note => {
            let box_r = Rect::from_center_size(c, Vec2::new(9.5, 11.0));
            painter.rect_stroke(box_r, Rounding::same(1.5), thin);
            painter.line_segment([pt(-2.8, -2.5), pt(2.8, -2.5)], thin);
            painter.line_segment([pt(-2.8, 0.2), pt(2.8, 0.2)], thin);
            painter.line_segment([pt(-2.8, 2.9), pt(1.0, 2.9)], thin);
        }
        ToolBadgeIcon::Sign => {
            // Signature curve + baseline
            let pts = vec![
                pt(-5.2, 2.2),
                pt(-3.0, -3.5),
                pt(-0.8, 1.8),
                pt(1.6, -2.2),
                pt(3.4, 1.4),
                pt(5.2, -0.6),
            ];
            painter.add(egui::Shape::line(pts, Stroke::new(1.4_f32, w)));
            painter.line_segment([pt(-5.5, 4.6), pt(5.5, 4.6)], thin);
        }
        ToolBadgeIcon::Organize => {
            for (ox, oy) in [(-3.0, -3.0), (3.0, -3.0), (-3.0, 3.0), (3.0, 3.0)] {
                let r = Rect::from_center_size(pt(ox, oy), Vec2::new(4.2, 4.2));
                painter.rect_filled(r, Rounding::same(0.8), w);
            }
        }
        ToolBadgeIcon::Combine => {
            let back = Rect::from_center_size(pt(-2.0, -1.8), Vec2::new(7.0, 8.2));
            let front = Rect::from_center_size(pt(2.0, 1.8), Vec2::new(7.0, 8.2));
            painter.rect_stroke(back, Rounding::same(1.0), thin);
            painter.rect_filled(front, Rounding::same(1.0), w);
        }
        ToolBadgeIcon::Export => {
            // Upward arrow + open tray
            painter.line_segment([pt(0.0, 1.8), pt(0.0, -4.6)], stroke);
            painter.line_segment([pt(-2.8, -1.8), pt(0.0, -4.6)], stroke);
            painter.line_segment([pt(2.8, -1.8), pt(0.0, -4.6)], stroke);
            painter.line_segment([pt(-5.0, 1.8), pt(-5.0, 4.8)], stroke);
            painter.line_segment([pt(-5.0, 4.8), pt(5.0, 4.8)], stroke);
            painter.line_segment([pt(5.0, 4.8), pt(5.0, 1.8)], stroke);
        }
        ToolBadgeIcon::Create => {
            let page = Rect::from_center_size(c, Vec2::new(9.5, 11.2));
            painter.rect_stroke(page, Rounding::same(1.4), thin);
            painter.line_segment([pt(-2.6, 0.0), pt(2.6, 0.0)], stroke);
            painter.line_segment([pt(0.0, -2.6), pt(0.0, 2.6)], stroke);
        }
        ToolBadgeIcon::Redact => {
            let frame = Rect::from_center_size(c, Vec2::new(11.0, 9.0));
            painter.rect_stroke(frame, Rounding::same(1.2), thin);
            let bar = Rect::from_center_size(c, Vec2::new(11.0, 4.0));
            painter.rect_filled(bar, Rounding::same(0.5), w);
        }
        ToolBadgeIcon::Protect => {
            let shield = vec![
                pt(0.0, -5.6),
                pt(4.8, -3.8),
                pt(4.4, 1.0),
                pt(0.0, 5.6),
                pt(-4.4, 1.0),
                pt(-4.8, -3.8),
            ];
            painter.add(egui::Shape::closed_line(shield, stroke));
            painter.line_segment([pt(-1.8, 0.2), pt(-0.3, 1.7)], thin);
            painter.line_segment([pt(-0.3, 1.7), pt(2.2, -1.3)], thin);
        }
        ToolBadgeIcon::Watermark => {
            painter.circle_filled(pt(0.0, 1.8), 3.4, w);
            painter.add(egui::Shape::convex_polygon(
                vec![pt(0.0, -5.5), pt(-3.2, 0.8), pt(3.2, 0.8)],
                w,
                Stroke::NONE,
            ));
        }
        ToolBadgeIcon::Compress => {
            // Center bar + inward arrows from top & bottom
            painter.line_segment([pt(-5.0, 0.0), pt(5.0, 0.0)], thin);
            painter.line_segment([pt(0.0, -5.6), pt(0.0, -1.8)], thin);
            painter.line_segment([pt(-2.2, -3.4), pt(0.0, -1.6)], thin);
            painter.line_segment([pt(2.2, -3.4), pt(0.0, -1.6)], thin);
            painter.line_segment([pt(0.0, 5.6), pt(0.0, 1.8)], thin);
            painter.line_segment([pt(-2.2, 3.4), pt(0.0, 1.6)], thin);
            painter.line_segment([pt(2.2, 3.4), pt(0.0, 1.6)], thin);
        }
        ToolBadgeIcon::Ocr => {
            painter.circle_stroke(pt(-1.4, -1.4), 3.6, stroke);
            painter.line_segment([pt(1.3, 1.3), pt(4.8, 4.8)], Stroke::new(1.8_f32, w));
        }
        ToolBadgeIcon::Stats => {
            painter.rect_filled(Rect::from_min_max(pt(-4.8, 0.5), pt(-2.2, 5.0)), Rounding::same(0.5), w);
            painter.rect_filled(Rect::from_min_max(pt(-1.3, -5.0), pt(1.3, 5.0)), Rounding::same(0.5), w);
            painter.rect_filled(Rect::from_min_max(pt(2.2, -1.8), pt(4.8, 5.0)), Rounding::same(0.5), w);
        }
        ToolBadgeIcon::Suite => {
            let body = Rect::from_min_max(pt(-5.5, -2.5), pt(5.5, 4.8));
            painter.rect_stroke(body, Rounding::same(1.3), thin);
            let handle = Rect::from_min_max(pt(-2.4, -5.0), pt(2.4, -2.5));
            painter.rect_stroke(handle, Rounding::same(0.8), thin);
            painter.line_segment([pt(-5.2, 0.6), pt(5.2, 0.6)], thin);
            painter.rect_filled(Rect::from_center_size(pt(0.0, 0.6), Vec2::new(2.2, 2.2)), Rounding::same(0.4), w);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RailIcon {
    ZoomIn,
    ZoomOut,
    FitWidth,
    FitPage,
}

fn rail_icon_button(ui: &mut egui::Ui, icon: RailIcon, tooltip: &str) -> bool {
    let size = Vec2::new(30.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let visuals = ui.style().interact(&resp);
    let fill = if resp.is_pointer_button_down_on() {
        Color32::from_rgb(70, 70, 70)
    } else if resp.hovered() {
        Color32::from_rgb(58, 58, 58)
    } else {
        Color32::from_rgb(40, 40, 40)
    };
    ui.painter().rect_filled(rect, Rounding::same(4.0), fill);
    if resp.hovered() {
        ui.painter()
            .rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, Color32::from_rgb(95, 95, 95)));
    }

    let c = rect.center();
    let fg = if resp.hovered() {
        Color32::WHITE
    } else {
        visuals.fg_stroke.color
    };
    let s = Stroke::new(1.6_f32, fg);
    let thin = Stroke::new(1.3_f32, fg);
    let pt = |dx: f32, dy: f32| Pos2::new(c.x + dx, c.y + dy);

    match icon {
        RailIcon::ZoomIn => {
            ui.painter().line_segment([pt(-4.5, 0.0), pt(4.5, 0.0)], s);
            ui.painter().line_segment([pt(0.0, -4.5), pt(0.0, 4.5)], s);
        }
        RailIcon::ZoomOut => {
            ui.painter().line_segment([pt(-4.5, 0.0), pt(4.5, 0.0)], s);
        }
        RailIcon::FitWidth => {
            ui.painter().line_segment([pt(-6.0, -4.2), pt(-6.0, 4.2)], thin);
            ui.painter().line_segment([pt(6.0, -4.2), pt(6.0, 4.2)], thin);
            ui.painter().line_segment([pt(-3.8, 0.0), pt(3.8, 0.0)], thin);
            ui.painter().line_segment([pt(-1.8, -2.1), pt(-4.0, 0.0)], thin);
            ui.painter().line_segment([pt(-1.8, 2.1), pt(-4.0, 0.0)], thin);
            ui.painter().line_segment([pt(1.8, -2.1), pt(4.0, 0.0)], thin);
            ui.painter().line_segment([pt(1.8, 2.1), pt(4.0, 0.0)], thin);
        }
        RailIcon::FitPage => {
            // 4 corner brackets framing a small page rect
            ui.painter().line_segment([pt(-5.5, -2.2), pt(-5.5, -4.8)], thin);
            ui.painter().line_segment([pt(-5.5, -4.8), pt(-2.8, -4.8)], thin);
            ui.painter().line_segment([pt(5.5, -2.2), pt(5.5, -4.8)], thin);
            ui.painter().line_segment([pt(5.5, -4.8), pt(2.8, -4.8)], thin);
            ui.painter().line_segment([pt(-5.5, 2.2), pt(-5.5, 4.8)], thin);
            ui.painter().line_segment([pt(-5.5, 4.8), pt(-2.8, 4.8)], thin);
            ui.painter().line_segment([pt(5.5, 2.2), pt(5.5, 4.8)], thin);
            ui.painter().line_segment([pt(5.5, 4.8), pt(2.8, 4.8)], thin);
            ui.painter().rect_stroke(Rect::from_center_size(c, Vec2::new(4.4, 5.2)), Rounding::same(0.6), thin);
        }
    }

    resp.on_hover_text(tooltip).clicked()
}

pub struct RustPdfApp {
    pub config: AppConfig,
    pub loaded_doc: Option<LoadedDocument>,
    pub current_page: usize,
    pub zoom: f32,
    pub view_mode: ViewMode,
    pub active_tool: AnnotationTool,
    pub active_color: Color32,
    pub stroke_width: f32,
    pub annotations: Vec<Annotation>,
    pub redo_stack: Vec<Annotation>,
    pub is_drawing: bool,
    pub status_message: String,

    // Tool Suite State
    pub merge_file_list: Vec<PathBuf>,
    pub split_start_page: usize,
    pub split_end_page: usize,
    pub current_page_text: String,
    pub cached_page_num: usize,

    // Pro Toolkit & In-Place Page Organizer State
    pub img_to_pdf_list: Vec<PathBuf>,
    pub watermark_text: String,
    pub organizer_page_order: Vec<usize>,
    pub organizer_rotations: HashMap<usize, i32>,

    // Search Engine (Ctrl+F)
    pub show_search_bar: bool,
    pub search_query: String,
    pub search_results: Vec<SearchMatch>,
    pub current_search_idx: usize,
    pub page_text_cache: HashMap<usize, String>,
    pub focus_search_input: bool,
    pub frames_since_trim: usize,

    // PDFium High-Fidelity Renderer & Page Texture Caches
    pub pdfium: Option<Pdfium>,
    /// Keyed by `(orig_page_num, rotation_deg, dark_mode_reading)`
    pub page_textures: HashMap<(usize, i32, bool), egui::TextureHandle>,
    /// Low-res thumbnail textures keyed by `(orig_page_num, rotation_deg)`
    pub thumb_textures: HashMap<(usize, i32), egui::TextureHandle>,
    pub continuous_scroll: bool,
    pub scroll_to_page: Option<usize>,
    pub last_viewport_size: Vec2,

    // Modern Adobe Acrobat UI Layout State
    pub show_all_tools: bool,
    pub active_subnav: String,
    pub show_thumbnail_rail: bool,
    pub show_floating_dock: bool,
    pub left_nav_tab: LeftNavTab,
    pub dark_mode_reading: bool,
    pub active_modal: AppModal,

    // Security & Password State
    pub protect_password: String,
    pub protect_owner_password: String,
    pub protect_permissions: Permissions,
    pub pending_open_path: Option<PathBuf>,
    pub password_input: String,
    pub password_error: Option<String>,

    // Unsaved Changes & Modals State
    pub pending_action: Option<PendingAction>,
    pub pending_note_pos: Option<(usize, f32, f32)>,
    pub pending_note_text: String,
    pub goto_page_input: String,
    pub watermark_modal_open: bool,

    // Interactive Text Selection & Hyperlinks
    /// Per-page ordered text units (one per character, or one per word for OCR)
    pub page_segments_cache: HashMap<usize, Arc<Vec<PageTextSegmentModel>>>,
    pub page_links_cache: HashMap<usize, Vec<PageLinkModel>>,
    /// Selection anchor: (orig_page, caret index) where the drag started
    pub selection_anchor: Option<(usize, usize)>,
    pub selected_text: String,
    pub selected_rects: Vec<(usize, SearchHighlightRect)>,
    pub ocr_attempted_pages: HashSet<usize>,

    // Tool Suite & Automation Pipeline
    pub stirling_suite: crate::stirling_ui::StirlingSuiteState,

    // Global Command Palette (Ctrl+K)
    pub show_command_palette: bool,
    pub command_palette_query: String,
    pub focus_command_palette: bool,
}

fn bind_pdfium_library() -> Option<Pdfium> {
    // 1. Check next to the executable (crucial when user double-clicks a PDF in Explorer)
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let candidate = exe_dir.join("pdfium.dll");
            if let Ok(b) = Pdfium::bind_to_library(&candidate) {
                return Some(Pdfium::new(b));
            }
            if let Ok(b) =
                Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(exe_dir))
            {
                return Some(Pdfium::new(b));
            }
        }
    }
    // 2. Fallback to current working directory or system PATH
    let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./"))
        .or_else(|_| Pdfium::bind_to_library("pdfium.dll"))
        .or_else(|_| Pdfium::bind_to_system_library());
    bindings.map(Pdfium::new).ok()
}

impl Default for RustPdfApp {
    fn default() -> Self {
        let pdfium = bind_pdfium_library();
        let config = AppConfig::load();
        let dark_reading = config.dark_reading;
        let continuous = config.continuous_scroll;
        let default_zoom = config.default_zoom.clamp(0.25, 4.0);

        Self {
            config,
            loaded_doc: None,
            current_page: 1,
            zoom: default_zoom,
            view_mode: if continuous {
                ViewMode::Continuous
            } else {
                ViewMode::SinglePage
            },
            active_tool: AnnotationTool::None,
            active_color: Color32::from_rgba_unmultiplied(255, 235, 59, 128),
            stroke_width: 3.0,
            annotations: Vec::new(),
            redo_stack: Vec::new(),
            is_drawing: false,
            status_message: if pdfium.is_some() {
                "Siap. Engine PDFium native aktif (100% Offline, Tanpa API Eksternal).".to_string()
            } else {
                "Siap. Buka dokumen atau tarik file PDF ke jendela ini.".to_string()
            },
            merge_file_list: Vec::new(),
            split_start_page: 1,
            split_end_page: 1,
            current_page_text: String::new(),
            cached_page_num: 0,
            img_to_pdf_list: Vec::new(),
            watermark_text: "RAHASIA / CONFIDENTIAL".to_string(),
            organizer_page_order: Vec::new(),
            organizer_rotations: HashMap::new(),
            show_search_bar: false,
            search_query: String::new(),
            search_results: Vec::new(),
            current_search_idx: 0,
            page_text_cache: HashMap::new(),
            focus_search_input: false,
            frames_since_trim: 0,
            pdfium,
            page_textures: HashMap::new(),
            thumb_textures: HashMap::new(),
            continuous_scroll: continuous,
            scroll_to_page: None,
            last_viewport_size: Vec2::new(900.0, 700.0),
            show_all_tools: true,
            active_subnav: "All tools".to_string(),
            show_thumbnail_rail: false,
            show_floating_dock: false,
            left_nav_tab: LeftNavTab::Thumbnails,
            dark_mode_reading: dark_reading,
            active_modal: AppModal::None,
            protect_password: String::new(),
            protect_owner_password: String::new(),
            protect_permissions: Permissions::default(),
            pending_open_path: None,
            password_input: String::new(),
            password_error: None,
            pending_action: None,
            pending_note_pos: None,
            pending_note_text: String::new(),
            goto_page_input: String::new(),
            watermark_modal_open: false,
            page_segments_cache: HashMap::new(),
            page_links_cache: HashMap::new(),
            selection_anchor: None,
            selected_text: String::new(),
            selected_rects: Vec::new(),
            ocr_attempted_pages: HashSet::new(),
            stirling_suite: crate::stirling_ui::StirlingSuiteState::default(),
            show_command_palette: false,
            command_palette_query: String::new(),
            focus_command_palette: false,
        }
    }
}

#[cfg(windows)]
pub fn trim_process_working_set() {
    extern "system" {
        fn SetProcessWorkingSetSize(h: isize, min: usize, max: usize) -> i32;
        fn GetCurrentProcess() -> isize;
    }
    unsafe {
        let h = GetCurrentProcess();
        SetProcessWorkingSetSize(h, usize::MAX, usize::MAX);
    }
}

#[cfg(not(windows))]
pub fn trim_process_working_set() {}

impl RustPdfApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Load native Windows UI & Symbol fonts so typography is crisp and symbols never render as '□'
        #[cfg(windows)]
        {
            let mut fonts = egui::FontDefinitions::default();
            if let Ok(segoe_bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
                fonts
                    .font_data
                    .insert("segoe_ui".to_owned(), egui::FontData::from_owned(segoe_bytes));
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .insert(0, "segoe_ui".to_owned());
            }
            if let Ok(sym_bytes) = std::fs::read("C:\\Windows\\Fonts\\seguisym.ttf") {
                fonts
                    .font_data
                    .insert("segoe_sym".to_owned(), egui::FontData::from_owned(sym_bytes));
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .push("segoe_sym".to_owned());
                fonts
                    .families
                    .entry(egui::FontFamily::Monospace)
                    .or_default()
                    .push("segoe_sym".to_owned());
            }
            cc.egui_ctx.set_fonts(fonts);
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(sym_bytes) = std::fs::read("/System/Library/Fonts/Apple Symbols.ttf") {
                let mut fonts = egui::FontDefinitions::default();
                fonts
                    .font_data
                    .insert("apple_symbols".to_owned(), egui::FontData::from_owned(sym_bytes));
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .push("apple_symbols".to_owned());
                fonts
                    .families
                    .entry(egui::FontFamily::Monospace)
                    .or_default()
                    .push("apple_symbols".to_owned());
                cc.egui_ctx.set_fonts(fonts);
            }
        }
        #[cfg(all(not(windows), not(target_os = "macos")))]
        let _ = cc;
        Self::default()
    }

    /// Returns true if the user has unsaved annotations, page rotations, or page
    /// order changes in the active document.
    pub fn has_unsaved_changes(&self) -> bool {
        let Some(doc) = &self.loaded_doc else {
            return false;
        };
        if !self.annotations.is_empty() {
            return true;
        }
        if self.organizer_rotations.values().any(|&r| r % 360 != 0) {
            return true;
        }
        let default_order: Vec<usize> = (1..=doc.get_page_count()).collect();
        !self.organizer_page_order.is_empty() && self.organizer_page_order != default_order
    }

    /// Maps the 1-based display page index (after any reordering/deletion) to the
    /// 1-based original page number in the underlying PDF.
    pub fn display_to_orig_page(&self, display_idx: usize) -> usize {
        if self.organizer_page_order.is_empty() {
            display_idx
        } else {
            self.organizer_page_order
                .get(display_idx.saturating_sub(1))
                .copied()
                .unwrap_or(display_idx)
        }
    }

    pub fn active_page_count(&self) -> usize {
        if !self.organizer_page_order.is_empty() {
            self.organizer_page_order.len()
        } else {
            self.loaded_doc
                .as_ref()
                .map(|d| d.get_page_count())
                .unwrap_or(0)
        }
    }

    pub fn request_open_file(&mut self, path: PathBuf) {
        if self.has_unsaved_changes() {
            self.pending_action = Some(PendingAction::OpenFile(path));
            self.active_modal = AppModal::UnsavedChanges;
        } else {
            self.open_file(path);
        }
    }

    pub fn request_close_document(&mut self) {
        if self.has_unsaved_changes() {
            self.pending_action = Some(PendingAction::CloseDocument);
            self.active_modal = AppModal::UnsavedChanges;
        } else {
            self.loaded_doc = None;
            self.annotations.clear();
            self.organizer_page_order.clear();
            self.organizer_rotations.clear();
            self.status_message = "Dokumen ditutup.".to_string();
        }
    }

    pub fn open_file(&mut self, path: PathBuf) {
        self.open_file_with_password(path, None);
    }

    pub fn open_file_with_password(&mut self, path: PathBuf, password: Option<&str>) {
        match LoadedDocument::open_with_password(&path, password, self.pdfium.as_ref()) {
            Ok(doc) => {
                let count = doc.get_page_count().max(1);
                self.split_start_page = 1;
                self.split_end_page = count;
                let enc_badge = if doc.is_encrypted { " 🔒" } else { "" };
                self.status_message = format!(
                    "Membuka: {}{} ({} Halaman, {:.2} MB)",
                    path.file_name().unwrap_or_default().to_string_lossy(),
                    enc_badge,
                    count,
                    doc.metadata.file_size_bytes as f64 / (1024.0 * 1024.0)
                );
                self.current_page = 1;
                self.current_page_text = doc.get_page_text(1);
                self.cached_page_num = 1;
                self.organizer_page_order = (1..=count).collect();
                self.organizer_rotations.clear();
                self.page_textures.clear();
                self.thumb_textures.clear();
                self.annotations.clear();
                self.redo_stack.clear();
                self.show_search_bar = false;
                self.search_query.clear();
                self.search_results.clear();
                self.current_search_idx = 0;
                self.focus_search_input = false;
                self.page_text_cache.clear();
                self.scroll_to_page = Some(1);
                self.page_segments_cache.clear();
                self.page_links_cache.clear();
                self.selection_anchor = None;
                self.selected_text.clear();
                self.selected_rects.clear();
                self.ocr_attempted_pages.clear();
                self.pending_open_path = None;
                self.password_input.clear();
                self.password_error = None;
                if !doc.outline.is_empty() {
                    self.left_nav_tab = LeftNavTab::Bookmarks;
                }
                self.loaded_doc = Some(doc);
                if matches!(self.view_mode, ViewMode::PageOrganizerGrid | ViewMode::ToolSuite) {
                    self.view_mode = if self.continuous_scroll {
                        ViewMode::Continuous
                    } else {
                        ViewMode::SinglePage
                    };
                }
                self.config.push_recent(&path);
                trim_process_working_set();
            }
            Err(OpenDocError::PasswordRequired) => {
                self.pending_open_path = Some(path);
                self.password_input.clear();
                self.password_error = None;
                self.active_modal = AppModal::Password;
                self.status_message =
                    "Dokumen ini dilindungi kata sandi. Masukkan kata sandi untuk membuka."
                        .to_string();
            }
            Err(OpenDocError::InvalidPassword) => {
                self.pending_open_path = Some(path);
                self.password_error =
                    Some("Kata sandi salah. Silakan coba kembali.".to_string());
                self.active_modal = AppModal::Password;
            }
            Err(OpenDocError::Other(e)) => {
                self.status_message = format!("Gagal membuka PDF: {}", e);
            }
        }
    }

    /// Saves all in-place changes (annotations, redactions, page rotations, and
    /// page order) directly to the currently open file (Ctrl+S).
    pub fn save_current_document(&mut self) -> bool {
        let Some(doc) = &self.loaded_doc else {
            return false;
        };
        let path = doc.path.clone();
        self.save_document_to_path(path)
    }

    /// Prompts for a destination file and saves the edited document (Ctrl+Shift+S).
    pub fn save_current_document_as(&mut self) -> bool {
        let Some(doc) = &self.loaded_doc else {
            return false;
        };
        let default_name = doc
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "dokumen.pdf".to_string());
        if let Some(save_path) = rfd::FileDialog::new()
            .add_filter("PDF Document", &["pdf"])
            .set_file_name(&default_name)
            .save_file()
        {
            self.save_document_to_path(save_path)
        } else {
            false
        }
    }

    pub fn save_document_to_path(&mut self, target_path: PathBuf) -> bool {
        let Some(doc) = &self.loaded_doc else {
            return false;
        };
        let source_path = doc.path.clone();
        let open_pw = doc.open_password.clone();
        let preserve_enc = open_pw
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|pw| (pw, pw, Permissions::default()));

        let saved_page = self.current_page;
        match editor::save_edited_document(
            &source_path,
            open_pw.as_deref(),
            &self.organizer_page_order,
            &self.organizer_rotations,
            &self.annotations,
            preserve_enc,
            self.pdfium.as_ref(),
            &target_path,
        ) {
            Ok(()) => {
                self.open_file_with_password(target_path.clone(), open_pw.as_deref());
                let max_p = self.active_page_count().max(1);
                self.current_page = saved_page.min(max_p);
                self.scroll_to_page = Some(self.current_page);
                self.status_message = format!(
                    "✓ Perubahan berhasil disimpan ke {}",
                    target_path.file_name().unwrap_or_default().to_string_lossy()
                );
                true
            }
            Err(e) => {
                self.status_message = format!("Gagal menyimpan dokumen: {}", e);
                false
            }
        }
    }

    pub fn execute_pending_action(&mut self) {
        if let Some(action) = self.pending_action.take() {
            match action {
                PendingAction::CloseDocument => {
                    self.annotations.clear();
                    self.organizer_page_order.clear();
                    self.organizer_rotations.clear();
                    self.loaded_doc = None;
                    self.status_message = "Dokumen ditutup.".to_string();
                }
                PendingAction::OpenFile(path) => {
                    self.annotations.clear();
                    self.organizer_page_order.clear();
                    self.organizer_rotations.clear();
                    self.open_file(path);
                }
                PendingAction::ExitApp => {
                    std::process::exit(0);
                }
            }
        }
    }

    /// Rotates a page in-place without writing temporary files to disk.
    pub fn rotate_page_in_place(&mut self, display_page: usize, delta_deg: i32) {
        let orig_p = self.display_to_orig_page(display_page);
        let entry = self.organizer_rotations.entry(orig_p).or_insert(0);
        *entry = (*entry + delta_deg).rem_euclid(360);
        self.status_message = format!(
            "Halaman {} diputar ({}°). Tekan Ctrl+S untuk menyimpan permanen.",
            display_page, *entry
        );
    }

    pub fn trigger_print(&mut self) {
        let Some(doc) = &self.loaded_doc else {
            self.status_message = "Buka dokumen PDF terlebih dahulu untuk mencetak.".to_string();
            return;
        };
        let Some(pdfium) = &self.pdfium else {
            self.status_message = "Engine PDFium diperlukan untuk mencetak dokumen.".to_string();
            return;
        };
        match printing::print_pdf_document(
            pdfium,
            &doc.path,
            doc.open_password.as_deref(),
            &doc.metadata.title,
        ) {
            Ok(pages) => {
                self.status_message =
                    format!("✓ Berhasil mengirim {} halaman ke antrean printer.", pages);
            }
            Err(msg) => {
                self.status_message = msg;
            }
        }
    }
}

fn make_safe_snippet(text: &str, query: &str) -> String {
    let lower_text = text.to_lowercase();
    let lower_q = query.to_lowercase();
    if let Some(byte_idx) = lower_text.find(&lower_q) {
        let before: String = text[..byte_idx]
            .chars()
            .rev()
            .take(20)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let q_chars = query.chars().count();
        let remainder: String = text[byte_idx..].chars().skip(q_chars).take(25).collect();
        let matched: String = text[byte_idx..].chars().take(q_chars).collect();
        format!("...{}{}{}...", before, matched, remainder)
            .replace('\n', " ")
            .trim()
            .to_string()
    } else {
        query.to_string()
    }
}

impl RustPdfApp {
    pub fn perform_search(&mut self) {
        self.search_results.clear();
        self.current_search_idx = 0;
        let query = self.search_query.trim().to_string();
        if query.is_empty() {
            return;
        }

        let mut searched_with_pdfium = false;
        let page_order = self.organizer_page_order.clone();

        if let (Some(pdfium), Some(doc)) = (&self.pdfium, &self.loaded_doc) {
            if let Ok(pdf_doc) = pdfium.load_pdf_from_file(&doc.path, doc.open_password.as_deref())
            {
                searched_with_pdfium = true;
                let total_disp = if page_order.is_empty() {
                    pdf_doc.pages().len() as usize
                } else {
                    page_order.len()
                };

                for disp_p in 1..=total_disp {
                    let orig_p = self.display_to_orig_page(disp_p);
                    if let Ok(page) =
                        pdf_doc.pages().get((orig_p as u16).saturating_sub(1).into())
                    {
                        let page_w = page.width().value.max(1.0);
                        let page_h = page.height().value.max(1.0);
                        if let Ok(text_page) = page.text() {
                            let page_text = text_page.all();
                            let search_opts = PdfSearchOptions::default();
                            if let Ok(search) = text_page.search(&query, &search_opts) {
                                while let Some(segments) = search.find_next() {
                                    let mut rects = Vec::new();
                                    for seg in segments.iter() {
                                        let b = seg.bounds();
                                        let l = if b.left().value.is_finite() {
                                            b.left().value
                                        } else {
                                            0.0
                                        };
                                        let r = if b.right().value.is_finite() {
                                            b.right().value
                                        } else {
                                            0.0
                                        };
                                        let t = if b.top().value.is_finite() {
                                            b.top().value
                                        } else {
                                            0.0
                                        };
                                        let bot = if b.bottom().value.is_finite() {
                                            b.bottom().value
                                        } else {
                                            0.0
                                        };

                                        rects.push(SearchHighlightRect {
                                            norm_left: (l / page_w).clamp(0.0, 1.0),
                                            norm_top: (1.0 - (t / page_h)).clamp(0.0, 1.0),
                                            norm_right: (r / page_w).clamp(0.0, 1.0),
                                            norm_bottom: (1.0 - (bot / page_h)).clamp(0.0, 1.0),
                                        });
                                    }

                                    let snippet = make_safe_snippet(&page_text, &query);
                                    self.search_results.push(SearchMatch {
                                        page: disp_p,
                                        snippet,
                                        rects,
                                    });

                                    if self.search_results.len() >= 300 {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    if self.search_results.len() >= 300 {
                        break;
                    }
                }
            }
        }

        if !searched_with_pdfium {
            if let Some(doc) = &self.loaded_doc {
                let total = self.active_page_count();
                let lower_query = query.to_lowercase();
                for disp_p in 1..=total {
                    let orig_p = self.display_to_orig_page(disp_p);
                    let text = self
                        .page_text_cache
                        .entry(orig_p)
                        .or_insert_with(|| doc.get_page_text(orig_p))
                        .clone();
                    let lower_text = text.to_lowercase();

                    let mut start_idx = 0;
                    while let Some(found_idx) = lower_text[start_idx..].find(&lower_query) {
                        let snippet = make_safe_snippet(&text, &query);
                        self.search_results.push(SearchMatch {
                            page: disp_p,
                            snippet,
                            rects: Vec::new(),
                        });
                        start_idx += found_idx + lower_query.len().max(1);
                        if start_idx >= lower_text.len() || self.search_results.len() >= 200 {
                            break;
                        }
                    }
                }
            }
        }

        if !self.search_results.is_empty() {
            let next_idx = self
                .search_results
                .iter()
                .position(|m| m.page >= self.current_page)
                .unwrap_or(0);
            self.current_search_idx = next_idx;
            let target_page = self.search_results[next_idx].page;
            self.current_page = target_page;
            self.scroll_to_page = Some(target_page);
        }
    }

    pub fn search_next(&mut self) {
        if self.search_results.is_empty() {
            return;
        }
        self.current_search_idx = (self.current_search_idx + 1) % self.search_results.len();
        let target_page = self.search_results[self.current_search_idx].page;
        self.current_page = target_page;
        self.scroll_to_page = Some(target_page);
    }

    pub fn search_prev(&mut self) {
        if self.search_results.is_empty() {
            return;
        }
        self.current_search_idx = if self.current_search_idx == 0 {
            self.search_results.len() - 1
        } else {
            self.current_search_idx - 1
        };
        let target_page = self.search_results[self.current_search_idx].page;
        self.current_page = target_page;
        self.scroll_to_page = Some(target_page);
    }

    pub fn undo_annotation(&mut self) {
        if let Some(ann) = self.annotations.pop() {
            self.redo_stack.push(ann);
            self.status_message = "Anotasi terakhir dibatalkan (Undo).".to_string();
        }
    }

    pub fn redo_annotation(&mut self) {
        if let Some(ann) = self.redo_stack.pop() {
            self.annotations.push(ann);
            self.status_message = "Anotasi dikembalikan (Redo).".to_string();
        }
    }

    fn rotation_enum(deg: i32) -> PdfPageRenderRotation {
        match deg.rem_euclid(360) {
            90 => PdfPageRenderRotation::Degrees90,
            180 => PdfPageRenderRotation::Degrees180,
            270 => PdfPageRenderRotation::Degrees270,
            _ => PdfPageRenderRotation::None,
        }
    }

    pub fn get_or_render_texture(
        &mut self,
        ctx: &egui::Context,
        orig_page_num: usize,
    ) -> Option<egui::TextureHandle> {
        let extra_rot = self
            .organizer_rotations
            .get(&orig_page_num)
            .copied()
            .unwrap_or(0)
            .rem_euclid(360);
        let dark = self.dark_mode_reading;
        let cache_key = (orig_page_num, extra_rot, dark);

        if let Some(texture) = self.page_textures.get(&cache_key) {
            return Some(texture.clone());
        }

        if let (Some(pdfium), Some(doc)) = (&self.pdfium, &self.loaded_doc) {
            if let Ok(pdf_doc) = pdfium.load_pdf_from_file(&doc.path, doc.open_password.as_deref())
            {
                if let Some(page_idx) = orig_page_num.checked_sub(1) {
                    if let Ok(page) = pdf_doc.pages().get((page_idx as u16).into()) {
                        // Lean & crisp dynamic width: scales with zoom & viewport without over-allocating RAM
                        let target_w = ((self.last_viewport_size.x * self.zoom * 1.15) as i32).clamp(750, 1100);

                        let render_config = PdfRenderConfig::new()
                            .set_target_width(target_w)
                            .render_form_data(true)
                            .render_annotations(true)
                            .rotate(Self::rotation_enum(extra_rot), true);

                        if let Ok(bitmap) = page.render_with_config(&render_config) {
                            if let Ok(dyn_img) = bitmap.as_image() {
                                let mut rgba = dyn_img.into_rgba8();
                                if dark {
                                    // Smart night-mode reading filter: invert luminance into soft dark #181a1b
                                    for px in rgba.pixels_mut() {
                                        px[0] = (255u8.saturating_sub(px[0])).max(24);
                                        px[1] = (255u8.saturating_sub(px[1])).max(26);
                                        px[2] = (255u8.saturating_sub(px[2])).max(28);
                                    }
                                }
                                let size = [rgba.width() as usize, rgba.height() as usize];
                                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                                    size,
                                    rgba.as_flat_samples().samples,
                                );
                                let texture = ctx.load_texture(
                                    format!("pdf_page_{}_{}_{}", orig_page_num, extra_rot, dark),
                                    color_img,
                                    egui::TextureOptions::LINEAR,
                                );
                                // Aggressive RAM optimization: Keep only active page + 1 prev + 2 next (max 4 textures)
                                if self.page_textures.len() >= 4 {
                                    if let Some(&furthest_key) = self
                                        .page_textures
                                        .keys()
                                        .max_by_key(|&&(p, _, _)| {
                                            (p as isize - orig_page_num as isize).abs()
                                        })
                                    {
                                        self.page_textures.remove(&furthest_key);
                                    }
                                }
                                self.page_textures.insert(cache_key, texture.clone());
                                return Some(texture);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    pub fn get_or_render_thumbnail(
        &mut self,
        ctx: &egui::Context,
        orig_page_num: usize,
    ) -> Option<egui::TextureHandle> {
        let extra_rot = self
            .organizer_rotations
            .get(&orig_page_num)
            .copied()
            .unwrap_or(0)
            .rem_euclid(360);
        let key = (orig_page_num, extra_rot);
        if let Some(tex) = self.thumb_textures.get(&key) {
            return Some(tex.clone());
        }

        if let (Some(pdfium), Some(doc)) = (&self.pdfium, &self.loaded_doc) {
            if let Ok(pdf_doc) = pdfium.load_pdf_from_file(&doc.path, doc.open_password.as_deref())
            {
                if let Some(page_idx) = orig_page_num.checked_sub(1) {
                    if let Ok(page) = pdf_doc.pages().get((page_idx as u16).into()) {
                        // Lean thumbnail width: 120px is crisp for rail previews and takes <85 KB per thumb
                        let config = PdfRenderConfig::new()
                            .set_target_width(120)
                            .render_form_data(true)
                            .render_annotations(true)
                            .rotate(Self::rotation_enum(extra_rot), true);
                        if let Ok(bitmap) = page.render_with_config(&config) {
                            if let Ok(dyn_img) = bitmap.as_image() {
                                let rgba = dyn_img.into_rgba8();
                                let size = [rgba.width() as usize, rgba.height() as usize];
                                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                                    size,
                                    rgba.as_flat_samples().samples,
                                );
                                let tex = ctx.load_texture(
                                    format!("pdf_thumb_{}_{}", orig_page_num, extra_rot),
                                    color_img,
                                    egui::TextureOptions::LINEAR,
                                );
                                // Cap thumbnail cache to 16 visible entries
                                if self.thumb_textures.len() >= 16 {
                                    if let Some(&k) = self
                                        .thumb_textures
                                        .keys()
                                        .max_by_key(|&(p, _)| (*p as isize - self.current_page as isize).abs())
                                    {
                                        self.thumb_textures.remove(&k);
                                    }
                                }
                                self.thumb_textures.insert(key, tex.clone());
                                return Some(tex);
                            }
                        }
                    }
                }
            }
        }
        None
    }
}

#[derive(Debug, serde::Deserialize)]
struct OcrOutput {
    width: f32,
    height: f32,
    lines: Vec<OcrLineOutput>,
}

#[derive(Debug, serde::Deserialize)]
struct OcrLineOutput {
    #[allow(dead_code)]
    text: String,
    words: Vec<OcrWordOutput>,
}

#[derive(Debug, serde::Deserialize)]
struct OcrWordOutput {
    text: String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl RustPdfApp {
    pub fn run_ocr_for_page(
        &mut self,
        orig_page_num: usize,
    ) -> Option<(Vec<PageTextSegmentModel>, Vec<PageLinkModel>)> {
        let doc = self.loaded_doc.as_ref()?;
        let pdfium = self.pdfium.as_ref()?;
        let pdf_doc = pdfium
            .load_pdf_from_file(&doc.path, doc.open_password.as_deref())
            .ok()?;
        let page_idx = orig_page_num.checked_sub(1)?;
        let page = pdf_doc.pages().get((page_idx as u16).into()).ok()?;

        let render_config = PdfRenderConfig::new().set_target_width(1600);
        let bitmap = page.render_with_config(&render_config).ok()?;
        let dyn_img = bitmap.as_image().ok()?;

        let temp_dir = std::env::temp_dir();
        let temp_img_path = temp_dir.join(format!(
            "rustpdf_ocr_p{}_{}.png",
            orig_page_num,
            std::process::id()
        ));
        if dyn_img.save(&temp_img_path).is_err() {
            return None;
        }

        let stdout_str = run_platform_ocr_json(&temp_img_path);
        let _ = std::fs::remove_file(&temp_img_path);
        let stdout_str = stdout_str?;
        let clean_json: String = stdout_str
            .chars()
            .map(|c| {
                if c.is_control() && c != '\n' && c != '\r' && c != '\t' {
                    ' '
                } else {
                    c
                }
            })
            .collect();

        let parsed: OcrOutput = serde_json::from_str(&clean_json).ok()?;
        if parsed.width <= 0.0 || parsed.height <= 0.0 {
            return None;
        }

        let mut segments = Vec::new();
        let mut links = Vec::new();

        for line in &parsed.lines {
            for w in &line.words {
                let norm_left = (w.x / parsed.width).clamp(0.0, 1.0);
                let norm_right = ((w.x + w.w) / parsed.width).clamp(0.0, 1.0);
                let norm_top = (w.y / parsed.height).clamp(0.0, 1.0);
                let norm_bottom = ((w.y + w.h) / parsed.height).clamp(0.0, 1.0);

                let rect = SearchHighlightRect {
                    norm_left,
                    norm_top,
                    norm_right,
                    norm_bottom,
                };

                segments.push(PageTextSegmentModel {
                    norm_rect: rect.clone(),
                    // Trailing space keeps OCR words separated in copied text
                    text: format!("{} ", w.text),
                });

                let clean_text = w.text.trim_matches(|c: char| {
                    !c.is_alphanumeric() && c != '@' && c != '.' && c != '/' && c != ':' && c != '-'
                });
                if clean_text.contains('@') && clean_text.contains('.') {
                    links.push(PageLinkModel {
                        norm_rect: rect,
                        target_url: Some(format!("mailto:{}", clean_text)),
                        target_page: None,
                        tooltip: format!("✉ Kirim email ke: {}", clean_text),
                    });
                } else if clean_text.starts_with("http://")
                    || clean_text.starts_with("https://")
                    || clean_text.starts_with("www.")
                {
                    let url = if clean_text.starts_with("www.") {
                        format!("https://{}", clean_text)
                    } else {
                        clean_text.to_string()
                    };
                    links.push(PageLinkModel {
                        norm_rect: rect,
                        target_url: Some(url.clone()),
                        target_page: None,
                        tooltip: format!("↗ Buka tautan: {}", url),
                    });
                }
            }
        }

        Some((segments, links))
    }

    pub fn ensure_page_data_loaded(&mut self, orig_page_num: usize) {
        if self.page_segments_cache.contains_key(&orig_page_num)
            && self.page_links_cache.contains_key(&orig_page_num)
        {
            return;
        }

        let mut segments = Vec::new();
        let mut links = Vec::new();

        if let (Some(pdfium), Some(doc)) = (&self.pdfium, &self.loaded_doc) {
            if let Ok(pdf_doc) = pdfium.load_pdf_from_file(&doc.path, doc.open_password.as_deref())
            {
                if let Some(p_idx) = orig_page_num.checked_sub(1) {
                    if let Ok(page) = pdf_doc.pages().get((p_idx as u16).into()) {
                        let page_w = page.width().value.max(1.0);
                        let page_h = page.height().value.max(1.0);

                        for link in page.links().iter() {
                            if let Ok(rect) = link.rect() {
                                let l = rect.left().value.min(rect.right().value);
                                let r = rect.left().value.max(rect.right().value);
                                let bot = rect.bottom().value.min(rect.top().value);
                                let t = rect.bottom().value.max(rect.top().value);

                                if l.is_finite() && r.is_finite() && t.is_finite() && bot.is_finite()
                                {
                                    let norm_left = (l / page_w).clamp(0.0, 1.0);
                                    let norm_right = (r / page_w).clamp(0.0, 1.0);
                                    let norm_top = (1.0 - (t / page_h)).clamp(0.0, 1.0);
                                    let norm_bottom = (1.0 - (bot / page_h)).clamp(0.0, 1.0);

                                    let mut target_url = None;
                                    let mut target_page = None;
                                    let mut tooltip = String::new();

                                    if let Some(action) = link.action() {
                                        if let Some(uri_action) = action.as_uri_action() {
                                            if let Ok(uri) = uri_action.uri() {
                                                tooltip = format!("↗ Buka tautan: {}", uri);
                                                target_url = Some(uri);
                                            }
                                        }
                                    }

                                    if target_url.is_none() {
                                        if let Some(dest) = link.destination() {
                                            if let Ok(target_idx) = dest.page_index() {
                                                let p = target_idx as usize + 1;
                                                tooltip = format!("📄 Lompat ke Halaman {}", p);
                                                target_page = Some(p);
                                            }
                                        }
                                    }

                                    if target_url.is_some() || target_page.is_some() {
                                        links.push(PageLinkModel {
                                            norm_rect: SearchHighlightRect {
                                                norm_left,
                                                norm_top,
                                                norm_right,
                                                norm_bottom,
                                            },
                                            target_url,
                                            target_page,
                                            tooltip,
                                        });
                                    }
                                }
                            }
                        }

                        if let Ok(text_page) = page.text() {
                            // Character-level text units (content order) for precise
                            // Acrobat-style selection.
                            segments = selection::extract_char_units(&text_page, page_w, page_h);

                            for seg in text_page.segments().iter() {
                                let b = seg.bounds();
                                let l = if b.left().value.is_finite() {
                                    b.left().value
                                } else {
                                    0.0
                                };
                                let r = if b.right().value.is_finite() {
                                    b.right().value
                                } else {
                                    0.0
                                };
                                let t = if b.top().value.is_finite() {
                                    b.top().value
                                } else {
                                    0.0
                                };
                                let bot = if b.bottom().value.is_finite() {
                                    b.bottom().value
                                } else {
                                    0.0
                                };

                                let norm_left = (l / page_w).clamp(0.0, 1.0);
                                let norm_right = (r / page_w).clamp(0.0, 1.0);
                                let norm_top = (1.0 - (t / page_h)).clamp(0.0, 1.0);
                                let norm_bottom = (1.0 - (bot / page_h)).clamp(0.0, 1.0);

                                let text = seg.text();
                                if !text.trim().is_empty() {
                                    for token in text.split_whitespace() {
                                        let clean_tok = token.trim_matches(|c: char| {
                                            !c.is_alphanumeric()
                                                && c != '@'
                                                && c != '.'
                                                && c != '/'
                                                && c != ':'
                                                && c != '-'
                                        });
                                        if clean_tok.contains('@') && clean_tok.contains('.') {
                                            links.push(PageLinkModel {
                                                norm_rect: SearchHighlightRect {
                                                    norm_left,
                                                    norm_top,
                                                    norm_right,
                                                    norm_bottom,
                                                },
                                                target_url: Some(format!("mailto:{}", clean_tok)),
                                                target_page: None,
                                                tooltip: format!("✉ Kirim email ke: {}", clean_tok),
                                            });
                                        } else if clean_tok.starts_with("http://")
                                            || clean_tok.starts_with("https://")
                                            || clean_tok.starts_with("www.")
                                        {
                                            let url = if clean_tok.starts_with("www.") {
                                                format!("https://{}", clean_tok)
                                            } else {
                                                clean_tok.to_string()
                                            };
                                            links.push(PageLinkModel {
                                                norm_rect: SearchHighlightRect {
                                                    norm_left,
                                                    norm_top,
                                                    norm_right,
                                                    norm_bottom,
                                                },
                                                target_url: Some(url.clone()),
                                                target_page: None,
                                                tooltip: format!("↗ Buka tautan: {}", url),
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Evict furthest page segment models to cap text model RAM under 1 MB
        if self.page_segments_cache.len() >= 6 {
            if let Some(&furthest) = self
                .page_segments_cache
                .keys()
                .max_by_key(|&&p| (p as isize - orig_page_num as isize).abs())
            {
                self.page_segments_cache.remove(&furthest);
                self.page_links_cache.remove(&furthest);
            }
        }
        self.page_segments_cache.insert(orig_page_num, Arc::new(segments));
        self.page_links_cache.insert(orig_page_num, links);
    }

    pub fn render_search_popup(&mut self, ctx: &egui::Context) {
        if !self.show_search_bar || self.loaded_doc.is_none() {
            return;
        }

        let screen_rect = ctx.screen_rect();
        let default_pos = Pos2::new(
            (screen_rect.width() - 410.0).max(20.0),
            82.0,
        );

        egui::Area::new(egui::Id::new("floating_search_popup"))
            .order(egui::Order::Foreground)
            .movable(true)
            .default_pos(default_pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgb(32, 32, 32))
                    .rounding(Rounding::same(8.0))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(60, 60, 60)))
                    .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                    .shadow(egui::epaint::Shadow {
                        offset: egui::vec2(0.0, 4.0),
                        blur: 12.0,
                        spread: 1.0,
                        color: Color32::from_rgba_premultiplied(0, 0, 0, 130),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            // Drag handle
                            ui.label(
                                egui::RichText::new("⋮⋮")
                                    .size(13.0)
                                    .color(Color32::from_rgb(140, 140, 140)),
                            )
                            .on_hover_text("Tahan & Geser (Drag) untuk memindahkan kotak pencarian ini");

                            ui.label(
                                egui::RichText::new("🔍")
                                    .size(13.0)
                                    .color(Color32::from_rgb(180, 180, 180)),
                            );

                            // The search text input
                            let search_edit = egui::TextEdit::singleline(&mut self.search_query)
                                .hint_text("Cari kata atau frasa...")
                                .id_source("floating_search_text_input")
                                .desired_width(180.0);
                            let text_resp = ui.add(search_edit);

                            // Immediate keyboard focus & selection on Ctrl+F
                            if self.focus_search_input {
                                text_resp.request_focus();
                                let id = text_resp.id;
                                if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), id) {
                                    let char_count = self.search_query.chars().count();
                                    state.cursor.set_char_range(Some(egui::text_selection::CCursorRange::two(
                                        egui::text::CCursor::new(0),
                                        egui::text::CCursor::new(char_count),
                                    )));
                                    state.store(ui.ctx(), id);
                                }
                                self.focus_search_input = false;
                            }

                            if text_resp.changed() {
                                self.perform_search();
                            }

                            let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let shift_pressed = ui.input(|i| i.modifiers.shift);
                            if (text_resp.has_focus() || text_resp.lost_focus()) && enter_pressed {
                                if shift_pressed {
                                    self.search_prev();
                                } else {
                                    self.search_next();
                                }
                                text_resp.request_focus();
                            }

                            // Match count indicator
                            if !self.search_query.trim().is_empty() {
                                if self.search_results.is_empty() {
                                    ui.label(
                                        egui::RichText::new("0/0")
                                            .size(11.5)
                                            .color(Color32::from_rgb(220, 100, 100)),
                                    )
                                    .on_hover_text("Teks tidak ditemukan dalam dokumen");
                                } else {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{}/{}",
                                            self.current_search_idx + 1,
                                            self.search_results.len()
                                        ))
                                        .size(11.5)
                                        .strong()
                                        .color(Color32::from_rgb(255, 185, 30)),
                                    )
                                    .on_hover_text(format!(
                                        "Hasil {} dari {} kemunculan",
                                        self.current_search_idx + 1,
                                        self.search_results.len()
                                    ));
                                }
                            }

                            // Previous button
                            if ui
                                .small_button("▲")
                                .on_hover_text("Sebelumnya (Shift+Enter / Shift+F3)")
                                .clicked()
                            {
                                self.search_prev();
                            }

                            // Next button
                            if ui
                                .small_button("▼")
                                .on_hover_text("Berikutnya (Enter / F3)")
                                .clicked()
                            {
                                self.search_next();
                            }

                            // Close button
                            if ui
                                .small_button("✕")
                                .on_hover_text("Tutup pencarian (Esc)")
                                .clicked()
                            {
                                self.show_search_bar = false;
                            }
                        });
                    });
            });
    }
}

impl eframe::App for RustPdfApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut do_open = false;
        let mut do_save = false;
        let mut do_save_as = false;
        let mut do_print = false;
        let mut do_search_toggle = false;
        let mut do_search_next = false;
        let mut do_search_prev = false;
        let mut do_goto_page = false;
        let mut do_command_palette = false;
        let mut do_undo = false;
        let mut do_redo = false;
        let mut do_close_search = false;
        let mut do_copy = false;
        let mut zoom_delta: Option<f32> = None;
        let mut zoom_reset = false;
        let mut page_step: i32 = 0;
        let mut jump_first = false;
        let mut jump_last = false;
        let mut dropped_file = None;

        let modal_open = self.active_modal != AppModal::None
            || self.watermark_modal_open
            || self.show_command_palette;
        let wants_kb = ctx.wants_keyboard_input();

        ctx.input(|i| {
            if i.modifiers.command && i.key_pressed(egui::Key::O) {
                do_open = true;
            }
            if i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::S) {
                do_save = true;
            }
            if i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::S) {
                do_save_as = true;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::P) {
                do_print = true;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::F) {
                do_search_toggle = true;
            }
            if i.key_pressed(egui::Key::F3) {
                if i.modifiers.shift {
                    do_search_prev = true;
                } else {
                    do_search_next = true;
                }
            }
            if i.modifiers.command && i.key_pressed(egui::Key::G) {
                do_goto_page = true;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::K) {
                do_command_palette = true;
            }
            if i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z) {
                do_undo = true;
            }
            if (i.modifiers.command && i.key_pressed(egui::Key::Y))
                || (i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Z))
            {
                do_redo = true;
            }
            if i.key_pressed(egui::Key::Escape) {
                do_close_search = true;
            }
            let copy_event = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            if (i.modifiers.command && i.key_pressed(egui::Key::C)) || copy_event {
                do_copy = true;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Num0) {
                zoom_reset = true;
            }
            if i.modifiers.command
                && (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals))
            {
                zoom_delta = Some(0.15);
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Minus) {
                zoom_delta = Some(-0.15);
            }
            if i.modifiers.command && i.smooth_scroll_delta.y.abs() > 0.5 {
                let step = (i.smooth_scroll_delta.y / 250.0).clamp(-0.25, 0.25);
                zoom_delta = Some(step);
            }
            if !modal_open && !wants_kb {
                if i.key_pressed(egui::Key::PageDown) {
                    page_step = 1;
                } else if i.key_pressed(egui::Key::PageUp) {
                    page_step = -1;
                } else if i.key_pressed(egui::Key::Home) {
                    jump_first = true;
                } else if i.key_pressed(egui::Key::End) {
                    jump_last = true;
                }
            }
            if !i.raw.dropped_files.is_empty() {
                dropped_file = i.raw.dropped_files[0].path.clone();
            }
        });

        if do_open {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("PDF Documents", &["pdf"])
                .pick_file()
            {
                self.request_open_file(path);
            }
        }
        if do_save && self.loaded_doc.is_some() {
            self.save_current_document();
        }
        if do_save_as && self.loaded_doc.is_some() {
            self.save_current_document_as();
        }
        if do_print && self.loaded_doc.is_some() {
            self.trigger_print();
        }
        if do_search_toggle && self.loaded_doc.is_some() {
            self.show_search_bar = true;
            if !self.selected_text.trim().is_empty() {
                self.search_query = self.selected_text.trim().to_string();
                self.perform_search();
            }
            self.focus_search_input = true;
        }
        if do_search_next {
            self.search_next();
        }
        if do_search_prev {
            self.search_prev();
        }
        if do_goto_page && self.loaded_doc.is_some() {
            self.goto_page_input = self.current_page.to_string();
            self.active_modal = AppModal::GoToPage;
        }
        if do_command_palette {
            self.show_command_palette = !self.show_command_palette;
            if self.show_command_palette {
                self.command_palette_query.clear();
                self.focus_command_palette = true;
            }
        }
        if do_undo {
            self.undo_annotation();
        }
        if do_redo {
            self.redo_annotation();
        }
        if do_close_search {
            if self.show_command_palette {
                self.show_command_palette = false;
            }
            if self.show_search_bar {
                self.show_search_bar = false;
            }
            self.selected_rects.clear();
            self.selected_text.clear();
            if self.active_tool != AnnotationTool::None {
                self.active_tool = AnnotationTool::None;
            }
        }
        if zoom_reset {
            self.zoom = 1.0;
        }
        if let Some(dz) = zoom_delta {
            self.zoom = (self.zoom + dz).clamp(0.25, 4.0);
        }
        if self.loaded_doc.is_some() {
            let total = self.active_page_count().max(1);
            if jump_first {
                self.current_page = 1;
                self.scroll_to_page = Some(1);
            } else if jump_last {
                self.current_page = total;
                self.scroll_to_page = Some(total);
            } else if page_step != 0 {
                let next = (self.current_page as i32 + page_step).clamp(1, total as i32) as usize;
                self.current_page = next;
                self.scroll_to_page = Some(next);
            }
        }
        if do_copy && !self.selected_text.is_empty() && !wants_kb {
            ctx.output_mut(|o| o.copied_text = self.selected_text.clone());
            let preview = if self.selected_text.chars().count() > 30 {
                format!(
                    "{}...",
                    self.selected_text.chars().take(30).collect::<String>()
                )
            } else {
                self.selected_text.clone()
            };
            self.status_message = format!("✓ Disalin ke clipboard (Ctrl+C): \"{}\"", preview);
        }
        if let Some(path) = dropped_file {
            self.request_open_file(path);
        }

        // Sync page text if page changed
        if self.loaded_doc.is_some() {
            let orig_p = self.display_to_orig_page(self.current_page);
            if orig_p != self.cached_page_num {
                if let Some(doc) = &self.loaded_doc {
                    self.current_page_text = doc.get_page_text(orig_p);
                }
                self.cached_page_num = orig_p;
            }
        }

        // Apply Modern Adobe Acrobat Dark Theme Visuals
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(30, 30, 30);
        visuals.window_fill = Color32::from_rgb(37, 37, 37);
        visuals.extreme_bg_color = Color32::from_rgb(22, 22, 22);
        visuals.faint_bg_color = Color32::from_rgb(44, 44, 44);
        visuals.override_text_color = Some(Color32::from_rgb(235, 235, 235));
        visuals.selection.bg_fill = Color32::from_rgb(13, 110, 253);
        ctx.set_visuals(visuals);

        let is_dirty = self.has_unsaved_changes();

        // TOP BAR 1: Window Header, Document Tabs, Search & Quick Actions
        egui::TopBottomPanel::top("top_header")
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(30, 30, 30))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Hamburger Menu (≡ Menu)
                    ui.menu_button(
                        egui::RichText::new("≡ Menu")
                            .size(13.5)
                            .strong()
                            .color(Color32::WHITE),
                        |ui| {
                            ui.set_min_width(210.0);
                            if ui.button("📂 Buka PDF... (Ctrl+O)").clicked() {
                                ui.close_menu();
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("PDF Documents", &["pdf"])
                                    .pick_file()
                                {
                                    self.request_open_file(path);
                                }
                            }
                            let has_doc = self.loaded_doc.is_some();
                            if ui
                                .add_enabled(
                                    has_doc,
                                    egui::Button::new("💾 Simpan (Ctrl+S)"),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.save_current_document();
                            }
                            if ui
                                .add_enabled(
                                    has_doc,
                                    egui::Button::new("💾 Simpan Sebagai... (Ctrl+Shift+S)"),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.save_current_document_as();
                            }
                            ui.separator();
                            if ui
                                .add_enabled(
                                    has_doc,
                                    egui::Button::new("🖨️ Cetak / Print... (Ctrl+P)"),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.trigger_print();
                            }
                            if ui
                                .add_enabled(
                                    has_doc,
                                    egui::Button::new("🔢 Lompat ke Halaman... (Ctrl+G)"),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.goto_page_input = self.current_page.to_string();
                                self.active_modal = AppModal::GoToPage;
                            }
                            if ui
                                .add_enabled(
                                    has_doc,
                                    egui::Button::new("ℹ️ Properti Dokumen"),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.active_modal = AppModal::DocumentProperties;
                            }
                            ui.separator();
                            if ui
                                .add_enabled(
                                    has_doc,
                                    egui::Button::new("❌ Tutup Dokumen"),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.request_close_document();
                            }
                        },
                    );

                    ui.add_space(6.0);
                    if ui.button("⌂").on_hover_text("Beranda / Dokumen Terakhir").clicked() {
                        self.view_mode = if self.continuous_scroll {
                            ViewMode::Continuous
                        } else {
                            ViewMode::SinglePage
                        };
                    }

                    ui.add_space(6.0);

                    // Document Tab Bar with dirty indicator (•)
                    if let Some(doc) = &self.loaded_doc {
                        let doc_name = doc
                            .path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| doc.metadata.title.clone());
                        let display_name = if doc_name.chars().count() > 26 {
                            format!("{}...", doc_name.chars().take(24).collect::<String>())
                        } else {
                            doc_name
                        };
                        let dirty_mark = if is_dirty { " •" } else { "" };
                        let lock_mark = if doc.is_encrypted { "🔒 " } else { "📑 " };

                        let tab_btn = egui::Button::new(
                            egui::RichText::new(format!(
                                "{}{}{}",
                                lock_mark, display_name, dirty_mark
                            ))
                            .size(12.5)
                            .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(44, 44, 44))
                        .rounding(Rounding::same(4.0));
                        if ui.add(tab_btn).clicked() {
                            self.view_mode = if self.continuous_scroll {
                                ViewMode::Continuous
                            } else {
                                ViewMode::SinglePage
                            };
                        }
                        if ui.small_button("✕").on_hover_text("Tutup Tab").clicked() {
                            self.request_close_document();
                        }
                    } else {
                        ui.label(
                            egui::RichText::new("RustPDF Pro")
                                .size(12.0)
                                .color(Color32::from_rgb(160, 160, 160)),
                        );
                    }

                    if ui
                        .button("+ Create")
                        .on_hover_text("Buat PDF dari Gambar atau Gabung PDF")
                        .clicked()
                    {
                        self.active_modal = AppModal::CreatePdf;
                    }

                    // Right Area: Quick Action icons & Find text search box
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Open file folder / Finder or Explorer highlight (replaces fake Share)
                        #[cfg(target_os = "macos")]
                        let reveal_tooltip = "Tampilkan di Finder";
                        #[cfg(windows)]
                        let reveal_tooltip = "Tampilkan di Windows Explorer";
                        #[cfg(all(not(windows), not(target_os = "macos")))]
                        let reveal_tooltip = "Tampilkan di File Manager";
                        if ui.button("📂").on_hover_text(reveal_tooltip).clicked() {
                            if let Some(doc) = &self.loaded_doc {
                                reveal_in_file_manager(&doc.path);
                            } else if let Some(path) = rfd::FileDialog::new()
                                .add_filter("PDF", &["pdf"])
                                .pick_file()
                            {
                                self.request_open_file(path);
                            }
                        }

                        // Real Print (Ctrl+P)
                        if ui
                            .button("🖨")
                            .on_hover_text("Cetak Dokumen (Ctrl+P)")
                            .clicked()
                        {
                            self.trigger_print();
                        }

                        // Real Save (Ctrl+S) with blue highlight when modified
                        let save_btn = egui::Button::new(
                            egui::RichText::new(if is_dirty { "💾*" } else { "💾" })
                                .color(Color32::WHITE),
                        )
                        .fill(if is_dirty {
                            Color32::from_rgb(13, 110, 253)
                        } else {
                            Color32::from_rgb(44, 44, 44)
                        });
                        if ui
                            .add(save_btn)
                            .on_hover_text("Simpan Perubahan Langsung ke PDF (Ctrl+S)")
                            .clicked()
                        {
                            self.save_current_document();
                        }

                        if ui
                            .button("⟳")
                            .on_hover_text("Redo anotasi (Ctrl+Y)")
                            .clicked()
                        {
                            self.redo_annotation();
                        }
                        if ui
                            .button("⟲")
                            .on_hover_text("Undo anotasi (Ctrl+Z)")
                            .clicked()
                        {
                            self.undo_annotation();
                        }

                        ui.add_space(8.0);

                        let search_label = if self.show_search_bar && !self.search_results.is_empty() {
                            format!("🔍 Cari ({}/{})", self.current_search_idx + 1, self.search_results.len())
                        } else {
                            "🔍 Cari (Ctrl+F)".to_string()
                        };
                        let search_btn = ui.selectable_label(
                            self.show_search_bar,
                            egui::RichText::new(search_label).size(12.0),
                        ).on_hover_text("Buka kotak pencarian teks di dokumen (Ctrl+F)");

                        if search_btn.clicked() {
                            self.show_search_bar = !self.show_search_bar;
                            if self.show_search_bar {
                                self.focus_search_input = true;
                            }
                        }
                    });
                });
            });

        // TOP BAR 2: Sub-Nav Bar (All tools, Read, Edit, Convert, E-Sign)
        egui::TopBottomPanel::top("subnav_bar")
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(25, 25, 25))
                    .inner_margin(egui::Margin::symmetric(12.0, 5.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let tools_btn_text = if self.show_all_tools {
                        egui::RichText::new("☰ All tools")
                            .size(12.5)
                            .strong()
                            .color(Color32::WHITE)
                    } else {
                        egui::RichText::new("☰ All tools")
                            .size(12.5)
                            .color(Color32::from_rgb(215, 215, 215))
                    };
                    let tools_btn = egui::Button::new(tools_btn_text)
                        .fill(if self.show_all_tools {
                            Color32::from_rgb(13, 110, 253)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .rounding(Rounding::same(5.0));
                    if ui.add(tools_btn).clicked() {
                        self.show_all_tools = !self.show_all_tools;
                    }

                    ui.separator();

                    if ui
                        .selectable_label(self.active_subnav == "Read", "Read")
                        .on_hover_text("Mode Baca Bersih")
                        .clicked()
                    {
                        self.active_subnav = "Read".to_string();
                        self.show_all_tools = false;
                        self.active_tool = AnnotationTool::None;
                        self.view_mode = if self.continuous_scroll {
                            ViewMode::Continuous
                        } else {
                            ViewMode::SinglePage
                        };
                    }

                    if ui
                        .selectable_label(self.active_subnav == "Edit", "Edit")
                        .on_hover_text("Mode Edit & Anotasi Langsung")
                        .clicked()
                    {
                        self.active_subnav = "Edit".to_string();
                        if self.active_tool == AnnotationTool::None {
                            self.active_tool = AnnotationTool::Highlight;
                        }
                    }

                    if ui
                        .selectable_label(self.active_subnav == "Organize", "Organize")
                        .on_hover_text("Kelola, Putar, Urutkan & Hapus Halaman")
                        .clicked()
                    {
                        self.active_subnav = "Organize".to_string();
                        self.view_mode = ViewMode::PageOrganizerGrid;
                    }

                    if ui
                        .selectable_label(self.active_subnav == "Convert", "Convert")
                        .on_hover_text("Ekspor ke PNG / TXT")
                        .clicked()
                    {
                        self.active_subnav = "Convert".to_string();
                        self.active_modal = AppModal::ExportPdf;
                    }

                    if ui
                        .selectable_label(self.active_subnav == "E-Sign", "E-Sign")
                        .on_hover_text("Tanda Tangan Tinta Digital")
                        .clicked()
                    {
                        self.active_subnav = "E-Sign".to_string();
                        self.active_tool = AnnotationTool::Pen;
                        self.active_color = Color32::from_rgb(0, 50, 180);
                        self.stroke_width = 2.5;
                    }

                    ui.separator();

                    // --- Clean In-Header Quick Tools (Never obstructs sidebar or document) ---
                    let tool_btn = |ui: &mut egui::Ui, label: &str, tip: &str, active: bool| -> bool {
                        let btn = egui::Button::new(
                            egui::RichText::new(label)
                                .size(12.0)
                                .strong()
                                .color(if active { Color32::WHITE } else { Color32::from_rgb(210, 210, 210) })
                        )
                        .fill(if active { Color32::from_rgb(13, 110, 253) } else { Color32::from_rgb(42, 42, 42) })
                        .rounding(Rounding::same(4.0));
                        ui.add(btn).on_hover_text(tip).clicked()
                    };

                    // 1. Select Pointer
                    if tool_btn(ui, "↖ Kursor", "Mode Pilih & Salin Teks (Esc)", self.active_tool == AnnotationTool::None) {
                        self.active_tool = AnnotationTool::None;
                    }
                    // 2. Highlight
                    if tool_btn(ui, "🖊 Sorot", "Stabilo Sorot Kuning (Highlight)", self.active_tool == AnnotationTool::Highlight) {
                        self.active_tool = AnnotationTool::Highlight;
                        self.active_color = Color32::from_rgba_unmultiplied(255, 235, 59, 135);
                    }
                    // 3. Pen
                    if tool_btn(ui, "✏ Pena", "Pena Tinta Gambar Bebas", self.active_tool == AnnotationTool::Pen && self.active_color != Color32::from_rgb(0, 50, 180)) {
                        self.active_tool = AnnotationTool::Pen;
                    }
                    // 4. Text Note
                    if tool_btn(ui, "[T] Catatan", "Tambah Catatan Teks di Halaman", self.active_tool == AnnotationTool::TextNote) {
                        self.active_tool = AnnotationTool::TextNote;
                    }
                    // 5. Signature
                    if tool_btn(ui, "✍ Tanda Tangan", "Tanda Tangan Tinta Biru", self.active_tool == AnnotationTool::Pen && self.active_color == Color32::from_rgb(0, 50, 180)) {
                        self.active_tool = AnnotationTool::Pen;
                        self.active_color = Color32::from_rgb(0, 50, 180);
                        self.stroke_width = 2.5;
                    }
                    // 6. Redact
                    if tool_btn(ui, "⬛ Sensor", "Sensor Teks Permanen (Redact)", self.active_tool == AnnotationTool::Redact) {
                        self.active_tool = AnnotationTool::Redact;
                    }
                    // 7. Eraser
                    if tool_btn(ui, "⌫ Hapus", "Penghapus Anotasi", self.active_tool == AnnotationTool::Eraser) {
                        self.active_tool = AnnotationTool::Eraser;
                    }

                    // Contextual color dots
                    if matches!(self.active_tool, AnnotationTool::Pen | AnnotationTool::Highlight) {
                        for (name, col) in [
                            ("Kuning", Color32::from_rgba_unmultiplied(255, 235, 59, 135)),
                            ("Biru", Color32::from_rgb(0, 70, 200)),
                            ("Merah", Color32::from_rgb(220, 35, 35)),
                            ("Hijau", Color32::from_rgb(25, 150, 65)),
                            ("Hitam", Color32::from_rgb(20, 20, 20)),
                        ] {
                            let btn = egui::Button::new(" ")
                                .fill(col)
                                .rounding(Rounding::same(8.0));
                            if ui.add_sized([16.0, 16.0], btn).on_hover_text(name).clicked() {
                                self.active_color = col;
                            }
                        }
                    }

                    // Apply Redactions button
                    if self.annotations.iter().any(|a| a.tool == AnnotationTool::Redact) {
                        let apply_btn = egui::Button::new(
                            egui::RichText::new("🔒 Terapkan Sensor & Simpan (Ctrl+S)")
                                .size(11.5)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(194, 24, 91));
                        if ui.add(apply_btn).clicked() {
                            self.save_current_document();
                        }
                    }

                    // Clear uncommitted annotations
                    if !self.annotations.is_empty() {
                        if ui.small_button("🗑 Bersihkan").on_hover_text("Bersihkan semua coretan/anotasi yang belum disimpan").clicked() {
                            self.annotations.clear();
                            self.redo_stack.clear();
                        }
                    }

                    // Optional draggable floating dock toggle
                    ui.separator();
                    let dock_label = if self.show_floating_dock { "📌 Dock (Aktif)" } else { "📌 Dock" };
                    if ui.selectable_label(self.show_floating_dock, dock_label)
                        .on_hover_text("Buka/Tutup Toolbar Melayang yang Bisa Digeser ke Mana Saja")
                        .clicked()
                    {
                        self.show_floating_dock = !self.show_floating_dock;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(
                                "100% Native Desktop Offline | Zero Cloud / Zero Web API",
                            )
                            .size(10.5)
                            .color(Color32::from_rgb(130, 185, 140)),
                        );
                    });
                });
            });

        // LEFT SIDEBAR: "All tools" Drawer Panel (Adobe Acrobat Pro)
        if self.show_all_tools {
            egui::SidePanel::left("all_tools_drawer")
                .resizable(false)
                .exact_width(235.0)
                .frame(
                    egui::Frame::none()
                        .fill(Color32::from_rgb(37, 37, 37))
                        .inner_margin(egui::Margin::same(12.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("All tools")
                                .size(15.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("✕")
                                .on_hover_text("Tutup panel All tools")
                                .clicked()
                            {
                                self.show_all_tools = false;
                            }
                        });
                    });

                    ui.add_space(8.0);

                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 4.0);

                            let tool_item = |ui: &mut egui::Ui,
                                             icon: ToolBadgeIcon,
                                             title: &str,
                                             badge_color: Color32,
                                             active: bool|
                             -> bool {
                                let btn_rect =
                                    ui.allocate_space(Vec2::new(ui.available_width(), 32.0)).1;
                                let resp =
                                    ui.interact(btn_rect, ui.id().with(title), egui::Sense::click());
                                let is_hovered = resp.hovered();

                                if active {
                                    ui.painter().rect_filled(
                                        btn_rect,
                                        Rounding::same(6.0),
                                        Color32::from_rgb(25, 65, 125),
                                    );
                                } else if is_hovered {
                                    ui.painter().rect_filled(
                                        btn_rect,
                                        Rounding::same(6.0),
                                        Color32::from_rgb(52, 52, 52),
                                    );
                                }

                                let icon_rect = Rect::from_min_size(
                                    Pos2::new(btn_rect.min.x + 6.0, btn_rect.center().y - 11.0),
                                    Vec2::new(22.0, 22.0),
                                );
                                ui.painter()
                                    .rect_filled(icon_rect, Rounding::same(4.0), badge_color);
                                draw_tool_badge_icon(ui.painter(), icon_rect, icon);

                                ui.painter().text(
                                    Pos2::new(btn_rect.min.x + 36.0, btn_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    title,
                                    egui::FontId::proportional(13.0),
                                    if is_hovered || active {
                                        Color32::WHITE
                                    } else {
                                        Color32::from_rgb(220, 220, 220)
                                    },
                                );

                                resp.clicked()
                            };

                            // 1. Edit & Annotate PDF (In-place)
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Edit,
                                "Edit & Annotate PDF",
                                Color32::from_rgb(233, 30, 99),
                                self.active_tool == AnnotationTool::Highlight,
                            ) {
                                self.active_tool = AnnotationTool::Highlight;
                                self.status_message =
                                    "Mode Edit aktif: Sorot teks atau tambah catatan, lalu tekan Ctrl+S untuk menyimpan."
                                        .to_string();
                            }
                            // 2. Add Text / Sticky Note (In-place)
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Note,
                                "Add Text Note",
                                Color32::from_rgb(255, 152, 0),
                                self.active_tool == AnnotationTool::TextNote,
                            ) {
                                self.active_tool = AnnotationTool::TextNote;
                                self.status_message =
                                    "Klik di bagian mana saja pada halaman untuk menempelkan catatan teks."
                                        .to_string();
                            }
                            // 3. E-Sign / Draw Signature (In-place)
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Sign,
                                "Fill & Sign",
                                Color32::from_rgb(103, 58, 183),
                                self.active_tool == AnnotationTool::Pen,
                            ) {
                                self.active_tool = AnnotationTool::Pen;
                                self.active_color = Color32::from_rgb(0, 50, 180);
                                self.stroke_width = 2.5;
                                self.status_message =
                                    "Tanda tangan aktif: Goreskan tanda tangan di halaman, lalu tekan Ctrl+S."
                                        .to_string();
                            }
                            // 4. Organize Pages (In-place)
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Organize,
                                "Organize pages",
                                Color32::from_rgb(76, 175, 80),
                                self.view_mode == ViewMode::PageOrganizerGrid,
                            ) {
                                self.view_mode = ViewMode::PageOrganizerGrid;
                            }
                            // 5. Combine files
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Combine,
                                "Combine files",
                                Color32::from_rgb(33, 150, 243),
                                self.active_modal == AppModal::CombineFiles,
                            ) {
                                self.active_modal = AppModal::CombineFiles;
                            }
                            // 6. Export a PDF
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Export,
                                "Export a PDF",
                                Color32::from_rgb(0, 188, 212),
                                self.active_modal == AppModal::ExportPdf,
                            ) {
                                self.active_modal = AppModal::ExportPdf;
                            }
                            // 7. Create a PDF from Images
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Create,
                                "Create a PDF",
                                Color32::from_rgb(255, 87, 34),
                                self.active_modal == AppModal::CreatePdf,
                            ) {
                                self.active_modal = AppModal::CreatePdf;
                            }
                            // 8. Redact a PDF (True permanent redaction)
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Redact,
                                "Redact a PDF",
                                Color32::from_rgb(194, 24, 91),
                                self.active_tool == AnnotationTool::Redact,
                            ) {
                                self.active_tool = AnnotationTool::Redact;
                                self.status_message =
                                    "Mode Sensor Permanen: Tarik kotak di atas teks rahasia, lalu tekan Ctrl+S untuk menghancurkan teks di bawahnya."
                                        .to_string();
                            }
                            // 9. Protect a PDF (Real encryption)
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Protect,
                                "Protect a PDF",
                                Color32::from_rgb(0, 150, 136),
                                self.active_modal == AppModal::ProtectPdf,
                            ) {
                                self.active_modal = AppModal::ProtectPdf;
                            }
                            // 10. Watermark PDF
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Watermark,
                                "Add Watermark",
                                Color32::from_rgb(3, 169, 244),
                                self.watermark_modal_open,
                            ) {
                                self.watermark_modal_open = true;
                            }
                            // 11. Compress a PDF
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Compress,
                                "Compress a PDF",
                                Color32::from_rgb(245, 124, 0),
                                self.active_modal == AppModal::CompressPdf,
                            ) {
                                self.active_modal = AppModal::CompressPdf;
                            }
                            // 12. Scan & OCR (On-demand Windows OCR)
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Ocr,
                                "Scan & OCR Page",
                                Color32::from_rgb(56, 142, 60),
                                false,
                            ) {
                                let orig_p = self.display_to_orig_page(self.current_page);
                                if let Some((segs, lnks)) = self.run_ocr_for_page(orig_p) {
                                    let count = segs.len();
                                    self.page_segments_cache.insert(orig_p, Arc::new(segs));
                                    self.page_links_cache.insert(orig_p, lnks);
                                    self.status_message = format!(
                                        "✓ OCR selesai pada Halaman {}: {} kata berhasil dikenali.",
                                        self.current_page, count
                                    );
                                } else {
                                    self.status_message =
                                        "OCR selesai (tidak ditemukan teks tambahan pada halaman ini)."
                                            .to_string();
                                }
                            }
                            // 13. Document Summary & Word Count
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Stats,
                                "Document Stats",
                                Color32::from_rgb(156, 39, 176),
                                self.active_modal == AppModal::Summary,
                            ) {
                                self.active_modal = AppModal::Summary;
                            }
                            // 14. Full Stirling-Class Native PDF Suite (20+ Tools & Batch Pipeline)
                            if tool_item(
                                ui,
                                ToolBadgeIcon::Suite,
                                "Stirling Suite (20+)",
                                Color32::from_rgb(13, 110, 253),
                                self.view_mode == ViewMode::ToolSuite,
                            ) {
                                self.view_mode = ViewMode::ToolSuite;
                            }
                        });
                });
        }

        // RIGHT RAIL: Vertical Utility Rail & HUD (Adobe Acrobat Pro)
        egui::SidePanel::right("right_rail")
            .resizable(false)
            .exact_width(48.0)
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(30, 30, 30))
                    .inner_margin(egui::Margin::symmetric(4.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    // In-place Rotate CCW (No .rotated.pdf file spam!)
                    if ui
                        .button("⟲")
                        .on_hover_text("Putar Halaman Ini 90° ke Kiri (In-Place)")
                        .clicked()
                        && self.loaded_doc.is_some()
                    {
                        self.rotate_page_in_place(self.current_page, 270);
                    }
                    ui.add_space(4.0);
                    // In-place Rotate CW
                    if ui
                        .button("⟳")
                        .on_hover_text("Putar Halaman Ini 90° ke Kanan (In-Place)")
                        .clicked()
                        && self.loaded_doc.is_some()
                    {
                        self.rotate_page_in_place(self.current_page, 90);
                    }
                    ui.add_space(4.0);
                    // Organize Pages Grid
                    if ui
                        .button("🗂")
                        .on_hover_text("Kelola / Hapus / Urutkan Halaman")
                        .clicked()
                    {
                        self.view_mode = if self.view_mode == ViewMode::PageOrganizerGrid {
                            if self.continuous_scroll {
                                ViewMode::Continuous
                            } else {
                                ViewMode::SinglePage
                            }
                        } else {
                            ViewMode::PageOrganizerGrid
                        };
                    }
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                    // Visual Page Thumbnails Sidebar Toggle
                    let thumb_active =
                        self.show_thumbnail_rail && self.left_nav_tab == LeftNavTab::Thumbnails;
                    if ui
                        .selectable_label(thumb_active, "🖼")
                        .on_hover_text("Panel Thumbnail Halaman")
                        .clicked()
                    {
                        if thumb_active {
                            self.show_thumbnail_rail = false;
                        } else {
                            self.show_thumbnail_rail = true;
                            self.left_nav_tab = LeftNavTab::Thumbnails;
                        }
                    }
                    ui.add_space(4.0);
                    // Bookmarks / Outline Sidebar Toggle
                    let bm_active =
                        self.show_thumbnail_rail && self.left_nav_tab == LeftNavTab::Bookmarks;
                    if ui
                        .selectable_label(bm_active, "🔖")
                        .on_hover_text("Daftar Isi / Bookmarks Dokumen")
                        .clicked()
                    {
                        if bm_active {
                            self.show_thumbnail_rail = false;
                        } else {
                            self.show_thumbnail_rail = true;
                            self.left_nav_tab = LeftNavTab::Bookmarks;
                        }
                    }
                    ui.add_space(4.0);
                    // Document Properties
                    if ui
                        .button("ℹ")
                        .on_hover_text("Properti & Metadata Dokumen")
                        .clicked()
                    {
                        self.active_modal = AppModal::DocumentProperties;
                    }
                    ui.add_space(4.0);
                    // Real Dark Mode Reading Invert
                    let mode_icon = if self.dark_mode_reading { "☀️" } else { "🌓" };
                    if ui
                        .button(mode_icon)
                        .on_hover_text("Mode Baca Malam (Inversi Kertas Gelap)")
                        .clicked()
                    {
                        self.dark_mode_reading = !self.dark_mode_reading;
                        self.config.dark_reading = self.dark_mode_reading;
                        self.config.save();
                    }

                    // Anchor page & zoom HUD to bottom
                    let avail = ui.available_height() - 220.0;
                    if avail > 0.0 {
                        ui.add_space(avail);
                    }

                    if self.loaded_doc.is_some() {
                        let total = self.active_page_count().max(1);
                        if ui
                            .small_button("▲")
                            .on_hover_text("Halaman Sebelumnya (PageUp)")
                            .clicked()
                            && self.current_page > 1
                        {
                            self.current_page -= 1;
                            self.scroll_to_page = Some(self.current_page);
                        }
                        if ui
                            .button(
                                egui::RichText::new(format!("{}", self.current_page))
                                    .size(11.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .on_hover_text("Klik untuk Lompat ke Halaman (Ctrl+G)")
                            .clicked()
                        {
                            self.goto_page_input = self.current_page.to_string();
                            self.active_modal = AppModal::GoToPage;
                        }
                        ui.label(
                            egui::RichText::new(format!("/ {}", total))
                                .size(9.5)
                                .color(Color32::from_rgb(160, 160, 160)),
                        );
                        if ui
                            .small_button("▼")
                            .on_hover_text("Halaman Berikutnya (PageDown)")
                            .clicked()
                            && self.current_page < total
                        {
                            self.current_page += 1;
                            self.scroll_to_page = Some(self.current_page);
                        }

                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(4.0);

                        // Zoom controls: +, %, -, 1:1, Fit Width, Fit Page
                        if rail_icon_button(ui, RailIcon::ZoomIn, "Perbesar Zoom (Ctrl++)") {
                            self.zoom = (self.zoom + 0.15).clamp(0.25, 4.0);
                        }
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", self.zoom * 100.0))
                                .size(9.5)
                                .color(Color32::from_rgb(200, 200, 200)),
                        );
                        if rail_icon_button(ui, RailIcon::ZoomOut, "Perkecil Zoom (Ctrl+-)") {
                            self.zoom = (self.zoom - 0.15).clamp(0.25, 4.0);
                        }
                        if ui
                            .small_button("1:1")
                            .on_hover_text("Reset Zoom 100% (Ctrl+0)")
                            .clicked()
                        {
                            self.zoom = 1.0;
                        }
                        if rail_icon_button(
                            ui,
                            RailIcon::FitWidth,
                            "Paskan Lebar Layar (Fit Width)",
                        ) {
                            let avail_w = (self.last_viewport_size.x - 110.0).max(300.0);
                            self.zoom = (avail_w / 650.0).clamp(0.25, 4.0);
                        }
                        if rail_icon_button(
                            ui,
                            RailIcon::FitPage,
                            "Paskan Satu Halaman Penuh (Fit Page)",
                        ) {
                            let avail_h = (self.last_viewport_size.y - 40.0).max(300.0);
                            let page_h_at_1x = 650.0 / 0.7071;
                            self.zoom = (avail_h / page_h_at_1x).clamp(0.25, 4.0);
                        }
                    }
                });
            });

        // LEFT NAVIGATION PANEL: Real Visual Thumbnails & Bookmarks Tree
        if self.show_thumbnail_rail && self.loaded_doc.is_some() {
            egui::SidePanel::left("thumbnail_panel")
                .resizable(true)
                .default_width(185.0)
                .min_width(145.0)
                .frame(
                    egui::Frame::none()
                        .fill(Color32::from_rgb(32, 32, 32))
                        .inner_margin(egui::Margin::same(8.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(
                                self.left_nav_tab == LeftNavTab::Thumbnails,
                                "🖼 Halaman",
                            )
                            .clicked()
                        {
                            self.left_nav_tab = LeftNavTab::Thumbnails;
                        }
                        if ui
                            .selectable_label(
                                self.left_nav_tab == LeftNavTab::Bookmarks,
                                "🔖 Daftar Isi",
                            )
                            .clicked()
                        {
                            self.left_nav_tab = LeftNavTab::Bookmarks;
                        }
                    });
                    ui.separator();

                    match self.left_nav_tab {
                        LeftNavTab::Thumbnails => {
                            let total = self.active_page_count();
                            let mut jump_to = None;
                            let mut rotate_p = None;
                            let mut delete_idx = None;

                            egui::ScrollArea::vertical().show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    for disp_p in 1..=total {
                                        let orig_p = self.display_to_orig_page(disp_p);
                                        let is_selected = self.current_page == disp_p;
                                        let stroke_col = if is_selected {
                                            Color32::from_rgb(13, 110, 253)
                                        } else {
                                            Color32::from_rgb(75, 75, 75)
                                        };

                                        ui.group(|ui| {
                                            ui.set_width(140.0);
                                            ui.vertical_centered(|ui| {
                                                let (rect, resp) = ui.allocate_exact_size(
                                                    Vec2::new(105.0, 145.0),
                                                    egui::Sense::click(),
                                                );
                                                ui.painter().rect_filled(
                                                    rect,
                                                    Rounding::same(2.0),
                                                    Color32::WHITE,
                                                );

                                                let near = ui
                                                    .clip_rect()
                                                    .expand(350.0)
                                                    .intersects(rect);
                                                if near {
                                                    if let Some(tex) =
                                                        self.get_or_render_thumbnail(ui.ctx(), orig_p)
                                                    {
                                                        ui.painter().image(
                                                            tex.id(),
                                                            rect,
                                                            Rect::from_min_max(
                                                                Pos2::new(0.0, 0.0),
                                                                Pos2::new(1.0, 1.0),
                                                            ),
                                                            Color32::WHITE,
                                                        );
                                                    }
                                                }
                                                ui.painter().rect_stroke(
                                                    rect,
                                                    Rounding::same(2.0),
                                                    Stroke::new(
                                                        if is_selected { 2.5_f32 } else { 1.0_f32 },
                                                        stroke_col,
                                                    ),
                                                );
                                                if resp.clicked() {
                                                    jump_to = Some(disp_p);
                                                }

                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "Hal {}",
                                                            disp_p
                                                        ))
                                                        .size(11.0)
                                                        .strong()
                                                        .color(if is_selected {
                                                            Color32::from_rgb(80, 160, 255)
                                                        } else {
                                                            Color32::LIGHT_GRAY
                                                        }),
                                                    );
                                                    if ui
                                                        .small_button("⟳")
                                                        .on_hover_text("Putar 90°")
                                                        .clicked()
                                                    {
                                                        rotate_p = Some(disp_p);
                                                    }
                                                    if total > 1
                                                        && ui
                                                            .small_button("🗑")
                                                            .on_hover_text("Hapus halaman ini")
                                                            .clicked()
                                                    {
                                                        delete_idx = Some(disp_p - 1);
                                                    }
                                                });
                                            });
                                        });
                                        ui.add_space(6.0);
                                    }
                                });
                            });

                            if let Some(p) = jump_to {
                                self.current_page = p;
                                self.scroll_to_page = Some(p);
                            }
                            if let Some(p) = rotate_p {
                                self.rotate_page_in_place(p, 90);
                            }
                            if let Some(del_i) = delete_idx {
                                if self.organizer_page_order.len() > 1 {
                                    self.organizer_page_order.remove(del_i);
                                    let new_total = self.organizer_page_order.len();
                                    self.current_page = self.current_page.min(new_total);
                                    self.status_message = format!(
                                        "Halaman dihapus. Tekan Ctrl+S untuk menyimpan perubahan."
                                    );
                                }
                            }
                        }
                        LeftNavTab::Bookmarks => {
                            let outline = self
                                .loaded_doc
                                .as_ref()
                                .map(|d| d.outline.clone())
                                .unwrap_or_default();
                            if outline.is_empty() {
                                ui.add_space(12.0);
                                ui.label(
                                    egui::RichText::new(
                                        "Dokumen ini tidak memiliki Daftar Isi (Bookmarks).",
                                    )
                                    .size(11.5)
                                    .color(Color32::GRAY),
                                );
                            } else {
                                egui::ScrollArea::vertical().show(ui, |ui| {
                                    for item in outline {
                                        ui.horizontal(|ui| {
                                            ui.add_space((item.depth as f32) * 10.0);
                                            let label = if let Some(p) = item.page {
                                                format!("• {} (Hal {})", item.title, p)
                                            } else {
                                                format!("• {}", item.title)
                                            };
                                            if ui.selectable_label(false, label).clicked() {
                                                if let Some(p) = item.page {
                                                    let clamped =
                                                        p.clamp(1, self.active_page_count().max(1));
                                                    self.current_page = clamped;
                                                    self.scroll_to_page = Some(clamped);
                                                }
                                            }
                                        });
                                    }
                                });
                            }
                        }
                    }
                });
        }

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(24, 24, 24))
                    .inner_margin(egui::Margin::symmetric(10.0, 3.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&self.status_message)
                            .size(11.0)
                            .color(Color32::from_rgb(190, 190, 190)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mode_lbl = if self.continuous_scroll {
                            "📜 Scroll Berkelanjutan"
                        } else {
                            "📄 Satu Halaman"
                        };
                        if ui
                            .small_button(mode_lbl)
                            .on_hover_text("Klik untuk mengganti mode tampilan halaman")
                            .clicked()
                        {
                            self.continuous_scroll = !self.continuous_scroll;
                            self.config.continuous_scroll = self.continuous_scroll;
                            self.config.save();
                        }
                    });
                });
            });

        // Central Viewport
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::from_rgb(43, 43, 43)))
            .show(ctx, |ui| {
                self.last_viewport_size = ui.available_size();
                match self.view_mode {
                    ViewMode::ToolSuite => self.render_tool_suite(ui),
                    ViewMode::PageOrganizerGrid => self.render_page_organizer(ui),
                    _ => {
                        if self.loaded_doc.is_some() {
                            self.render_pdf_viewer(ui);
                        } else {
                            self.render_welcome_screen(ui);
                        }
                    }
                }
            });

        // Render Active Modal Dialogs & Command Palette (Ctrl+K)
        self.render_app_modals(ctx);
        self.render_command_palette(ctx);
    }
}

impl RustPdfApp {
    fn render_welcome_screen(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail_w = ui.available_width();
                let col_w = (avail_w - 64.0).clamp(420.0, 740.0);
                let side_pad = ((avail_w - col_w) * 0.5).max(16.0);

                ui.add_space(32.0);
                ui.horizontal(|ui| {
                    ui.add_space(side_pad);
                    ui.vertical(|ui| {
                        ui.set_width(col_w);

                        // Centered Hero Header
                        ui.vertical_centered(|ui| {
                            ui.heading(
                                egui::RichText::new("RustPDF Pro — Native PDF Reader & Stirling-Class Suite")
                                    .size(20.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(
                                    "Pembaca, Editor & 20+ Alat PDF Desktop 100% Offline, Instan, dan Hemat RAM (<30 MB)",
                                )
                                .size(12.5)
                                .color(Color32::from_rgb(175, 185, 200)),
                            );
                        });

                        ui.add_space(18.0);

                        // Full-width Clean Dropzone
                        let dropzone_rect = ui.allocate_space(Vec2::new(col_w, 128.0)).1;
                        ui.painter().rect_filled(
                            dropzone_rect,
                            Rounding::same(10.0),
                            Color32::from_rgb(32, 36, 44),
                        );
                        ui.painter().rect_stroke(
                            dropzone_rect,
                            Rounding::same(10.0),
                            Stroke::new(1.8_f32, Color32::from_rgb(70, 135, 235)),
                        );
                        ui.put(
                            dropzone_rect,
                            egui::Label::new(
                                egui::RichText::new(
                                    "Tarik & Lepas (Drag and Drop) berkas PDF ke sini\natau gunakan tombol cepat di bawah untuk membuka, mengedit, atau menjalankan Stirling Suite",
                                )
                                .size(13.0)
                                .color(Color32::from_rgb(215, 225, 240)),
                            )
                            .selectable(false),
                        );

                        ui.add_space(14.0);

                        // Balanced Quick Action Buttons aligned with the column
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            let open_btn = egui::Button::new(
                                egui::RichText::new("Buka PDF... (Ctrl+O)")
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(13, 110, 253))
                            .rounding(Rounding::same(6.0));
                            if ui.add_sized([175.0, 34.0], open_btn).clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("PDF", &["pdf"])
                                    .pick_file()
                                {
                                    self.request_open_file(path);
                                }
                            }

                            let suite_btn = egui::Button::new(
                                egui::RichText::new("Stirling Suite (20+ Alat)")
                                    .size(12.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(35, 115, 85))
                            .rounding(Rounding::same(6.0));
                            if ui.add_sized([185.0, 34.0], suite_btn).clicked() {
                                self.view_mode = ViewMode::ToolSuite;
                            }

                            let combine_btn = egui::Button::new(
                                egui::RichText::new("Gabung PDF").size(12.5),
                            )
                            .rounding(Rounding::same(6.0));
                            if ui.add_sized([125.0, 34.0], combine_btn).clicked() {
                                self.active_modal = AppModal::CombineFiles;
                            }

                            let img_btn = egui::Button::new(
                                egui::RichText::new("Gambar -> PDF").size(12.5),
                            )
                            .rounding(Rounding::same(6.0));
                            if ui.add_sized([130.0, 34.0], img_btn).clicked() {
                                self.active_modal = AppModal::CreatePdf;
                            }
                        });

                        // Recent Files List — uniform cards, strict truncation, never overflows
                        if !self.config.recent_files.is_empty() {
                            ui.add_space(24.0);
                            ui.separator();
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new("Dokumen Terakhir Dibuka (Recent Files)")
                                    .size(15.0)
                                    .strong()
                                    .color(Color32::from_rgb(230, 235, 245)),
                            );
                            ui.add_space(8.0);

                            let recent_list = self.config.recent_files.clone();
                            let mut open_target = None;
                            let mut remove_target = None;

                            for path in recent_list {
                                let exists = path.exists();
                                let name = path
                                    .file_name()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_else(|| path.display().to_string());
                                let parent_dir = path
                                    .parent()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_default();

                                let card_frame = egui::Frame::none()
                                    .fill(Color32::from_rgb(35, 38, 45))
                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 60, 70)))
                                    .rounding(Rounding::same(7.0))
                                    .inner_margin(egui::Margin::symmetric(12.0, 8.0));

                                card_frame.show(ui, |ui| {
                                    ui.set_width(col_w - 24.0);
                                    ui.horizontal(|ui| {
                                        // Reserve right-side controls first so long filenames never push them off-screen
                                        let right_reserved = if exists { 34.0 } else { 104.0 };
                                        let text_w = (col_w - 24.0 - right_reserved - 12.0).max(160.0);

                                        ui.allocate_ui_with_layout(
                                            Vec2::new(text_w, 34.0),
                                            egui::Layout::top_down(egui::Align::LEFT),
                                            |ui| {
                                                let title_col = if exists {
                                                    Color32::from_rgb(235, 240, 248)
                                                } else {
                                                    Color32::from_rgb(150, 155, 165)
                                                };
                                                let title_resp = ui
                                                    .add(
                                                        egui::Label::new(
                                                            egui::RichText::new(&name)
                                                                .size(13.0)
                                                                .strong()
                                                                .color(title_col),
                                                        )
                                                        .truncate(true)
                                                        .sense(if exists {
                                                            egui::Sense::click()
                                                        } else {
                                                            egui::Sense::hover()
                                                        }),
                                                    )
                                                    .on_hover_text(path.display().to_string());

                                                if exists && title_resp.hovered() {
                                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                                }
                                                if exists && title_resp.clicked() {
                                                    open_target = Some(path.clone());
                                                }

                                                let sub_resp = ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(&parent_dir)
                                                            .size(11.0)
                                                            .color(Color32::from_rgb(138, 146, 160)),
                                                    )
                                                    .truncate(true)
                                                    .sense(if exists {
                                                        egui::Sense::click()
                                                    } else {
                                                        egui::Sense::hover()
                                                    }),
                                                );
                                                if exists && sub_resp.clicked() {
                                                    open_target = Some(path.clone());
                                                }
                                            },
                                        );

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add_sized(
                                                        [24.0, 24.0],
                                                        egui::Button::new(
                                                            egui::RichText::new("×")
                                                                .size(14.0)
                                                                .color(Color32::from_rgb(190, 195, 205)),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .on_hover_text("Hapus dari riwayat")
                                                    .clicked()
                                                {
                                                    remove_target = Some(path.clone());
                                                }
                                                if !exists {
                                                    egui::Frame::none()
                                                        .fill(Color32::from_rgb(85, 32, 36))
                                                        .rounding(Rounding::same(4.0))
                                                        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                                        .show(ui, |ui| {
                                                            ui.label(
                                                                egui::RichText::new("Hilang")
                                                                    .size(10.5)
                                                                    .color(Color32::from_rgb(255, 165, 165)),
                                                            );
                                                        });
                                                }
                                            },
                                        );
                                    });
                                });
                                ui.add_space(6.0);
                            }

                            if let Some(p) = open_target {
                                self.request_open_file(p);
                            }
                            if let Some(rem) = remove_target {
                                self.config.recent_files.retain(|p| p != &rem);
                                self.config.save();
                            }
                        }

                        ui.add_space(28.0);
                    });
                });
            });
    }

    fn render_pdf_viewer(&mut self, ui: &mut egui::Ui) {
        let total_pages = self.active_page_count();
        if total_pages == 0 {
            return;
        }

        let page_to_scroll = self.scroll_to_page.take();
        let mut closest_page = self.current_page;
        let mut min_distance = f32::MAX;
        let vp_center_y = ui.clip_rect().center().y;

        // Optional Draggable Floating Dock (Only shown when user toggles '📌 Dock' in the top bar)
        if self.show_floating_dock {
            let default_dock_pos = Pos2::new(
                (self.last_viewport_size.x - 70.0).max(250.0),
                110.0,
            );
            egui::Area::new(egui::Id::new("movable_canvas_dock"))
                .movable(true)
                .default_pos(default_dock_pos)
                .show(ui.ctx(), |ui| {
                    egui::Frame::none()
                        .fill(Color32::from_rgb(38, 38, 38))
                        .rounding(Rounding::same(16.0))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(68, 68, 68)))
                        .inner_margin(egui::Margin::symmetric(5.0, 8.0))
                        .shadow(egui::epaint::Shadow {
                            offset: egui::vec2(0.0, 4.0),
                            blur: 10.0,
                            spread: 1.0,
                            color: Color32::from_rgba_premultiplied(0, 0, 0, 110),
                        })
                        .show(ui, |ui| {
                            ui.set_width(34.0);
                            ui.vertical_centered(|ui| {
                                // Drag grip handle
                                ui.label(
                                    egui::RichText::new("⋮⋮")
                                        .size(13.0)
                                        .color(Color32::from_rgb(150, 150, 150)),
                                )
                                .on_hover_text("Tahan & Geser (Drag) untuk memindahkan toolbar ini ke mana saja di layar");

                                if ui
                                    .small_button("✕")
                                    .on_hover_text("Tutup toolbar melayang")
                                    .clicked()
                                {
                                    self.show_floating_dock = false;
                                }

                                ui.separator();

                                let is_sel = self.active_tool == AnnotationTool::None;
                                if ui
                                    .selectable_label(is_sel, "↖")
                                    .on_hover_text("Pilih Teks (Esc)")
                                    .clicked()
                                {
                                    self.active_tool = AnnotationTool::None;
                                }

                                let is_hl = self.active_tool == AnnotationTool::Highlight;
                                if ui
                                    .selectable_label(is_hl, "🖊")
                                    .on_hover_text("Stabilo Sorot Kuning")
                                    .clicked()
                                {
                                    self.active_tool = AnnotationTool::Highlight;
                                    self.active_color = Color32::from_rgba_unmultiplied(255, 235, 59, 135);
                                }

                                let is_pen = self.active_tool == AnnotationTool::Pen && self.active_color != Color32::from_rgb(0, 50, 180);
                                if ui
                                    .selectable_label(is_pen, "✏")
                                    .on_hover_text("Pena Bebas")
                                    .clicked()
                                {
                                    self.active_tool = AnnotationTool::Pen;
                                }

                                let is_text = self.active_tool == AnnotationTool::TextNote;
                                if ui
                                    .selectable_label(is_text, "[T]")
                                    .on_hover_text("Catatan Teks")
                                    .clicked()
                                {
                                    self.active_tool = AnnotationTool::TextNote;
                                }

                                let is_sign = self.active_tool == AnnotationTool::Pen && self.active_color == Color32::from_rgb(0, 50, 180);
                                if ui
                                    .selectable_label(is_sign, "✍")
                                    .on_hover_text("Tanda Tangan Biru")
                                    .clicked()
                                {
                                    self.active_tool = AnnotationTool::Pen;
                                    self.active_color = Color32::from_rgb(0, 50, 180);
                                    self.stroke_width = 2.5;
                                }

                                let is_red = self.active_tool == AnnotationTool::Redact;
                                if ui
                                    .selectable_label(is_red, "⬛")
                                    .on_hover_text("Sensor Teks Permanen")
                                    .clicked()
                                {
                                    self.active_tool = AnnotationTool::Redact;
                                }

                                let is_eraser = self.active_tool == AnnotationTool::Eraser;
                                if ui
                                    .selectable_label(is_eraser, "⌫")
                                    .on_hover_text("Penghapus Anotasi")
                                    .clicked()
                                {
                                    self.active_tool = AnnotationTool::Eraser;
                                }

                                if !self.annotations.is_empty() {
                                    ui.separator();
                                    if ui
                                        .small_button("🗑")
                                        .on_hover_text("Bersihkan coretan belum disimpan")
                                        .clicked()
                                    {
                                        self.annotations.clear();
                                        self.redo_stack.clear();
                                    }
                                }
                            });
                        });
                });
        }

        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(15.0);

                    let (start_page, end_page) = if self.continuous_scroll {
                        (1, total_pages)
                    } else {
                        (self.current_page, self.current_page)
                    };

                    for disp_page in start_page..=end_page {
                        let orig_page = self.display_to_orig_page(disp_page);
                        let (page_w_pt, page_h_pt) = self
                            .loaded_doc
                            .as_ref()
                            .map(|d| d.get_page_size_pts(orig_page))
                            .unwrap_or((595.0, 842.0));

                        let extra_rot = self
                            .organizer_rotations
                            .get(&orig_page)
                            .copied()
                            .unwrap_or(0)
                            .rem_euclid(360);

                        let (eff_w_pt, eff_h_pt) = if extra_rot == 90 || extra_rot == 270 {
                            (page_h_pt, page_w_pt)
                        } else {
                            (page_w_pt, page_h_pt)
                        };

                        let aspect = (eff_w_pt / eff_h_pt.max(1.0)).clamp(0.2, 5.0);
                        let display_width = 650.0 * self.zoom;
                        let display_height = display_width / aspect;

                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::new(display_width, display_height),
                            egui::Sense::click_and_drag(),
                        );

                        if page_to_scroll == Some(disp_page) {
                            response.scroll_to_me(Some(egui::Align::Min));
                        }

                        let page_center_y = rect.center().y;
                        let dist = (page_center_y - vp_center_y).abs();
                        if dist < min_distance {
                            min_distance = dist;
                            closest_page = disp_page;
                        }

                        // Paper drop shadow & background
                        ui.painter().rect_filled(
                            rect.translate(Vec2::new(2.0, 3.0)),
                            Rounding::same(2.0),
                            Color32::from_rgba_premultiplied(0, 0, 0, 45),
                        );
                        let paper_bg = if self.dark_mode_reading {
                            Color32::from_rgb(24, 26, 28)
                        } else {
                            Color32::WHITE
                        };
                        ui.painter().rect_filled(rect, Rounding::same(2.0), paper_bg);
                        ui.painter().rect_stroke(
                            rect,
                            Rounding::same(2.0),
                            Stroke::new(1.0_f32, Color32::from_rgb(150, 150, 150)),
                        );

                        // Only render texture and load text segments when near viewport!
                        let is_near_viewport = ui.clip_rect().expand(600.0).intersects(rect);

                        if is_near_viewport {
                            if let Some(texture) = self.get_or_render_texture(ui.ctx(), orig_page) {
                                ui.painter().image(
                                    texture.id(),
                                    rect,
                                    Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else {
                                let page_text = self
                                    .loaded_doc
                                    .as_ref()
                                    .map(|d| d.get_page_text(orig_page))
                                    .unwrap_or_default();
                                let margin = 35.0 * self.zoom;
                                let inner_rect = rect.shrink(margin);
                                let mut child_ui =
                                    ui.child_ui(inner_rect, egui::Layout::top_down(egui::Align::Min));
                                let txt_col = if self.dark_mode_reading {
                                    Color32::from_rgb(225, 225, 225)
                                } else {
                                    Color32::from_rgb(25, 25, 25)
                                };
                                child_ui.label(
                                    egui::RichText::new(format!("Halaman {}", disp_page))
                                        .size(12.0 * self.zoom)
                                        .color(Color32::GRAY),
                                );
                                child_ui.separator();
                                for line in page_text.lines() {
                                    child_ui.label(
                                        egui::RichText::new(line.trim())
                                            .size(12.0 * self.zoom)
                                            .color(txt_col),
                                    );
                                }
                            }

                            self.ensure_page_data_loaded(orig_page);
                        } else {
                            ui.put(
                                rect,
                                egui::Label::new(
                                    egui::RichText::new(format!("📄 Halaman {}", disp_page))
                                        .size(14.0 * self.zoom)
                                        .color(Color32::from_rgb(160, 160, 160)),
                                ),
                            );
                        }

                        let page_links = self
                            .page_links_cache
                            .get(&orig_page)
                            .cloned()
                            .unwrap_or_default();
                        let page_segments = self
                            .page_segments_cache
                            .get(&orig_page)
                            .cloned()
                            .unwrap_or_default();

                        // Link Hover & Click Detection
                        let mut clicked_link: Option<PageLinkModel> = None;
                        let mut is_over_link = false;

                        if is_near_viewport {
                            if let Some(hover_pos) = response.hover_pos() {
                                let rel_x = (hover_pos.x - rect.min.x) / rect.width();
                                let rel_y = (hover_pos.y - rect.min.y) / rect.height();

                                for link in &page_links {
                                    let r = &link.norm_rect;
                                    let pad = 0.005;
                                    if rel_x >= (r.norm_left - pad)
                                        && rel_x <= (r.norm_right + pad)
                                        && rel_y >= (r.norm_top - pad)
                                        && rel_y <= (r.norm_bottom + pad)
                                    {
                                        is_over_link = true;
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        egui::show_tooltip_at_pointer(
                                            ui.ctx(),
                                            egui::Id::new(format!(
                                                "link_tip_{}_{}",
                                                disp_page,
                                                (r.norm_top * 1000.0) as i32
                                            )),
                                            |ui| {
                                                ui.label(
                                                    egui::RichText::new(&link.tooltip)
                                                        .size(12.0)
                                                        .strong()
                                                        .color(Color32::from_rgb(80, 160, 255)),
                                                );
                                            },
                                        );
                                        if response.clicked() {
                                            clicked_link = Some(link.clone());
                                        }
                                        break;
                                    }
                                }

                                if !is_over_link && self.active_tool == AnnotationTool::None {
                                    for seg in page_segments.iter() {
                                        let r = &seg.norm_rect;
                                        if rel_x >= r.norm_left
                                            && rel_x <= r.norm_right
                                            && rel_y >= r.norm_top
                                            && rel_y <= r.norm_bottom
                                        {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                                            break;
                                        }
                                    }
                                }
                            }
                        }

                        if let Some(link) = clicked_link {
                            if let Some(url) = link.target_url {
                                if is_safe_external_url(&url) {
                                    self.status_message = format!("Membuka tautan: {}", url);
                                    open_external_url(&url);
                                } else {
                                    self.status_message =
                                        format!("Tautan diblokir (skema tidak diizinkan): {}", url);
                                }
                            } else if let Some(target_p) = link.target_page {
                                let clamped = target_p.clamp(1, total_pages);
                                self.scroll_to_page = Some(clamped);
                                self.current_page = clamped;
                                self.status_message = format!("Lompat ke Halaman {}", clamped);
                            }
                        }

                        // In-Page Visual Search Highlights
                        if self.show_search_bar && !self.search_results.is_empty() {
                            for (idx, search_match) in self.search_results.iter().enumerate() {
                                if search_match.page == disp_page {
                                    let is_active = idx == self.current_search_idx;
                                    for hl_rect in &search_match.rects {
                                        let sx0 = rect.min.x + hl_rect.norm_left * rect.width();
                                        let sx1 = rect.min.x + hl_rect.norm_right * rect.width();
                                        let sy0 = rect.min.y + hl_rect.norm_top * rect.height();
                                        let sy1 = rect.min.y + hl_rect.norm_bottom * rect.height();

                                        let min_x = sx0.min(sx1);
                                        let max_x = sx0.max(sx1);
                                        let min_y = sy0.min(sy1);
                                        let max_y = sy0.max(sy1);

                                        if !min_x.is_finite()
                                            || !max_x.is_finite()
                                            || !min_y.is_finite()
                                            || !max_y.is_finite()
                                        {
                                            continue;
                                        }

                                        let box_rect = Rect::from_min_max(
                                            Pos2::new(min_x, min_y),
                                            Pos2::new(max_x.max(min_x + 1.0), max_y.max(min_y + 1.0)),
                                        );

                                        if is_active {
                                            ui.painter().rect_filled(
                                                box_rect.expand(2.0),
                                                Rounding::same(2.0),
                                                Color32::from_rgba_unmultiplied(255, 140, 0, 170),
                                            );
                                            ui.painter().rect_stroke(
                                                box_rect.expand(2.0),
                                                Rounding::same(2.0),
                                                Stroke::new(1.5_f32, Color32::from_rgb(230, 81, 0)),
                                            );
                                        } else {
                                            ui.painter().rect_filled(
                                                box_rect.expand(1.0),
                                                Rounding::same(1.5),
                                                Color32::from_rgba_unmultiplied(255, 235, 59, 130),
                                            );
                                        }
                                    }
                                }
                            }
                        }

                        // Interactive Text Selection Rectangles
                        for (sel_p, sel_r) in &self.selected_rects {
                            if *sel_p == orig_page {
                                let sx0 = rect.min.x + sel_r.norm_left * rect.width();
                                let sx1 = rect.min.x + sel_r.norm_right * rect.width();
                                let sy0 = rect.min.y + sel_r.norm_top * rect.height();
                                let sy1 = rect.min.y + sel_r.norm_bottom * rect.height();

                                let min_x = sx0.min(sx1);
                                let max_x = sx0.max(sx1);
                                let min_y = sy0.min(sy1);
                                let max_y = sy0.max(sy1);

                                if min_x.is_finite()
                                    && max_x.is_finite()
                                    && min_y.is_finite()
                                    && max_y.is_finite()
                                {
                                    let sel_box = Rect::from_min_max(
                                        Pos2::new(min_x, min_y),
                                        Pos2::new(max_x, max_y),
                                    );
                                    ui.painter().rect_filled(
                                        sel_box,
                                        Rounding::ZERO,
                                        Color32::from_rgba_unmultiplied(13, 110, 253, 90),
                                    );
                                    ui.painter().rect_stroke(
                                        sel_box,
                                        Rounding::ZERO,
                                        Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgba_unmultiplied(13, 110, 253, 200),
                                        ),
                                    );
                                }
                            }
                        }

                        // Text Selection (Adobe Acrobat style, character precise):
                        // drag = select characters between press point and pointer,
                        // double-click = word, triple-click = line, click = clear.
                        if !is_over_link && self.active_tool == AnnotationTool::None {
                            let to_norm = |p: Pos2| -> (f32, f32) {
                                (
                                    ((p.x - rect.min.x) / rect.width()).clamp(0.0, 1.0),
                                    ((p.y - rect.min.y) / rect.height()).clamp(0.0, 1.0),
                                )
                            };

                            if response.drag_started() {
                                let press = ui
                                    .input(|i| i.pointer.press_origin())
                                    .or_else(|| response.interact_pointer_pos());
                                self.selected_rects.clear();
                                self.selected_text.clear();
                                self.selection_anchor = press.and_then(|p| {
                                    let (nx, ny) = to_norm(p);
                                    selection::caret_at(&page_segments, nx, ny)
                                        .map(|caret| (orig_page, caret))
                                });
                            }

                            if response.dragged() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                                if let (Some((anchor_p, anchor_caret)), Some(pointer_pos)) =
                                    (self.selection_anchor, response.interact_pointer_pos())
                                {
                                    if anchor_p == orig_page {
                                        let (nx, ny) = to_norm(pointer_pos);
                                        if let Some(caret) =
                                            selection::caret_at(&page_segments, nx, ny)
                                        {
                                            let (rects, text) = selection::selection_for_range(
                                                &page_segments,
                                                anchor_caret,
                                                caret,
                                            );
                                            self.selected_rects =
                                                rects.into_iter().map(|r| (orig_page, r)).collect();
                                            self.selected_text = text;
                                        }
                                    }
                                }
                            } else if response.triple_clicked() || response.double_clicked() {
                                if let Some(p) = response.interact_pointer_pos() {
                                    let (nx, ny) = to_norm(p);
                                    let range = if response.triple_clicked() {
                                        selection::line_range_at(&page_segments, nx, ny)
                                    } else {
                                        selection::word_range_at(&page_segments, nx, ny)
                                    };
                                    if let Some((lo, hi)) = range {
                                        let (rects, text) =
                                            selection::selection_for_range(&page_segments, lo, hi);
                                        self.selected_rects =
                                            rects.into_iter().map(|r| (orig_page, r)).collect();
                                        self.selected_text = text;
                                        self.selection_anchor = Some((orig_page, lo));
                                    }
                                }
                            } else if response.clicked() {
                                self.selected_rects.clear();
                                self.selected_text.clear();
                                self.selection_anchor = None;
                            }
                        }

                        // Right-Click Context Menu on Selected Text (Adobe Acrobat style)
                        if !self.selected_text.is_empty() {
                            let mut do_ctx_copy = false;
                            let mut do_ctx_hl = false;
                            let mut do_ctx_redact = false;
                            let mut do_ctx_search = false;

                            response.context_menu(|ui| {
                                ui.set_min_width(175.0);
                                if ui.button("📋 Salin Teks (Ctrl+C)").clicked() {
                                    do_ctx_copy = true;
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("🖊 Sorot Teks Ini (Highlight)").clicked() {
                                    do_ctx_hl = true;
                                    ui.close_menu();
                                }
                                if ui.button("⬛ Sensor Teks Ini (Redact)").clicked() {
                                    do_ctx_redact = true;
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("🔍 Cari di Dokumen (Ctrl+F)").clicked() {
                                    do_ctx_search = true;
                                    ui.close_menu();
                                }
                            });

                            if do_ctx_copy {
                                ui.ctx().output_mut(|o| o.copied_text = self.selected_text.clone());
                                let preview = if self.selected_text.chars().count() > 30 {
                                    format!("{}...", self.selected_text.chars().take(30).collect::<String>())
                                } else {
                                    self.selected_text.clone()
                                };
                                self.status_message = format!("✓ Disalin ke clipboard (Ctrl+C): \"{}\"", preview);
                            }
                            if do_ctx_hl {
                                let yellow_rgba = [255, 235, 59, 130];
                                for (orig_p, r) in &self.selected_rects {
                                    let (pw, ph) = self
                                        .loaded_doc
                                        .as_ref()
                                        .map(|d| d.get_page_size_pts(*orig_p))
                                        .unwrap_or((595.0, 842.0));
                                    self.annotations.push(Annotation {
                                        page: *orig_p,
                                        tool: AnnotationTool::Highlight,
                                        points: vec![
                                            (r.norm_left * pw, r.norm_top * ph),
                                            (r.norm_right * pw, r.norm_bottom * ph),
                                        ],
                                        color_rgba: yellow_rgba,
                                        thickness: 14.0,
                                        text: None,
                                        rect_mode: true,
                                    });
                                }
                                self.status_message =
                                    "✓ Teks disorot! Tekan Ctrl+S untuk menyimpan ke PDF.".to_string();
                                self.selected_rects.clear();
                                self.selected_text.clear();
                            }
                            if do_ctx_redact {
                                for (orig_p, r) in &self.selected_rects {
                                    let (pw, ph) = self
                                        .loaded_doc
                                        .as_ref()
                                        .map(|d| d.get_page_size_pts(*orig_p))
                                        .unwrap_or((595.0, 842.0));
                                    self.annotations.push(Annotation {
                                        page: *orig_p,
                                        tool: AnnotationTool::Redact,
                                        points: vec![
                                            (r.norm_left * pw - 2.0, r.norm_top * ph - 2.0),
                                            (r.norm_right * pw + 2.0, r.norm_bottom * ph + 2.0),
                                        ],
                                        color_rgba: [0, 0, 0, 255],
                                        thickness: 1.0,
                                        text: None,
                                        rect_mode: true,
                                    });
                                }
                                self.status_message =
                                    "⬛ Teks ditandai untuk disensor. Tekan Ctrl+S untuk menghapus permanen.".to_string();
                                self.selected_rects.clear();
                                self.selected_text.clear();
                            }
                            if do_ctx_search {
                                self.search_query = self.selected_text.clone();
                                self.show_search_bar = true;
                                self.focus_search_input = true;
                                self.perform_search();
                            }
                        }

                        // Coordinate helper: screen pointer -> PDF points (top-left origin)
                        let to_pdf_pt = |pos: Pos2| -> (f32, f32) {
                            let nx = ((pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
                            let ny = ((pos.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
                            (nx * page_w_pt, ny * page_h_pt)
                        };
                        let to_screen_pos = |pt: (f32, f32)| -> Pos2 {
                            Pos2::new(
                                rect.min.x + (pt.0 / page_w_pt.max(1.0)) * rect.width(),
                                rect.min.y + (pt.1 / page_h_pt.max(1.0)) * rect.height(),
                            )
                        };

                        // Handle Annotations on this page (in PDF point coordinates!)
                        match self.active_tool {
                            AnnotationTool::Eraser => {
                                if response.dragged() || response.clicked() {
                                    if let Some(pointer_pos) = response.interact_pointer_pos() {
                                        let (px, py) = to_pdf_pt(pointer_pos);
                                        let erase_radius = 18.0;
                                        let mut erased_any = false;
                                        self.annotations.retain(|ann| {
                                            if ann.page == orig_page {
                                                let is_hit = ann.points.iter().any(|p| {
                                                    ((p.0 - px).powi(2) + (p.1 - py).powi(2)).sqrt()
                                                        < (ann.thickness + erase_radius)
                                                });
                                                if is_hit {
                                                    erased_any = true;
                                                    return false;
                                                }
                                            }
                                            true
                                        });
                                        if erased_any {
                                            self.redo_stack.clear();
                                        }
                                    }
                                }
                            }
                            AnnotationTool::TextNote => {
                                if response.clicked() {
                                    if let Some(pointer_pos) = response.interact_pointer_pos() {
                                        let (px, py) = to_pdf_pt(pointer_pos);
                                        self.pending_note_pos = Some((orig_page, px, py));
                                        self.pending_note_text.clear();
                                        self.active_modal = AppModal::TextNoteInput;
                                    }
                                }
                            }
                            AnnotationTool::Redact => {
                                if response.drag_started() {
                                    if let Some(pointer_pos) = response.interact_pointer_pos() {
                                        let pt = to_pdf_pt(pointer_pos);
                                        self.annotations.push(Annotation {
                                            page: orig_page,
                                            tool: AnnotationTool::Redact,
                                            points: vec![pt, pt],
                                            color_rgba: [0, 0, 0, 255],
                                            thickness: 1.0,
                                            text: None,
                                            rect_mode: true,
                                        });
                                        self.is_drawing = true;
                                        self.redo_stack.clear();
                                    }
                                } else if response.dragged() && self.is_drawing {
                                    if let Some(pointer_pos) = response.interact_pointer_pos() {
                                        let pt = to_pdf_pt(pointer_pos);
                                        if let Some(last) = self.annotations.last_mut() {
                                            if last.page == orig_page
                                                && last.tool == AnnotationTool::Redact
                                                && last.points.len() == 2
                                            {
                                                last.points[1] = pt;
                                            }
                                        }
                                    }
                                } else if response.drag_stopped() {
                                    self.is_drawing = false;
                                }
                            }
                            AnnotationTool::Highlight | AnnotationTool::Pen => {
                                if response.dragged() {
                                    if let Some(pointer_pos) = response.interact_pointer_pos() {
                                        let pt = to_pdf_pt(pointer_pos);
                                        let thickness =
                                            if self.active_tool == AnnotationTool::Highlight {
                                                14.0
                                            } else {
                                                self.stroke_width
                                            };

                                        if self.annotations.is_empty() || !self.is_drawing {
                                            self.annotations.push(Annotation {
                                                page: orig_page,
                                                tool: self.active_tool,
                                                points: vec![pt],
                                                color_rgba: [
                                                    self.active_color.r(),
                                                    self.active_color.g(),
                                                    self.active_color.b(),
                                                    self.active_color.a(),
                                                ],
                                                thickness,
                                                text: None,
                                                rect_mode: false,
                                            });
                                            self.is_drawing = true;
                                            self.redo_stack.clear();
                                        } else if let Some(last) = self.annotations.last_mut() {
                                            if last.page == orig_page {
                                                last.points.push(pt);
                                            }
                                        }
                                    }
                                } else if response.drag_stopped() {
                                    self.is_drawing = false;
                                }
                            }
                            AnnotationTool::None => {}
                        }

                        // Render pending annotations on this page
                        let scale_pt = rect.width() / page_w_pt.max(1.0);
                        for ann in &self.annotations {
                            if ann.page != orig_page {
                                continue;
                            }
                            let color = Color32::from_rgba_unmultiplied(
                                ann.color_rgba[0],
                                ann.color_rgba[1],
                                ann.color_rgba[2],
                                ann.color_rgba[3],
                            );
                            match ann.tool {
                                AnnotationTool::Highlight if ann.rect_mode && ann.points.len() >= 2 => {
                                    let p0 = to_screen_pos(ann.points[0]);
                                    let p1 = to_screen_pos(ann.points[1]);
                                    let r_box = Rect::from_two_pos(p0, p1);
                                    ui.painter().rect_filled(r_box, Rounding::same(2.0), color);
                                }
                                AnnotationTool::Redact if ann.points.len() >= 2 => {
                                    let p0 = to_screen_pos(ann.points[0]);
                                    let p1 = to_screen_pos(ann.points[1]);
                                    let r_box = Rect::from_two_pos(p0, p1);
                                    ui.painter().rect_filled(
                                        r_box,
                                        Rounding::ZERO,
                                        Color32::from_rgba_unmultiplied(20, 20, 20, 225),
                                    );
                                    ui.painter().rect_stroke(
                                        r_box,
                                        Rounding::ZERO,
                                        Stroke::new(1.5_f32, Color32::from_rgb(220, 40, 80)),
                                    );
                                }
                                AnnotationTool::TextNote => {
                                    if let (Some(&pt), Some(txt)) = (ann.points.first(), &ann.text)
                                    {
                                        let pos = to_screen_pos(pt);
                                        let card_w = (txt.chars().count() as f32 * 6.8 + 18.0)
                                            .clamp(90.0, 300.0)
                                            * self.zoom.max(0.75);
                                        let card_h = 24.0 * self.zoom.max(0.75);
                                        let card_rect =
                                            Rect::from_min_size(pos, Vec2::new(card_w, card_h));
                                        ui.painter().rect_filled(
                                            card_rect,
                                            Rounding::same(4.0),
                                            Color32::from_rgb(255, 245, 175),
                                        );
                                        ui.painter().rect_stroke(
                                            card_rect,
                                            Rounding::same(4.0),
                                            Stroke::new(1.0_f32, Color32::from_rgb(215, 170, 30)),
                                        );
                                        ui.painter().text(
                                            Pos2::new(
                                                card_rect.min.x + 6.0,
                                                card_rect.center().y,
                                            ),
                                            egui::Align2::LEFT_CENTER,
                                            format!("📝 {}", txt),
                                            egui::FontId::proportional(
                                                11.0 * self.zoom.max(0.75),
                                            ),
                                            Color32::from_rgb(30, 30, 30),
                                        );
                                    }
                                }
                                _ if ann.points.len() > 1 => {
                                    for window in ann.points.windows(2) {
                                        let p1 = to_screen_pos(window[0]);
                                        let p2 = to_screen_pos(window[1]);
                                        ui.painter().line_segment(
                                            [p1, p2],
                                            Stroke::new(ann.thickness * scale_pt, color),
                                        );
                                    }
                                }
                                _ => {}
                            }
                        }

                        // Small page number badge below page
                        let badge_pos = Pos2::new(rect.center().x, rect.max.y - 12.0 * self.zoom);
                        ui.painter().text(
                            badge_pos,
                            egui::Align2::CENTER_CENTER,
                            format!("- {} -", disp_page),
                            egui::FontId::proportional(9.0 * self.zoom),
                            Color32::from_rgb(150, 150, 150),
                        );

                        ui.add_space(15.0);
                    }

                    ui.add_space(30.0);
                });
            });

        // Floating Text Selection Action Bar (Copy, Highlight, Redact, Search)
        if !self.selected_text.is_empty() {
            let screen_rect = ui.clip_rect();
            let bar_width = 450.0;
            let bar_height = 42.0;
            let bar_pos = Pos2::new(
                screen_rect.center().x - bar_width / 2.0,
                screen_rect.max.y - bar_height - 35.0,
            );
            let bar_rect = Rect::from_min_size(bar_pos, Vec2::new(bar_width, bar_height));

            ui.painter().rect_filled(
                bar_rect.translate(Vec2::new(2.0, 3.0)),
                Rounding::same(8.0),
                Color32::from_rgba_premultiplied(0, 0, 0, 120),
            );
            ui.painter()
                .rect_filled(bar_rect, Rounding::same(8.0), Color32::from_rgb(38, 38, 38));
            ui.painter().rect_stroke(
                bar_rect,
                Rounding::same(8.0),
                Stroke::new(1.0_f32, Color32::from_rgb(13, 110, 253)),
            );

            let mut bar_ui = ui.child_ui(
                bar_rect.shrink(4.0),
                egui::Layout::left_to_right(egui::Align::Center),
            );
            bar_ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);

            let copy_btn = egui::Button::new(
                egui::RichText::new("📋 Salin (Ctrl+C)")
                    .size(12.0)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(Color32::from_rgb(13, 110, 253))
            .rounding(Rounding::same(6.0));
            if bar_ui.add(copy_btn).clicked() {
                ui.output_mut(|o| o.copied_text = self.selected_text.clone());
                let preview = if self.selected_text.chars().count() > 30 {
                    format!(
                        "{}...",
                        self.selected_text.chars().take(30).collect::<String>()
                    )
                } else {
                    self.selected_text.clone()
                };
                self.status_message = format!("✓ Disalin ke clipboard: \"{}\"", preview);
            }

            let hl_btn = egui::Button::new(
                egui::RichText::new("🖊 Sorot")
                    .size(12.0)
                    .color(Color32::from_rgb(240, 240, 240)),
            )
            .fill(Color32::from_rgb(55, 55, 55))
            .rounding(Rounding::same(6.0));
            if bar_ui.add(hl_btn).clicked() {
                let yellow_rgba = [255, 235, 59, 130];
                for (orig_p, r) in &self.selected_rects {
                    let (pw, ph) = self
                        .loaded_doc
                        .as_ref()
                        .map(|d| d.get_page_size_pts(*orig_p))
                        .unwrap_or((595.0, 842.0));
                    self.annotations.push(Annotation {
                        page: *orig_p,
                        tool: AnnotationTool::Highlight,
                        points: vec![
                            (r.norm_left * pw, r.norm_top * ph),
                            (r.norm_right * pw, r.norm_bottom * ph),
                        ],
                        color_rgba: yellow_rgba,
                        thickness: 14.0,
                        text: None,
                        rect_mode: true,
                    });
                }
                self.status_message =
                    "✓ Teks disorot! Tekan Ctrl+S untuk menyimpan ke PDF.".to_string();
                self.selected_rects.clear();
                self.selected_text.clear();
            }

            let redact_btn = egui::Button::new(
                egui::RichText::new("⬛ Sensor")
                    .size(12.0)
                    .color(Color32::from_rgb(255, 190, 200)),
            )
            .fill(Color32::from_rgb(90, 25, 45))
            .rounding(Rounding::same(6.0));
            if bar_ui.add(redact_btn).clicked() {
                for (orig_p, r) in &self.selected_rects {
                    let (pw, ph) = self
                        .loaded_doc
                        .as_ref()
                        .map(|d| d.get_page_size_pts(*orig_p))
                        .unwrap_or((595.0, 842.0));
                    self.annotations.push(Annotation {
                        page: *orig_p,
                        tool: AnnotationTool::Redact,
                        points: vec![
                            (r.norm_left * pw - 2.0, r.norm_top * ph - 2.0),
                            (r.norm_right * pw + 2.0, r.norm_bottom * ph + 2.0),
                        ],
                        color_rgba: [0, 0, 0, 255],
                        thickness: 1.0,
                        text: None,
                        rect_mode: true,
                    });
                }
                self.status_message =
                    "⬛ Teks ditandai untuk disensor. Tekan Ctrl+S untuk menghapus permanen."
                        .to_string();
                self.selected_rects.clear();
                self.selected_text.clear();
            }

            let search_btn = egui::Button::new(
                egui::RichText::new("🔍 Cari")
                    .size(12.0)
                    .color(Color32::from_rgb(220, 220, 220)),
            )
            .fill(Color32::from_rgb(55, 55, 55))
            .rounding(Rounding::same(6.0));
            if bar_ui.add(search_btn).clicked() {
                self.search_query = self.selected_text.clone();
                self.show_search_bar = true;
                self.focus_search_input = true;
                self.perform_search();
            }

            let cancel_btn = egui::Button::new(
                egui::RichText::new("✕")
                    .size(12.0)
                    .color(Color32::from_rgb(180, 180, 180)),
            )
            .fill(Color32::TRANSPARENT);
            if bar_ui.add(cancel_btn).on_hover_text("Batal Pilih").clicked() {
                self.selected_rects.clear();
                self.selected_text.clear();
            }
        }

        if self.continuous_scroll && page_to_scroll.is_none() {
            if closest_page != self.current_page && closest_page >= 1 && closest_page <= total_pages
            {
                self.current_page = closest_page;
            }
        }
    }

    fn render_tool_suite(&mut self, ui: &mut egui::Ui) {
        let active_path = self.loaded_doc.as_ref().map(|d| d.path.clone());
        let active_pw = self
            .loaded_doc
            .as_ref()
            .and_then(|d| d.open_password.clone());
        let action = crate::stirling_ui::render_stirling_suite(
            ui,
            &mut self.stirling_suite,
            &mut self.merge_file_list,
            &mut self.img_to_pdf_list,
            active_path.as_deref(),
            active_pw.as_deref(),
            self.pdfium.as_ref(),
            &mut self.status_message,
        );
        match action {
            crate::stirling_ui::SuiteAction::None => {}
            crate::stirling_ui::SuiteAction::BackToDocument => {
                self.view_mode = if self.continuous_scroll {
                    ViewMode::Continuous
                } else {
                    ViewMode::SinglePage
                };
            }
            crate::stirling_ui::SuiteAction::OpenPdf(path) => {
                self.view_mode = if self.continuous_scroll {
                    ViewMode::Continuous
                } else {
                    ViewMode::SinglePage
                };
                self.request_open_file(path);
            }
        }
    }

    fn render_page_organizer(&mut self, ui: &mut egui::Ui) {
        let total_orig_pages = match &self.loaded_doc {
            Some(d) => d.get_page_count(),
            None => {
                ui.heading("Buka dokumen PDF terlebih dahulu untuk mengelola halaman.");
                if ui.button("📁 Buka Dokumen").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("PDF", &["pdf"])
                        .pick_file()
                    {
                        self.request_open_file(path);
                    }
                }
                return;
            }
        };

        if self.organizer_page_order.is_empty() {
            self.organizer_page_order = (1..=total_orig_pages).collect();
        }

        ui.horizontal(|ui| {
            if ui.button("⬅️ Kembali ke Dokumen").clicked() {
                self.view_mode = if self.continuous_scroll {
                    ViewMode::Continuous
                } else {
                    ViewMode::SinglePage
                };
            }
            ui.separator();
            ui.heading("🗂️ Organize Pages (Adobe Acrobat In-Place Organizer)");

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Save As button
                if ui.button("💾 Simpan Sebagai...").clicked() {
                    self.save_current_document_as();
                }

                // Direct In-Place Save button (Ctrl+S)
                let save_in_place = egui::Button::new(
                    egui::RichText::new("✓ Simpan ke Dokumen Ini (Ctrl+S)")
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(Color32::from_rgb(13, 110, 253));
                if ui.add(save_in_place).clicked() {
                    self.save_current_document();
                    self.view_mode = if self.continuous_scroll {
                        ViewMode::Continuous
                    } else {
                        ViewMode::SinglePage
                    };
                }

                if ui.button("✂️ Ekstrak Rentang...").clicked() {
                    if let Some(doc) = &self.loaded_doc {
                        if let Some(save_path) = rfd::FileDialog::new()
                            .set_file_name("extracted_pages.pdf")
                            .save_file()
                        {
                            let _ = PdfToolkit::extract_pages(
                                &doc.path,
                                self.split_start_page,
                                self.split_end_page,
                                &save_path,
                            );
                        }
                    }
                }

                if ui.button("🔄 Putar Semua 90°").clicked() {
                    for &p in &self.organizer_page_order {
                        let e = self.organizer_rotations.entry(p).or_insert(0);
                        *e = (*e + 90).rem_euclid(360);
                    }
                }

                if ui.button("⏮️ Reset ke Asli").clicked() {
                    self.organizer_page_order = (1..=total_orig_pages).collect();
                    self.organizer_rotations.clear();
                }
            });
        });

        ui.separator();
        ui.label(
            "Putar, geser urutan, atau hapus halaman secara langsung. Perubahan langsung terlihat di mode baca dan disimpan permanen dengan Ctrl+S.",
        );
        ui.add_space(8.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut rotate_target = None;
            let mut page_to_delete = None;
            let mut swap_pair = None;
            let mut open_page = None;

            let pages_list = self.organizer_page_order.clone();
            let total_in_order = pages_list.len();
            let rotations_map = self.organizer_rotations.clone();

            ui.horizontal_wrapped(|ui| {
                for (idx, orig_p) in pages_list.into_iter().enumerate() {
                    let rot = rotations_map
                        .get(&orig_p)
                        .copied()
                        .unwrap_or(0)
                        .rem_euclid(360);

                    ui.group(|ui| {
                        ui.set_width(175.0);
                        ui.set_height(255.0);

                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(format!("Halaman {}", idx + 1))
                                    .strong()
                                    .size(13.0),
                            );
                            if rot != 0 {
                                ui.label(
                                    egui::RichText::new(format!("⟳ Diputar {}°", rot))
                                        .color(Color32::from_rgb(255, 180, 40))
                                        .size(11.0),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(format!("(Halaman Asli #{})", orig_p))
                                        .color(Color32::GRAY)
                                        .size(10.0),
                                );
                            }
                            ui.add_space(3.0);

                            let thumb_w = 120.0;
                            let thumb_h = 160.0;
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(thumb_w, thumb_h),
                                egui::Sense::click(),
                            );
                            ui.painter()
                                .rect_filled(rect, Rounding::same(2.0), Color32::WHITE);

                            if let Some(texture) = self.get_or_render_thumbnail(ui.ctx(), orig_p) {
                                ui.painter().image(
                                    texture.id(),
                                    rect,
                                    Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else {
                                ui.put(rect, egui::Label::new(format!("Hal {}", orig_p)));
                            }
                            ui.painter().rect_stroke(
                                rect,
                                Rounding::same(2.0),
                                Stroke::new(1.0_f32, Color32::from_rgb(180, 180, 180)),
                            );

                            if resp
                                .on_hover_text("Klik untuk membaca halaman ini")
                                .clicked()
                            {
                                open_page = Some(idx + 1);
                            }

                            ui.add_space(5.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .button("⟳")
                                    .on_hover_text("Putar halaman ini 90°")
                                    .clicked()
                                {
                                    rotate_target = Some(orig_p);
                                }
                                if idx > 0
                                    && ui
                                        .button("◀")
                                        .on_hover_text("Geser halaman ke kiri")
                                        .clicked()
                                {
                                    swap_pair = Some((idx, idx - 1));
                                }
                                if idx + 1 < total_in_order
                                    && ui
                                        .button("▶")
                                        .on_hover_text("Geser halaman ke kanan")
                                        .clicked()
                                {
                                    swap_pair = Some((idx, idx + 1));
                                }
                                if ui
                                    .button("🗑")
                                    .on_hover_text("Hapus halaman ini")
                                    .clicked()
                                {
                                    page_to_delete = Some(idx);
                                }
                            });
                        });
                    });
                    ui.add_space(8.0);
                }
            });

            if let Some(p) = open_page {
                self.current_page = p;
                self.scroll_to_page = Some(p);
                self.view_mode = if self.continuous_scroll {
                    ViewMode::Continuous
                } else {
                    ViewMode::SinglePage
                };
            }
            if let Some(target) = rotate_target {
                let e = self.organizer_rotations.entry(target).or_insert(0);
                *e = (*e + 90).rem_euclid(360);
            }
            if let Some((i, j)) = swap_pair {
                self.organizer_page_order.swap(i, j);
            }
            if let Some(del_idx) = page_to_delete {
                if self.organizer_page_order.len() > 1 {
                    self.organizer_page_order.remove(del_idx);
                } else {
                    self.status_message = "Tidak dapat menghapus halaman terakhir!".to_string();
                }
            }
        });
    }

    fn render_command_palette(&mut self, ctx: &egui::Context) {
        if !self.show_command_palette {
            return;
        }

        #[derive(Clone)]
        enum PaletteAction {
            Open,
            Save,
            SaveAs,
            Print,
            Find,
            GoToPage,
            ToggleDarkReading,
            FitWidth,
            FitPage,
            ResetZoom,
            OpenOrganizer,
            OpenToolSuite,
            OpenTool(crate::stirling_ui::StirlingToolId),
        }

        let has_doc = self.loaded_doc.is_some();
        let mut entries: Vec<(String, &'static str, &'static str, PaletteAction)> = vec![
            ("Buka Dokumen PDF".to_string(), "File", "Ctrl+O open buka file", PaletteAction::Open),
            ("Buka Katalog Tool Suite".to_string(), "Navigasi", "alat tool suite semua", PaletteAction::OpenToolSuite),
            ("Mode Baca Gelap (Toggle)".to_string(), "Tampilan", "dark night malam baca tema", PaletteAction::ToggleDarkReading),
            ("Reset Zoom 100%".to_string(), "Tampilan", "Ctrl+0 zoom reset 100", PaletteAction::ResetZoom),
            ("Fit Width (Paskan Lebar)".to_string(), "Tampilan", "fit width lebar zoom", PaletteAction::FitWidth),
            ("Fit Page (Paskan Halaman)".to_string(), "Tampilan", "fit page halaman zoom", PaletteAction::FitPage),
        ];
        if has_doc {
            entries.extend([
                ("Simpan Perubahan".to_string(), "File", "Ctrl+S save simpan", PaletteAction::Save),
                ("Simpan Sebagai...".to_string(), "File", "Ctrl+Shift+S save as simpan", PaletteAction::SaveAs),
                ("Cetak Dokumen".to_string(), "File", "Ctrl+P print cetak", PaletteAction::Print),
                ("Cari Teks di Dokumen".to_string(), "Navigasi", "Ctrl+F find search cari", PaletteAction::Find),
                ("Loncat ke Nomor Halaman".to_string(), "Navigasi", "Ctrl+G goto jump halaman", PaletteAction::GoToPage),
                ("Organize Pages (Grid Halaman)".to_string(), "Halaman", "organize grid urut putar hapus", PaletteAction::OpenOrganizer),
            ]);
        }
        for (id, title, cat, tags) in crate::stirling_ui::all_tool_entries() {
            entries.push((title.to_string(), cat, tags, PaletteAction::OpenTool(id)));
        }

        let query = self.command_palette_query.trim().to_lowercase();
        let filtered: Vec<_> = entries
            .into_iter()
            .filter(|(title, cat, tags, _)| {
                if query.is_empty() {
                    return true;
                }
                title.to_lowercase().contains(&query)
                    || cat.to_lowercase().contains(&query)
                    || tags.to_lowercase().contains(&query)
            })
            .collect();

        let mut chosen: Option<PaletteAction> = None;
        let mut keep_open = true;

        egui::Window::new("Command Palette (Ctrl+K)")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 90.0))
            .fixed_size(Vec2::new(540.0, 420.0))
            .open(&mut keep_open)
            .show(ctx, |ui| {
                let resp = ui.add_sized(
                    [ui.available_width(), 32.0],
                    egui::TextEdit::singleline(&mut self.command_palette_query)
                        .hint_text("Ketik perintah atau nama alat (mis. pdf/a, a11y, split, dark, print)..."),
                );
                if self.focus_command_palette {
                    resp.request_focus();
                    self.focus_command_palette = false;
                }
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter && !filtered.is_empty() {
                    chosen = Some(filtered[0].3.clone());
                }

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                egui::ScrollArea::vertical()
                    .max_height(330.0)
                    .show(ui, |ui| {
                        if filtered.is_empty() {
                            ui.label(
                                egui::RichText::new("Tidak ada perintah atau alat yang cocok.")
                                    .color(Color32::from_rgb(160, 170, 185)),
                            );
                        }
                        for (idx, (title, cat, _tags, act)) in filtered.iter().enumerate() {
                            let is_first = idx == 0 && !query.is_empty();
                            let fill = if is_first {
                                Color32::from_rgb(35, 58, 95)
                            } else {
                                Color32::from_rgb(30, 34, 42)
                            };
                            let frame = egui::Frame::none()
                                .fill(fill)
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::symmetric(10.0, 7.0));
                            let inner = frame.show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(title).strong().size(13.0));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(
                                            egui::RichText::new(*cat)
                                                .size(11.0)
                                                .color(Color32::from_rgb(145, 165, 195)),
                                        );
                                    });
                                });
                            });
                            if inner.response.interact(egui::Sense::click()).clicked() {
                                chosen = Some(act.clone());
                            }
                            ui.add_space(3.0);
                        }
                    });
            });

        if !keep_open {
            self.show_command_palette = false;
        }
        if let Some(action) = chosen {
            self.show_command_palette = false;
            match action {
                PaletteAction::Open => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("PDF Documents", &["pdf"])
                        .pick_file()
                    {
                        self.request_open_file(path);
                    }
                }
                PaletteAction::Save => {
                    self.save_current_document();
                }
                PaletteAction::SaveAs => {
                    self.save_current_document_as();
                }
                PaletteAction::Print => {
                    self.trigger_print();
                }
                PaletteAction::Find => {
                    self.show_search_bar = true;
                    self.focus_search_input = true;
                }
                PaletteAction::GoToPage => {
                    self.goto_page_input = self.current_page.to_string();
                    self.active_modal = AppModal::GoToPage;
                }
                PaletteAction::ToggleDarkReading => {
                    self.dark_mode_reading = !self.dark_mode_reading;
                    self.config.dark_reading = self.dark_mode_reading;
                    self.config.save();
                }
                PaletteAction::FitWidth => {
                    let avail_w = (self.last_viewport_size.x - 110.0).max(300.0);
                    self.zoom = (avail_w / 650.0).clamp(0.25, 4.0);
                }
                PaletteAction::FitPage => {
                    let avail_h = (self.last_viewport_size.y - 40.0).max(300.0);
                    let page_h_at_1x = 650.0 / 0.7071;
                    self.zoom = (avail_h / page_h_at_1x).clamp(0.25, 4.0);
                }
                PaletteAction::ResetZoom => {
                    self.zoom = 1.0;
                }
                PaletteAction::OpenOrganizer => {
                    self.view_mode = ViewMode::PageOrganizerGrid;
                }
                PaletteAction::OpenToolSuite => {
                    self.stirling_suite.selected_tool = None;
                    self.view_mode = ViewMode::ToolSuite;
                }
                PaletteAction::OpenTool(tool_id) => {
                    self.stirling_suite.selected_tool = Some(tool_id);
                    self.view_mode = ViewMode::ToolSuite;
                }
            }
        }
    }

    fn render_app_modals(&mut self, ctx: &egui::Context) {
        // Watermark Modal (supports in-place apply or Save As)
        if self.watermark_modal_open {
            let mut open = true;
            egui::Window::new("💧 Add Watermark (Cap Air Dokumen)")
                .open(&mut open)
                .resizable(false)
                .default_width(400.0)
                .show(ctx, |ui| {
                    if let Some(doc) = &self.loaded_doc {
                        let doc_path = doc.path.clone();
                        ui.label("Tambahkan teks cap air diagonal transparan di seluruh halaman:");
                        ui.add_space(6.0);
                        ui.text_edit_singleline(&mut self.watermark_text);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let can_wm = !self.watermark_text.trim().is_empty();
                            let apply_btn = egui::Button::new(
                                egui::RichText::new("⚡ Terapkan Langsung ke Dokumen Ini")
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(13, 110, 253));
                            if ui.add_enabled(can_wm, apply_btn).clicked() {
                                match PdfToolkit::add_text_watermark(
                                    &doc_path,
                                    &self.watermark_text,
                                    &doc_path,
                                ) {
                                    Ok(stats) => {
                                        self.open_file(doc_path.clone());
                                        self.status_message = format!(
                                            "✓ Watermark berhasil diterapkan pada {} halaman!",
                                            stats.pages_processed
                                        );
                                        self.watermark_modal_open = false;
                                    }
                                    Err(e) => self.status_message = format!("Gagal: {}", e),
                                }
                            }
                            if ui
                                .add_enabled(
                                    can_wm,
                                    egui::Button::new("Simpan Sebagai Berkas Baru..."),
                                )
                                .clicked()
                            {
                                if let Some(save_path) = rfd::FileDialog::new()
                                    .set_file_name("watermarked_document.pdf")
                                    .save_file()
                                {
                                    match PdfToolkit::add_text_watermark(
                                        &doc_path,
                                        &self.watermark_text,
                                        &save_path,
                                    ) {
                                        Ok(stats) => {
                                            self.open_file(save_path);
                                            self.status_message = format!(
                                                "✓ Watermark disimpan ({} halaman)!",
                                                stats.pages_processed
                                            );
                                            self.watermark_modal_open = false;
                                        }
                                        Err(e) => self.status_message = format!("Gagal: {}", e),
                                    }
                                }
                            }
                        });
                    } else {
                        ui.label("Buka dokumen PDF terlebih dahulu.");
                    }
                });
            if !open {
                self.watermark_modal_open = false;
            }
        }

        match self.active_modal {
            AppModal::None => {}
            AppModal::Password => {
                let mut open = true;
                egui::Window::new("🔒 Dokumen Dilindungi Kata Sandi")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(380.0)
                    .show(ctx, |ui| {
                        let fname = self
                            .pending_open_path
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default();
                        ui.label(format!(
                            "Masukkan kata sandi untuk membuka '{}':",
                            fname
                        ));
                        ui.add_space(6.0);
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.password_input)
                                .password(true)
                                .hint_text("Kata sandi PDF"),
                        );
                        if let Some(err) = &self.password_error {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(err)
                                    .size(11.5)
                                    .color(Color32::from_rgb(255, 100, 100)),
                            );
                        }
                        ui.add_space(10.0);
                        let enter_pressed =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.horizontal(|ui| {
                            let unlock_btn = egui::Button::new(
                                egui::RichText::new("🔓 Buka Kunci Dokumen")
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(13, 110, 253));
                            if ui.add(unlock_btn).clicked() || enter_pressed {
                                if let Some(path) = self.pending_open_path.clone() {
                                    let pw = self.password_input.clone();
                                    self.active_modal = AppModal::None;
                                    self.open_file_with_password(path, Some(&pw));
                                }
                            }
                            if ui.button("Batal").clicked() {
                                self.pending_open_path = None;
                                self.password_input.clear();
                                self.password_error = None;
                                self.active_modal = AppModal::None;
                            }
                        });
                    });
                if !open {
                    self.active_modal = AppModal::None;
                }
            }
            AppModal::UnsavedChanges => {
                egui::Window::new("⚠️ Perubahan Belum Disimpan")
                    .collapsible(false)
                    .resizable(false)
                    .default_width(400.0)
                    .show(ctx, |ui| {
                        ui.label(
                            "Dokumen ini memiliki anotasi atau perubahan halaman yang belum disimpan. Simpan perubahan sebelum melanjutkan?",
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let save_btn = egui::Button::new(
                                egui::RichText::new("💾 Simpan & Lanjutkan")
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(13, 110, 253));
                            if ui.add(save_btn).clicked() {
                                if self.save_current_document() {
                                    self.active_modal = AppModal::None;
                                    self.execute_pending_action();
                                }
                            }
                            if ui.button("🗑 Buang Perubahan").clicked() {
                                self.active_modal = AppModal::None;
                                self.execute_pending_action();
                            }
                            if ui.button("Batal").clicked() {
                                self.pending_action = None;
                                self.active_modal = AppModal::None;
                            }
                        });
                    });
            }
            AppModal::TextNoteInput => {
                let mut open = true;
                egui::Window::new("📝 Tambah Catatan Teks")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(360.0)
                    .show(ctx, |ui| {
                        ui.label("Ketik isi catatan yang akan ditempelkan pada halaman:");
                        ui.add_space(6.0);
                        let resp = ui.text_edit_singleline(&mut self.pending_note_text);
                        let enter =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let can_add = !self.pending_note_text.trim().is_empty();
                            if ui
                                .add_enabled(
                                    can_add,
                                    egui::Button::new("✓ Tempel Catatan"),
                                )
                                .clicked()
                                || (enter && can_add)
                            {
                                if let Some((orig_p, px, py)) = self.pending_note_pos.take() {
                                    self.annotations.push(Annotation {
                                        page: orig_p,
                                        tool: AnnotationTool::TextNote,
                                        points: vec![(px, py)],
                                        color_rgba: [255, 235, 120, 255],
                                        thickness: 1.0,
                                        text: Some(self.pending_note_text.trim().to_string()),
                                        rect_mode: false,
                                    });
                                    self.redo_stack.clear();
                                    self.status_message =
                                        "✓ Catatan ditambahkan. Tekan Ctrl+S untuk menyimpan ke PDF."
                                            .to_string();
                                }
                                self.pending_note_text.clear();
                                self.active_modal = AppModal::None;
                            }
                            if ui.button("Batal").clicked() {
                                self.pending_note_pos = None;
                                self.active_modal = AppModal::None;
                            }
                        });
                    });
                if !open {
                    self.active_modal = AppModal::None;
                }
            }
            AppModal::GoToPage => {
                let mut open = true;
                let total = self.active_page_count().max(1);
                egui::Window::new("🔢 Lompat ke Halaman (Ctrl+G)")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(300.0)
                    .show(ctx, |ui| {
                        ui.label(format!("Masukkan nomor halaman (1 - {}):", total));
                        let resp = ui.text_edit_singleline(&mut self.goto_page_input);
                        let enter =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(8.0);
                        if ui.button("Lompat").clicked() || enter {
                            if let Ok(p) = self.goto_page_input.trim().parse::<usize>() {
                                let target = p.clamp(1, total);
                                self.current_page = target;
                                self.scroll_to_page = Some(target);
                                self.active_modal = AppModal::None;
                            }
                        }
                    });
                if !open {
                    self.active_modal = AppModal::None;
                }
            }
            AppModal::CombineFiles => {
                let mut open = true;
                egui::Window::new("📑 Combine Files (PDF Merge)")
                    .open(&mut open)
                    .resizable(false)
                    .default_width(450.0)
                    .show(ctx, |ui| {
                        ui.label("Satukan beberapa dokumen PDF menjadi satu berkas berurutan.");
                        ui.add_space(8.0);
                        if ui.button("➕ Tambah Berkas PDF...").clicked() {
                            if let Some(files) = rfd::FileDialog::new()
                                .add_filter("PDF", &["pdf"])
                                .pick_files()
                            {
                                self.merge_file_list.extend(files);
                            }
                        }
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .max_height(200.0)
                            .show(ui, |ui| {
                                let mut to_remove = None;
                                for (idx, f) in self.merge_file_list.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.label(format!(
                                            "{}. {}",
                                            idx + 1,
                                            f.file_name().unwrap_or_default().to_string_lossy()
                                        ));
                                        if ui.small_button("✕").clicked() {
                                            to_remove = Some(idx);
                                        }
                                    });
                                }
                                if let Some(idx) = to_remove {
                                    self.merge_file_list.remove(idx);
                                }
                            });
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("Bersihkan").clicked() {
                                self.merge_file_list.clear();
                            }
                            let can_merge = self.merge_file_list.len() >= 2;
                            if ui
                                .add_enabled(
                                    can_merge,
                                    egui::Button::new("⚡ Gabungkan & Simpan PDF"),
                                )
                                .clicked()
                            {
                                if let Some(save_path) = rfd::FileDialog::new()
                                    .set_file_name("merged_document.pdf")
                                    .save_file()
                                {
                                    match PdfToolkit::merge(&self.merge_file_list, &save_path) {
                                        Ok(stats) => {
                                            self.status_message = format!(
                                                "✓ Berhasil menggabungkan {} halaman dalam {} ms!",
                                                stats.pages_processed, stats.duration_ms
                                            );
                                            self.open_file(save_path);
                                            self.active_modal = AppModal::None;
                                        }
                                        Err(e) => self.status_message = format!("Gagal: {}", e),
                                    }
                                }
                            }
                        });
                    });
                if !open {
                    self.active_modal = AppModal::None;
                }
            }
            AppModal::ExportPdf => {
                let mut open = true;
                egui::Window::new("📤 Export a PDF")
                    .open(&mut open)
                    .resizable(false)
                    .default_width(420.0)
                    .show(ctx, |ui| {
                        if let Some(doc) = &self.loaded_doc {
                            let doc_path = doc.path.clone();
                            ui.label(format!("Dokumen: {}", doc.metadata.title));
                            ui.add_space(10.0);
                            ui.group(|ui| {
                                ui.heading("1. Ekspor Halaman ke Gambar PNG (High-Res)");
                                ui.label(
                                    "Render setiap halaman PDF menjadi berkas PNG beresolusi tinggi.",
                                );
                                if let Some(pdfium) = &self.pdfium {
                                    if ui.button("🖼️ Pilih Folder & Ekspor PNG").clicked() {
                                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                            match PdfToolkit::export_pdf_to_images(
                                                &doc_path, &folder, pdfium,
                                            ) {
                                                Ok(stats) => {
                                                    self.status_message = format!(
                                                        "✓ Berhasil mengekspor {} halaman PNG ke {}!",
                                                        stats.pages_processed,
                                                        folder.display()
                                                    );
                                                    self.active_modal = AppModal::None;
                                                }
                                                Err(e) => {
                                                    self.status_message = format!("Gagal: {}", e)
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    ui.label("Engine PDFium diperlukan.");
                                }
                            });
                            ui.add_space(10.0);
                            ui.group(|ui| {
                                ui.heading("2. Ekspor Seluruh Teks ke TXT");
                                ui.label("Simpan seluruh teks dari dokumen PDF ke berkas (.txt).");
                                if ui.button("📄 Simpan ke TXT...").clicked() {
                                    if let Some(save_path) = rfd::FileDialog::new()
                                        .set_file_name("extracted_text.txt")
                                        .save_file()
                                    {
                                        match PdfToolkit::extract_all_text(&doc_path, &save_path) {
                                            Ok(stats) => {
                                                self.status_message = format!(
                                                    "✓ Berhasil mengekstrak teks {} halaman!",
                                                    stats.pages_processed
                                                );
                                                self.active_modal = AppModal::None;
                                            }
                                            Err(e) => self.status_message = format!("Gagal: {}", e),
                                        }
                                    }
                                }
                            });
                        } else {
                            ui.label("Buka dokumen PDF terlebih dahulu untuk mengekspor.");
                        }
                    });
                if !open {
                    self.active_modal = AppModal::None;
                }
            }
            AppModal::CreatePdf => {
                let mut open = true;
                egui::Window::new("📄 Create a PDF from Images")
                    .open(&mut open)
                    .resizable(false)
                    .default_width(450.0)
                    .show(ctx, |ui| {
                        ui.label("Ubah foto atau gambar (JPG, PNG) menjadi dokumen PDF baru.");
                        ui.add_space(8.0);
                        if ui.button("➕ Tambah Gambar...").clicked() {
                            if let Some(files) = rfd::FileDialog::new()
                                .add_filter("Images", &["jpg", "jpeg", "png"])
                                .pick_files()
                            {
                                self.img_to_pdf_list.extend(files);
                            }
                        }
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .max_height(180.0)
                            .show(ui, |ui| {
                                let mut to_remove = None;
                                for (idx, f) in self.img_to_pdf_list.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.label(format!(
                                            "{}. {}",
                                            idx + 1,
                                            f.file_name().unwrap_or_default().to_string_lossy()
                                        ));
                                        if ui.small_button("✕").clicked() {
                                            to_remove = Some(idx);
                                        }
                                    });
                                }
                                if let Some(idx) = to_remove {
                                    self.img_to_pdf_list.remove(idx);
                                }
                            });
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("Bersihkan").clicked() {
                                self.img_to_pdf_list.clear();
                            }
                            let can_create = !self.img_to_pdf_list.is_empty();
                            if ui
                                .add_enabled(
                                    can_create,
                                    egui::Button::new("⚡ Buat PDF Baru"),
                                )
                                .clicked()
                            {
                                if let Some(save_path) = rfd::FileDialog::new()
                                    .set_file_name("created_document.pdf")
                                    .save_file()
                                {
                                    match PdfToolkit::images_to_pdf(
                                        &self.img_to_pdf_list,
                                        &save_path,
                                    ) {
                                        Ok(stats) => {
                                            self.status_message = format!(
                                                "✓ Berhasil membuat PDF dari {} gambar!",
                                                stats.pages_processed
                                            );
                                            self.img_to_pdf_list.clear();
                                            self.open_file(save_path);
                                            self.active_modal = AppModal::None;
                                        }
                                        Err(e) => self.status_message = format!("Gagal: {}", e),
                                    }
                                }
                            }
                        });
                    });
                if !open {
                    self.active_modal = AppModal::None;
                }
            }
            AppModal::CompressPdf => {
                let mut open = true;
                egui::Window::new("🗜️ Compress a PDF (Stream Optimizer)")
                    .open(&mut open)
                    .resizable(false)
                    .default_width(410.0)
                    .show(ctx, |ui| {
                        if let Some(doc) = &self.loaded_doc {
                            let doc_path = doc.path.clone();
                            ui.label(format!(
                                "Ukuran berkas saat ini: {:.2} KB",
                                doc.metadata.file_size_bytes as f64 / 1024.0
                            ));
                            ui.add_space(6.0);
                            ui.label(
                                "Menghapus objek yatim (orphaned objects) dan memampatkan ulang seluruh stream PDF.",
                            );
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                let in_place_btn = egui::Button::new(
                                    egui::RichText::new("⚡ Optimasi Berkas Ini Langsung")
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(13, 110, 253));
                                if ui.add(in_place_btn).clicked() {
                                    match PdfToolkit::compress_pdf(&doc_path, &doc_path) {
                                        Ok(stats) => {
                                            let saved_pct = (1.0
                                                - (stats.output_size_bytes as f64
                                                    / stats.original_size_bytes.max(1) as f64))
                                                * 100.0;
                                            self.open_file(doc_path.clone());
                                            self.status_message = format!(
                                                "✓ Optimasi selesai! Ukuran baru {:.1} KB (Hemat {:.1}%)",
                                                stats.output_size_bytes as f64 / 1024.0,
                                                saved_pct.max(0.0)
                                            );
                                            self.active_modal = AppModal::None;
                                        }
                                        Err(e) => self.status_message = format!("Gagal: {}", e),
                                    }
                                }
                                if ui.button("Simpan Sebagai...").clicked() {
                                    if let Some(save_path) = rfd::FileDialog::new()
                                        .set_file_name("compressed_document.pdf")
                                        .save_file()
                                    {
                                        match PdfToolkit::compress_pdf(&doc_path, &save_path) {
                                            Ok(stats) => {
                                                self.open_file(save_path);
                                                self.status_message = format!(
                                                    "✓ Kompresi selesai dalam {} ms!",
                                                    stats.duration_ms
                                                );
                                                self.active_modal = AppModal::None;
                                            }
                                            Err(e) => self.status_message = format!("Gagal: {}", e),
                                        }
                                    }
                                }
                            });
                        } else {
                            ui.label("Buka dokumen PDF terlebih dahulu.");
                        }
                    });
                if !open {
                    self.active_modal = AppModal::None;
                }
            }
            AppModal::ProtectPdf => {
                let mut open = true;
                egui::Window::new("🛡️ Protect a PDF (Enkripsi Dokumen Lokal)")
                    .open(&mut open)
                    .resizable(false)
                    .default_width(420.0)
                    .show(ctx, |ui| {
                        if let Some(doc) = &self.loaded_doc {
                            let doc_path = doc.path.clone();
                            let open_pw = doc.open_password.clone();
                            ui.label(format!("Dokumen: {}", doc.metadata.title));
                            ui.add_space(6.0);
                            ui.label("Kata Sandi Membuka Dokumen (User Password):");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.protect_password)
                                    .password(true)
                                    .hint_text("Wajib diisi untuk mengunci PDF"),
                            );
                            ui.add_space(6.0);
                            ui.label("Kata Sandi Pemilik / Izin (Owner Password - Opsional):");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.protect_owner_password)
                                    .password(true)
                                    .hint_text("Kosongkan untuk otomatis"),
                            );
                            ui.add_space(8.0);
                            ui.separator();
                            ui.label(egui::RichText::new("Izin Dokumen (Permissions):").strong());
                            ui.checkbox(&mut self.protect_permissions.print, "Izinkan Mencetak (Print)");
                            ui.checkbox(
                                &mut self.protect_permissions.copy,
                                "Izinkan Menyalin Teks (Copy)",
                            );
                            ui.checkbox(
                                &mut self.protect_permissions.modify,
                                "Izinkan Mengubah Halaman (Modify)",
                            );
                            ui.checkbox(
                                &mut self.protect_permissions.annotate,
                                "Izinkan Anotasi & Tanda Tangan",
                            );
                            ui.add_space(10.0);

                            let can_protect = !self.protect_password.trim().is_empty();
                            ui.horizontal(|ui| {
                                let lock_in_place = egui::Button::new(
                                    egui::RichText::new("🔒 Kunci Dokumen Ini Langsung")
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(0, 150, 136));
                                if ui.add_enabled(can_protect, lock_in_place).clicked() {
                                    let pw = self.protect_password.clone();
                                    let owner = self.protect_owner_password.clone();
                                    match PdfToolkit::protect_pdf(
                                        &doc_path,
                                        open_pw.as_deref(),
                                        &pw,
                                        &owner,
                                        self.protect_permissions,
                                        &doc_path,
                                    ) {
                                        Ok(_) => {
                                            self.protect_password.clear();
                                            self.protect_owner_password.clear();
                                            self.active_modal = AppModal::None;
                                            self.open_file_with_password(doc_path.clone(), Some(&pw));
                                            self.status_message =
                                                "✓ Dokumen berhasil dienkripsi dengan kata sandi (Standard Security Handler 128-bit)!"
                                                    .to_string();
                                        }
                                        Err(e) => self.status_message = format!("Gagal: {}", e),
                                    }
                                }

                                if ui
                                    .add_enabled(
                                        can_protect,
                                        egui::Button::new("Simpan Sebagai Berkas Baru..."),
                                    )
                                    .clicked()
                                {
                                    if let Some(save_path) = rfd::FileDialog::new()
                                        .set_file_name("protected_document.pdf")
                                        .save_file()
                                    {
                                        let pw = self.protect_password.clone();
                                        let owner = self.protect_owner_password.clone();
                                        match PdfToolkit::protect_pdf(
                                            &doc_path,
                                            open_pw.as_deref(),
                                            &pw,
                                            &owner,
                                            self.protect_permissions,
                                            &save_path,
                                        ) {
                                            Ok(_) => {
                                                self.protect_password.clear();
                                                self.protect_owner_password.clear();
                                                self.active_modal = AppModal::None;
                                                self.open_file_with_password(save_path, Some(&pw));
                                                self.status_message =
                                                    "✓ Dokumen terenkripsi berhasil disimpan!"
                                                        .to_string();
                                            }
                                            Err(e) => self.status_message = format!("Gagal: {}", e),
                                        }
                                    }
                                }
                            });
                        } else {
                            ui.label("Buka dokumen PDF terlebih dahulu.");
                        }
                    });
                if !open {
                    self.active_modal = AppModal::None;
                }
            }
            AppModal::Summary => {
                let mut open = true;
                egui::Window::new("📊 Statistik & Ringkasan Dokumen")
                    .open(&mut open)
                    .resizable(true)
                    .default_width(450.0)
                    .show(ctx, |ui| {
                        if let Some(doc) = &self.loaded_doc {
                            ui.heading(&doc.metadata.title);
                            ui.add_space(4.0);
                            ui.label(format!("Total Halaman: {}", doc.metadata.page_count));
                            ui.label(format!(
                                "Ukuran Berkas: {:.2} MB",
                                doc.metadata.file_size_bytes as f64 / 1048576.0
                            ));

                            let mut total_words = 0;
                            for p in 1..=doc.metadata.page_count {
                                let txt = self
                                    .page_text_cache
                                    .entry(p)
                                    .or_insert_with(|| doc.get_page_text(p));
                                total_words += txt.split_whitespace().count();
                            }
                            ui.label(format!("Perkiraan Jumlah Kata: ~{} kata", total_words));
                            ui.label(format!(
                                "Perkiraan Waktu Membaca: ~{} menit",
                                (total_words / 200).max(1)
                            ));
                            ui.separator();
                            ui.label(
                                egui::RichText::new("Pratinjau Teks Halaman Aktif:").strong(),
                            );
                            egui::ScrollArea::vertical()
                                .max_height(200.0)
                                .show(ui, |ui| {
                                    ui.label(&self.current_page_text);
                                });
                        } else {
                            ui.label("Buka dokumen PDF terlebih dahulu.");
                        }
                    });
                if !open {
                    self.active_modal = AppModal::None;
                }
            }
            AppModal::DocumentProperties => {
                let mut open = true;
                egui::Window::new("ℹ️ Properti & Metadata Dokumen")
                    .open(&mut open)
                    .resizable(false)
                    .default_width(420.0)
                    .show(ctx, |ui| {
                        if let Some(doc) = &self.loaded_doc {
                            let (pw, ph) = doc.get_page_size_pts(self.display_to_orig_page(self.current_page));
                            ui.label(format!("Judul: {}", doc.metadata.title));
                            ui.label(format!(
                                "Penulis: {}",
                                if doc.metadata.author.is_empty() {
                                    "-"
                                } else {
                                    &doc.metadata.author
                                }
                            ));
                            ui.label(format!(
                                "Subjek: {}",
                                if doc.metadata.subject.is_empty() {
                                    "-"
                                } else {
                                    &doc.metadata.subject
                                }
                            ));
                            ui.label(format!(
                                "Aplikasi Pembuat: {}",
                                if doc.metadata.creator.is_empty() {
                                    "-"
                                } else {
                                    &doc.metadata.creator
                                }
                            ));
                            ui.label(format!(
                                "PDF Producer: {}",
                                if doc.metadata.producer.is_empty() {
                                    "-"
                                } else {
                                    &doc.metadata.producer
                                }
                            ));
                            ui.separator();
                            ui.label(format!("Total Halaman: {}", doc.metadata.page_count));
                            ui.label(format!(
                                "Ukuran Halaman Saat Ini: {:.0} × {:.0} pt ({:.1} × {:.1} mm)",
                                pw,
                                ph,
                                pw * 0.3528,
                                ph * 0.3528
                            ));
                            ui.label(format!(
                                "Status Keamanan: {}",
                                if doc.is_encrypted {
                                    "🔒 Terenkripsi (Password Protected)"
                                } else {
                                    "🔓 Tidak Terkunci"
                                }
                            ));
                            ui.label(format!(
                                "Ukuran Berkas: {:.2} MB ({} bytes)",
                                doc.metadata.file_size_bytes as f64 / 1048576.0,
                                doc.metadata.file_size_bytes
                            ));
                            ui.label(format!("Lokasi Berkas: {}", doc.path.display()));
                            ui.separator();
                            if ui.button("Tutup").clicked() {
                                self.active_modal = AppModal::None;
                            }
                        }
                    });
                if !open {
                    self.active_modal = AppModal::None;
                }
            }
        }

        self.render_search_popup(ctx);

        // Periodic idle memory trim: cleans up discarded GPU textures and heap fragments
        self.frames_since_trim += 1;
        if self.frames_since_trim >= 120 {
            self.frames_since_trim = 0;
            trim_process_working_set();
        }
    }
}

fn is_safe_external_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
}

fn open_external_url(url: &str) {
    let url = url.trim();
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

fn reveal_in_file_manager(path: &std::path::Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer")
            .args(["/select,", &path.to_string_lossy()])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(abs)
            .spawn();
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Some(dir) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
        }
    }
}

#[cfg(target_os = "macos")]
const MACOS_OCR_JXA: &str = r#"
ObjC.import("Vision");
ObjC.import("AppKit");
function run(argv) {
  var path = argv[0];
  var rep = $.NSBitmapImageRep.imageRepWithContentsOfFile(path);
  if (!rep || rep.isNil()) return "{}";
  var w = Number(rep.pixelsWide);
  var h = Number(rep.pixelsHigh);
  var req = $.VNRecognizeTextRequest.alloc.init;
  req.recognitionLevel = $.VNRequestTextRecognitionLevelAccurate;
  req.usesLanguageCorrection = true;
  var handler = $.VNImageRequestHandler.alloc.initWithURLOptions(
    $.NSURL.fileURLWithPath(path),
    $.NSDictionary.dictionary
  );
  handler.performRequestsError($.NSArray.arrayWithObject(req), $());
  var obs = req.results;
  var lines = [];
  for (var i = 0; i < obs.count; i++) {
    var cands = obs.objectAtIndex(i).topCandidates(1);
    if (cands.count === 0) continue;
    var cand = cands.objectAtIndex(0);
    var lineStr = ObjC.unwrap(cand.string);
    var words = [];
    var re = /\S+/g, m;
    while ((m = re.exec(lineStr)) !== null) {
      var boxObj = cand.boundingBoxForRangeError({location: m.index, length: m[0].length}, $());
      var b = (boxObj && !boxObj.isNil()) ? boxObj.boundingBox : obs.objectAtIndex(i).boundingBox;
      words.push({
        text: m[0],
        x: b.origin.x * w,
        y: (1.0 - b.origin.y - b.size.height) * h,
        w: b.size.width * w,
        h: b.size.height * h
      });
    }
    if (words.length > 0) lines.push({ text: lineStr, words: words });
  }
  return JSON.stringify({ width: w, height: h, lines: lines });
}
"#;

fn run_platform_ocr_json(img_path: &std::path::Path) -> Option<String> {
    #[cfg(windows)]
    {
        let script_path = std::env::temp_dir().join("rustpdf_ocr_engine.ps1");
        if !script_path.exists() {
            let script_content = include_str!("../ocr_engine.ps1");
            let _ = std::fs::write(&script_path, script_content);
        }
        let output = std::process::Command::new("powershell")
            .args([
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                &script_path.to_string_lossy(),
                "-ImagePath",
                &img_path.to_string_lossy(),
            ])
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    }
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("osascript")
            .args([
                "-l",
                "JavaScript",
                "-e",
                MACOS_OCR_JXA,
                &img_path.to_string_lossy(),
            ])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = img_path;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_url_validation_allows_web_and_mailto_only() {
        assert!(is_safe_external_url("https://example.com/a?b=1"));
        assert!(is_safe_external_url("HTTP://example.com"));
        assert!(is_safe_external_url("mailto:user@example.com"));
        assert!(!is_safe_external_url("file:///Applications/Calculator.app"));
        assert!(!is_safe_external_url("-a Calculator"));
        assert!(!is_safe_external_url("javascript:alert(1)"));
        assert!(!is_safe_external_url("https://example.com\nfoo"));
        assert!(!is_safe_external_url(""));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_pdfium_binds_and_renders_page() {
        let Some(pdfium) = bind_pdfium_library() else {
            return; // skip on fresh checkouts without libpdfium.dylib
        };
        let tmp = std::env::temp_dir().join(format!("rustpdf_macos_test_{}.pdf", std::process::id()));
        crate::stirling_tools::text_or_markdown_to_pdf("# Hello macOS\n\nPDFium smoke test.", "Test", &tmp)
            .expect("generate test PDF");
        let doc = pdfium
            .load_pdf_from_file(&tmp, None)
            .expect("PDFium loads generated PDF");
        assert_eq!(doc.pages().len(), 1);
        let page = doc.pages().get(0).unwrap();
        let bmp = page
            .render_with_config(&PdfRenderConfig::new().set_target_width(400))
            .expect("PDFium renders page");
        assert_eq!(bmp.width(), 400);
        let _ = std::fs::remove_file(&tmp);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_vision_ocr_extracts_text_and_bounds() {
        let icon_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/app_icon.png");
        let json = run_platform_ocr_json(&icon_path).expect("Vision OCR returns output");
        let parsed: OcrOutput = serde_json::from_str(&json).expect("valid OcrOutput JSON");
        assert!(parsed.width > 0.0 && parsed.height > 0.0);
        let all_words: Vec<&str> = parsed
            .lines
            .iter()
            .flat_map(|l| l.words.iter().map(|w| w.text.as_str()))
            .collect();
        assert!(
            all_words.iter().any(|w| w.contains("PDF")),
            "expected 'PDF' in OCR words, got {:?}",
            all_words
        );
    }
}
