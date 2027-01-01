//! Stirling-PDF 2.0 inspired two-level native Tool Suite UI:
//! 1. Clean minimalist card grid (icon badge + tool title + category tag only)
//! 2. Dedicated execution page per selected tool (full description, options,
//!    target picker, primary execute button, and result banner).

use crate::audit::{self, AuditItem, AuditStatus, DocumentInspection};
use crate::pipeline::{self, PipelineConfig, PipelineRunReport, PipelineStep};
use crate::stirling_tools::{
    self, CompressLevel, CropMarginsMm, MetadataEdit, NupLayout, PageNumPosition,
    PageNumberConfig, PdfCompareReport, SanitizeOptions, StandardPageSize,
};
use crate::toolkit::PdfToolkit;
use eframe::egui::{self, Color32, Rounding, Sense, Stroke, Vec2};
use pdfium_render::prelude::Pdfium;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuiteCategory {
    All,
    Pages,
    Convert,
    Security,
    Optimize,
    Pipeline,
}

impl SuiteCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Semua Alat",
            Self::Pages => "Halaman & Layout",
            Self::Convert => "Konversi & Ekstrak",
            Self::Security => "Keamanan & Privasi",
            Self::Optimize => "Optimasi & Perbaikan",
            Self::Pipeline => "Pipeline Otomatis",
        }
    }

    pub fn accent(self) -> Color32 {
        match self {
            Self::All => Color32::from_rgb(13, 110, 253),
            Self::Pages => Color32::from_rgb(56, 132, 244),
            Self::Convert => Color32::from_rgb(16, 163, 148),
            Self::Security => Color32::from_rgb(214, 65, 97),
            Self::Optimize => Color32::from_rgb(230, 138, 25),
            Self::Pipeline => Color32::from_rgb(142, 84, 233),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StirlingToolId {
    MergePdf,
    SplitRange,
    BurstPages,
    RemoveAndReverse,
    PageNumbersAndHeader,
    CropMargins,
    ResizePaper,
    NupLayout,
    OverlayPdf,
    ImagesToPdf,
    PdfToGrayscale,
    PdfToMarkdownHtml,
    MarkdownToPdf,
    ExtractImages,
    ComparePdfs,
    SanitizePdf,
    UnlockAndFlatten,
    EditMetadata,
    AutoRedact,
    CompressPdf,
    RepairPdf,
    PdfInspectorAndPdfA,
    AccessibilityAudit,
    BatchPipeline,
}

/// Public summary of every tool in the Tool Suite (used by the Ctrl+K Command Palette).
pub fn all_tool_entries() -> Vec<(StirlingToolId, &'static str, &'static str, &'static str)> {
    TOOLS
        .iter()
        .map(|t| (t.id, t.title, t.category.label(), t.search_tags))
        .collect()
}

struct ToolMeta {
    id: StirlingToolId,
    badge: &'static str,
    title: &'static str,
    category: SuiteCategory,
    description: &'static str,
    needs_input_pdf: bool,
    search_tags: &'static str,
}

const TOOLS: &[ToolMeta] = &[
    // --- Halaman & Layout ---
    ToolMeta {
        id: StirlingToolId::MergePdf,
        badge: "MG",
        title: "Gabung PDF (Merge)",
        category: SuiteCategory::Pages,
        description: "Satukan beberapa berkas PDF menjadi satu dokumen utuh sesuai urutan yang kamu pilih tanpa merusak font atau ukuran halaman.",
        needs_input_pdf: false,
        search_tags: "gabung merge combine satukan pdf",
    },
    ToolMeta {
        id: StirlingToolId::SplitRange,
        badge: "SP",
        title: "Split & Ekstrak Halaman",
        category: SuiteCategory::Pages,
        description: "Ambil halaman tertentu menggunakan ekspresi fleksibel seperti '1-3, 5, 8-end', 'odd' (ganjil), 'even' (genap), atau 'reverse' ke dalam satu PDF baru.",
        needs_input_pdf: true,
        search_tags: "split ekstrak pisah halaman range odd even",
    },
    ToolMeta {
        id: StirlingToolId::BurstPages,
        badge: "/N",
        title: "Pecah Tiap N Halaman",
        category: SuiteCategory::Pages,
        description: "Pecah otomatis satu PDF panjang menjadi banyak berkas terpisah setiap N halaman (misal N=1 untuk memisahkan semua halaman satu per satu ke folder).",
        needs_input_pdf: true,
        search_tags: "pecah burst split per halaman folder",
    },
    ToolMeta {
        id: StirlingToolId::RemoveAndReverse,
        badge: "RM",
        title: "Hapus & Balik Halaman",
        category: SuiteCategory::Pages,
        description: "Hapus nomor halaman tertentu (mis. '2, 4-6'), deteksi & buang halaman kosong secara otomatis, atau balik urutan halaman (N ke 1) untuk hasil scanner terbalik.",
        needs_input_pdf: true,
        search_tags: "hapus remove blank kosong balik reverse urutan",
    },
    ToolMeta {
        id: StirlingToolId::PageNumbersAndHeader,
        badge: "#1",
        title: "Nomor Halaman & Header",
        category: SuiteCategory::Pages,
        description: "Tambahkan nomor halaman otomatis (format '{n} / {total}' di 6 pilihan posisi) serta teks Header dan Footer rapi pada seluruh halaman dokumen.",
        needs_input_pdf: true,
        search_tags: "nomor halaman page numbers header footer stamp",
    },
    ToolMeta {
        id: StirlingToolId::CropMargins,
        badge: "CR",
        title: "Crop Margin Halaman",
        category: SuiteCategory::Pages,
        description: "Potong pinggiran putih/margin berlebih pada sisi atas, bawah, kiri, dan kanan (dalam milimeter) untuk seluruh atau sebagian halaman.",
        needs_input_pdf: true,
        search_tags: "crop potong margin pinggiran",
    },
    ToolMeta {
        id: StirlingToolId::ResizePaper,
        badge: "A4",
        title: "Standarisasi Ukuran Kertas",
        category: SuiteCategory::Pages,
        description: "Seragamkan seluruh halaman PDF yang ukurannya campur aduk ke standar A4, Letter, Legal, A5, atau A3 sambil menjaga rasio aspek secara proporsional.",
        needs_input_pdf: true,
        search_tags: "resize ukuran kertas a4 letter legal a5 a3 standar",
    },
    ToolMeta {
        id: StirlingToolId::NupLayout,
        badge: "2x",
        title: "Multi-Halaman (2-in-1 / 4-in-1)",
        category: SuiteCategory::Pages,
        description: "Susun 2 halaman (landscape) atau 4 halaman (grid 2x2) dalam satu lembar A4 agar lebih hemat kertas saat mencetak slide atau handout.",
        needs_input_pdf: true,
        search_tags: "nup 2-in-1 4-in-1 multi halaman cetak handout",
    },
    ToolMeta {
        id: StirlingToolId::OverlayPdf,
        badge: "OV",
        title: "Overlay / Kop Surat PDF",
        category: SuiteCategory::Pages,
        description: "Tempelkan halaman 1 dari PDF template (seperti kop surat, bingkai, atau stempel vektor) ke atas seluruh halaman dokumen PDF target.",
        needs_input_pdf: true,
        search_tags: "overlay kop surat template stempel letterhead",
    },
    // --- Konversi & Ekstrak ---
    ToolMeta {
        id: StirlingToolId::ImagesToPdf,
        badge: "IM",
        title: "Gambar ke PDF",
        category: SuiteCategory::Convert,
        description: "Kumpulkan satu atau banyak file gambar (JPG / PNG) lalu gabungkan menjadi satu dokumen PDF rapi sesuai urutan.",
        needs_input_pdf: false,
        search_tags: "gambar image jpg png ke pdf buat create",
    },
    ToolMeta {
        id: StirlingToolId::PdfToGrayscale,
        badge: "BW",
        title: "PDF ke Hitam Putih",
        category: SuiteCategory::Convert,
        description: "Konversi seluruh halaman berwarna menjadi Grayscale (Hitam Putih) yang tajam untuk menghemat tinta cetak dan memperkecil ukuran dokumen.",
        needs_input_pdf: true,
        search_tags: "grayscale hitam putih black white cetak hemat tinta",
    },
    ToolMeta {
        id: StirlingToolId::PdfToMarkdownHtml,
        badge: "MD",
        title: "PDF ke Markdown / HTML",
        category: SuiteCategory::Convert,
        description: "Ekstrak seluruh teks dokumen PDF halaman demi halaman menjadi berkas Markdown (.md) atau halaman web HTML (.html) mandiri.",
        needs_input_pdf: true,
        search_tags: "export konversi markdown md html web teks",
    },
    ToolMeta {
        id: StirlingToolId::MarkdownToPdf,
        badge: "TX",
        title: "Markdown / Teks ke PDF",
        category: SuiteCategory::Convert,
        description: "Ubah catatan Markdown (# heading, bullet list) atau teks biasa langsung menjadi dokumen PDF A4 multi-halaman secara native tanpa LibreOffice.",
        needs_input_pdf: false,
        search_tags: "markdown teks text ke pdf buat catatan dokumen",
    },
    ToolMeta {
        id: StirlingToolId::ExtractImages,
        badge: "EX",
        title: "Ekstrak Gambar dari PDF",
        category: SuiteCategory::Convert,
        description: "Ambil seluruh aset gambar (JPEG / PNG) yang tertanam langsung di dalam struktur berkas PDF dan simpan ke folder pilihanmu.",
        needs_input_pdf: true,
        search_tags: "ekstrak gambar image extract foto aset",
    },
    ToolMeta {
        id: StirlingToolId::ComparePdfs,
        badge: "DF",
        title: "Bandingkan 2 PDF (Diff)",
        category: SuiteCategory::Convert,
        description: "Bandingkan dua versi dokumen PDF halaman demi halaman untuk menemukan baris teks yang ditambahkan atau dihapus.",
        needs_input_pdf: false,
        search_tags: "compare bandingkan diff perbedaan dua revisi",
    },
    // --- Keamanan & Privasi ---
    ToolMeta {
        id: StirlingToolId::SanitizePdf,
        badge: "SN",
        title: "Sanitize PDF (Privasi)",
        category: SuiteCategory::Security,
        description: "Bersihkan elemen berisiko & jejak pribadi: hapus JavaScript tertanam, auto-run OpenAction, tautan eksternal, lampiran tersembunyi, dan metadata.",
        needs_input_pdf: true,
        search_tags: "sanitize privasi keamanan javascript js bersihkan metadata",
    },
    ToolMeta {
        id: StirlingToolId::UnlockAndFlatten,
        badge: "UL",
        title: "Unlock & Flatten PDF",
        category: SuiteCategory::Security,
        description: "Hapus proteksi kata sandi dari PDF yang kamu miliki, atau ratakan (Flatten) form interaktif & anotasi menjadi konten statis agar tidak bisa diubah.",
        needs_input_pdf: true,
        search_tags: "unlock buka kunci hapus password sandi flatten form",
    },
    ToolMeta {
        id: StirlingToolId::EditMetadata,
        badge: "MT",
        title: "Editor Metadata PDF",
        category: SuiteCategory::Security,
        description: "Ubah informasi dokumen (Title, Author, Subject, Keywords) atau bersihkan seluruh metadata /Info dan XMP sebelum dibagikan ke publik.",
        needs_input_pdf: true,
        search_tags: "metadata properti judul penulis author title strip",
    },
    ToolMeta {
        id: StirlingToolId::AutoRedact,
        badge: "RD",
        title: "Auto-Redact Kata Kunci",
        category: SuiteCategory::Security,
        description: "Cari otomatis kata kunci sensitif (mis. NIK, nama, email, kata rahasia) di semua halaman lalu hancurkan teks di bawahnya secara permanen (raster-redact).",
        needs_input_pdf: true,
        search_tags: "redact sensor otomatis kata kunci rahasia hapus teks",
    },
    // --- Optimasi & Perbaikan ---
    ToolMeta {
        id: StirlingToolId::CompressPdf,
        badge: "ZP",
        title: "Kompres PDF (3 Level)",
        category: SuiteCategory::Optimize,
        description: "Perkecil ukuran PDF dengan 3 pilihan: Level 1 Lossless (teks tetap tajam), Level 2 Seimbang (JPEG 75%), atau Level 3 Maksimal (JPEG 52%) untuk dokumen scan besar.",
        needs_input_pdf: true,
        search_tags: "kompres compress ukuran kecil optimasi shrink",
    },
    ToolMeta {
        id: StirlingToolId::RepairPdf,
        badge: "FX",
        title: "Perbaiki PDF Rusak",
        category: SuiteCategory::Optimize,
        description: "Bersihkan objek tidak terpakai/rusak dan bangun ulang tabel XRef menjadi PDF 1.7 yang sehat (dilengkapi fallback rekonstruksi via PDFium jika rusak berat).",
        needs_input_pdf: true,
        search_tags: "repair perbaiki rusak corrupt xref fix",
    },
    ToolMeta {
        id: StirlingToolId::PdfInspectorAndPdfA,
        badge: "PA",
        title: "Inspeksi Font, Lampiran & PDF/A",
        category: SuiteCategory::Optimize,
        description: "Periksa versi PDF, inventaris font (tertanam/tidak), layer (OCG), field formulir, daftar & ekstrak file lampiran tertanam, serta checklist kesiapan arsip PDF/A-2b.",
        needs_input_pdf: true,
        search_tags: "inspect inspeksi font embedded lampiran attachment ekstrak pdf/a pdfa preflight audit report html",
    },
    ToolMeta {
        id: StirlingToolId::AccessibilityAudit,
        badge: "A1",
        title: "Cek Aksesibilitas (A11y)",
        category: SuiteCategory::Optimize,
        description: "Audit kelayakan aksesibilitas dokumen (izin teks, Title, bahasa /Lang, Tagged PDF, bookmark, halaman gambar-saja, tab order, tooltip form) beserta perbaikan aman otomatis.",
        needs_input_pdf: true,
        search_tags: "accessibility aksesibilitas a11y lang title tagged bookmark audit fix html",
    },
    // --- Pipeline Otomatis ---
    ToolMeta {
        id: StirlingToolId::BatchPipeline,
        badge: "PL",
        title: "Pipeline Otomatis (Batch)",
        category: SuiteCategory::Pipeline,
        description: "Rangkai beberapa operasi sekaligus (mis. Sanitize -> Hapus Blank -> A4 -> Nomor Halaman -> Watermark -> Kompres) lalu jalankan ke 1 atau banyak PDF sekaligus.",
        needs_input_pdf: false,
        search_tags: "pipeline batch otomatis workflow rantai banyak file",
    },
];

pub struct StirlingSuiteState {
    pub selected_tool: Option<StirlingToolId>,
    pub category: SuiteCategory,
    pub search_query: String,
    pub custom_input_file: Option<PathBuf>,

    // Page operations
    pub page_spec_input: String,
    pub remove_spec_input: String,
    pub split_chunk_size: usize,
    pub page_num_cfg: PageNumberConfig,
    pub header_text: String,
    pub footer_text: String,
    pub crop_margins: CropMarginsMm,
    pub crop_page_spec: String,
    pub target_page_size: StandardPageSize,
    pub nup_layout: NupLayout,
    pub overlay_pdf_path: Option<PathBuf>,

    // Security & Privacy
    pub unlock_password: String,
    pub sanitize_opts: SanitizeOptions,
    pub meta_edit: MetadataEdit,
    pub auto_redact_keywords: String,

    // Compress & Convert
    pub compress_level: CompressLevel,
    pub markdown_title: String,
    pub markdown_body: String,
    pub compare_file_a: Option<PathBuf>,
    pub compare_file_b: Option<PathBuf>,
    pub compare_report: Option<PdfCompareReport>,

    // Automation Pipeline
    pub pipeline_files: Vec<PathBuf>,
    pub pipeline_steps: Vec<PipelineStep>,
    pub pipeline_watermark: String,
    pub pipeline_password: String,
    pub pipeline_rotate_deg: i32,
    pub pipeline_report: Option<PipelineRunReport>,

    // Insert Blank Page
    pub blank_insert_pos: usize,
    pub blank_page_size: StandardPageSize,

    // Audit & Inspection
    pub audit_inspection: Option<DocumentInspection>,
    pub audit_pdfa_items: Vec<AuditItem>,
    pub audit_a11y_items: Vec<AuditItem>,
    pub a11y_fix_title: String,
    pub a11y_fix_lang: String,
    pub a11y_fix_strip_actions: bool,

    // Result feedback
    pub last_result_msg: String,
    pub last_result_is_err: bool,
    pub last_output_pdf: Option<PathBuf>,
}

impl Default for StirlingSuiteState {
    fn default() -> Self {
        Self {
            selected_tool: None,
            category: SuiteCategory::All,
            search_query: String::new(),
            custom_input_file: None,
            page_spec_input: "1-3".to_string(),
            remove_spec_input: "1".to_string(),
            split_chunk_size: 1,
            page_num_cfg: PageNumberConfig::default(),
            header_text: String::new(),
            footer_text: "Halaman {n} dari {total}".to_string(),
            crop_margins: CropMarginsMm {
                top_mm: 10.0,
                bottom_mm: 10.0,
                left_mm: 10.0,
                right_mm: 10.0,
            },
            crop_page_spec: "all".to_string(),
            target_page_size: StandardPageSize::A4,
            nup_layout: NupLayout::TwoUp,
            overlay_pdf_path: None,
            unlock_password: String::new(),
            sanitize_opts: SanitizeOptions::default(),
            meta_edit: MetadataEdit::default(),
            auto_redact_keywords: "rahasia, confidential".to_string(),
            compress_level: CompressLevel::Lossless,
            markdown_title: "Dokumen Baru".to_string(),
            markdown_body: "# Judul Dokumen\n\nTulis catatan atau laporan Markdown di sini.\n\n## Poin Utama\n- Cepat dan 100% offline\n- Tanpa LibreOffice atau Docker\n- Langsung jadi PDF A4 rapi".to_string(),
            compare_file_a: None,
            compare_file_b: None,
            compare_report: None,
            pipeline_files: Vec::new(),
            pipeline_steps: PipelineConfig::preset_safe_share().steps,
            pipeline_watermark: "CONFIDENTIAL".to_string(),
            pipeline_password: String::new(),
            pipeline_rotate_deg: 90,
            pipeline_report: None,
            blank_insert_pos: 1,
            blank_page_size: StandardPageSize::A4,
            audit_inspection: None,
            audit_pdfa_items: Vec::new(),
            audit_a11y_items: Vec::new(),
            a11y_fix_title: String::new(),
            a11y_fix_lang: "id".to_string(),
            a11y_fix_strip_actions: true,
            last_result_msg: String::new(),
            last_result_is_err: false,
            last_output_pdf: None,
        }
    }
}

impl StirlingSuiteState {
    fn set_ok(&mut self, msg: String, output_pdf: Option<PathBuf>) {
        self.last_result_msg = msg;
        self.last_result_is_err = false;
        self.last_output_pdf = output_pdf;
    }

    fn set_err(&mut self, msg: String) {
        self.last_result_msg = msg;
        self.last_result_is_err = true;
    }

    fn clear_feedback(&mut self) {
        self.last_result_msg.clear();
        self.last_result_is_err = false;
        self.last_output_pdf = None;
    }
}

pub enum SuiteAction {
    None,
    BackToDocument,
    OpenPdf(PathBuf),
}

fn format_kb(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.2} MB", bytes as f64 / 1_048_576.0)
    } else {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    }
}

fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .size(13.0)
            .strong()
            .color(Color32::WHITE),
    )
    .fill(Color32::from_rgb(13, 110, 253))
    .rounding(Rounding::same(6.0));
    ui.add_sized([220.0, 34.0], btn)
}

fn draw_badge(ui: &mut egui::Ui, text: &str, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(7.0), color);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(size * 0.42),
        Color32::WHITE,
    );
}

/// Entry point for the Stirling-Class Tool Suite view.
pub fn render_stirling_suite(
    ui: &mut egui::Ui,
    state: &mut StirlingSuiteState,
    merge_list: &mut Vec<PathBuf>,
    img_list: &mut Vec<PathBuf>,
    active_doc_path: Option<&Path>,
    active_doc_password: Option<&str>,
    pdfium: Option<&Pdfium>,
    status_out: &mut String,
) -> SuiteAction {
    if let Some(tool_id) = state.selected_tool {
        render_tool_detail_page(
            ui,
            tool_id,
            state,
            merge_list,
            img_list,
            active_doc_path,
            active_doc_password,
            pdfium,
            status_out,
        )
    } else {
        render_tool_grid_catalog(ui, state)
    }
}

/// PAGE 1: Clean, minimalist card grid showing only icon badge + tool title + category tag.
fn render_tool_grid_catalog(ui: &mut egui::Ui, state: &mut StirlingSuiteState) -> SuiteAction {
    let mut action = SuiteAction::None;

    egui::Frame::none()
        .inner_margin(egui::Margin::symmetric(18.0, 12.0))
        .show(ui, |ui| {
            // Top bar
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("← Kembali").size(12.5))
                            .rounding(Rounding::same(5.0)),
                    )
                    .clicked()
                {
                    action = SuiteAction::BackToDocument;
                }
                ui.add_space(6.0);
                ui.heading(
                    egui::RichText::new("RustPDF Studio — Pilih Alat PDF")
                        .size(18.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_sized(
                        [240.0, 26.0],
                        egui::TextEdit::singleline(&mut state.search_query)
                            .hint_text("Cari alat (mis. split, sanitize, kompres)..."),
                    );
                });
            });

            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Klik salah satu kartu alat di bawah untuk membuka halaman detail & eksekusinya (100% offline, tanpa server).",
                )
                .size(12.0)
                .color(Color32::from_rgb(160, 170, 188)),
            );

            ui.add_space(10.0);

            // Category filter pills
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for cat in [
                    SuiteCategory::All,
                    SuiteCategory::Pages,
                    SuiteCategory::Convert,
                    SuiteCategory::Security,
                    SuiteCategory::Optimize,
                    SuiteCategory::Pipeline,
                ] {
                    let selected = state.category == cat;
                    let btn = egui::Button::new(
                        egui::RichText::new(cat.label())
                            .size(12.0)
                            .strong()
                            .color(if selected {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(205, 212, 224)
                            }),
                    )
                    .fill(if selected {
                        cat.accent()
                    } else {
                        Color32::from_rgb(46, 50, 58)
                    })
                    .rounding(Rounding::same(14.0));
                    if ui.add_sized([0.0, 26.0], btn).clicked() {
                        state.category = cat;
                    }
                }
            });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(10.0);

            // Filter tools
            let q = state.search_query.trim().to_lowercase();
            let filtered: Vec<&ToolMeta> = TOOLS
                .iter()
                .filter(|t| {
                    (state.category == SuiteCategory::All || t.category == state.category)
                        && (q.is_empty()
                            || t.title.to_lowercase().contains(&q)
                            || t.search_tags.to_lowercase().contains(&q))
                })
                .collect();

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if filtered.is_empty() {
                        ui.add_space(32.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("Tidak ada alat yang cocok dengan pencarian.")
                                    .size(14.0)
                                    .color(Color32::from_rgb(160, 165, 175)),
                            );
                        });
                        return;
                    }

                    // Responsive grid: 2 to 4 columns based on available width
                    let avail_w = (ui.available_width() - 8.0).max(300.0);
                    let gap = 12.0_f32;
                    let cols = ((avail_w + gap) / 250.0).floor().clamp(2.0, 4.0) as usize;
                    let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                    let card_h = 74.0_f32;

                    for row in filtered.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for tool in row {
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                let hovered = resp.hovered() || ui.rect_contains_pointer(rect);
                                if hovered {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let bg = if hovered {
                                    Color32::from_rgb(46, 51, 62)
                                } else {
                                    Color32::from_rgb(35, 39, 47)
                                };
                                let border = if hovered {
                                    tool.category.accent()
                                } else {
                                    Color32::from_rgb(56, 61, 72)
                                };
                                let p = ui.painter();
                                p.rect_filled(rect, Rounding::same(9.0), bg);
                                p.rect_stroke(
                                    rect,
                                    Rounding::same(9.0),
                                    Stroke::new(if hovered { 1.5_f32 } else { 1.0_f32 }, border),
                                );

                                // Icon badge on the left
                                let badge_rect = egui::Rect::from_min_size(
                                    rect.left_top() + Vec2::new(14.0, (card_h - 38.0) * 0.5),
                                    Vec2::splat(38.0),
                                );
                                p.rect_filled(badge_rect, Rounding::same(8.0), tool.category.accent());
                                p.text(
                                    badge_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    tool.badge,
                                    egui::FontId::proportional(14.0),
                                    Color32::WHITE,
                                );

                                // Clean title + tiny category label only (zero clutter!)
                                let text_left = badge_rect.right() + 12.0;
                                let text_rect = egui::Rect::from_min_max(
                                    egui::Pos2::new(text_left, rect.top() + 14.0),
                                    egui::Pos2::new(rect.right() - 12.0, rect.bottom() - 12.0),
                                );
                                let mut child_ui = ui.child_ui(
                                    text_rect,
                                    egui::Layout::top_down(egui::Align::LEFT),
                                );
                                child_ui.set_clip_rect(text_rect);
                                child_ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(tool.title)
                                            .size(13.5)
                                            .strong()
                                            .color(Color32::from_rgb(240, 244, 252)),
                                    )
                                    .truncate(true)
                                    .selectable(false),
                                );
                                child_ui.add_space(3.0);
                                child_ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(tool.category.label())
                                            .size(11.0)
                                            .color(Color32::from_rgb(148, 158, 174)),
                                    )
                                    .truncate(true)
                                    .selectable(false),
                                );

                                if resp.clicked() {
                                    state.selected_tool = Some(tool.id);
                                    state.clear_feedback();
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                });
        });

    action
}

/// PAGE 2: Focused single-tool execution workspace with description, file selector, controls, and results.
#[allow(clippy::too_many_arguments)]
fn render_tool_detail_page(
    ui: &mut egui::Ui,
    tool_id: StirlingToolId,
    state: &mut StirlingSuiteState,
    merge_list: &mut Vec<PathBuf>,
    img_list: &mut Vec<PathBuf>,
    active_doc_path: Option<&Path>,
    active_doc_password: Option<&str>,
    pdfium: Option<&Pdfium>,
    status_out: &mut String,
) -> SuiteAction {
    let mut action = SuiteAction::None;
    let meta = TOOLS.iter().find(|t| t.id == tool_id).unwrap_or(&TOOLS[0]);

    let effective_input: Option<PathBuf> = state
        .custom_input_file
        .clone()
        .or_else(|| active_doc_path.map(|p| p.to_path_buf()));
    let effective_pw: Option<&str> = if state.custom_input_file.is_some() {
        None
    } else {
        active_doc_password
    };

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail_w = ui.available_width();
            let col_w = (avail_w - 64.0).clamp(460.0, 780.0);
            let side_pad = ((avail_w - col_w) * 0.5).max(16.0);

            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(side_pad);
                ui.vertical(|ui| {
                    ui.set_width(col_w);

                    // Top Navigation Breadcrumb
                    ui.horizontal(|ui| {
                        let back_btn = egui::Button::new(
                            egui::RichText::new("← Semua Alat").size(12.5).strong(),
                        )
                        .fill(Color32::from_rgb(52, 56, 66))
                        .rounding(Rounding::same(6.0));
                        if ui.add_sized([118.0, 28.0], back_btn).clicked() {
                            state.selected_tool = None;
                            state.clear_feedback();
                        }
                        ui.label(
                            egui::RichText::new(format!("  /  {}  /  {}", meta.category.label(), meta.title))
                                .size(12.0)
                                .color(Color32::from_rgb(155, 165, 180)),
                        );
                    });

                    ui.add_space(14.0);

                    // Tool Hero Card (Icon + Title + Clear Description)
                    egui::Frame::none()
                        .fill(Color32::from_rgb(33, 37, 45))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 62, 74)))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::same(18.0))
                        .show(ui, |ui| {
                            ui.set_width(col_w - 36.0);
                            ui.horizontal(|ui| {
                                draw_badge(ui, meta.badge, meta.category.accent(), 44.0);
                                ui.add_space(10.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(meta.title)
                                            .size(19.0)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                    ui.label(
                                        egui::RichText::new(meta.category.label())
                                            .size(11.5)
                                            .color(meta.category.accent()),
                                    );
                                });
                            });
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new(meta.description)
                                    .size(13.0)
                                    .color(Color32::from_rgb(200, 208, 222)),
                            );
                        });

                    ui.add_space(12.0);

                    // Target PDF File Selector (only shown for tools that operate on a single input PDF)
                    if meta.needs_input_pdf {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(30, 33, 40))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(52, 57, 68)))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(egui::Margin::same(14.0))
                            .show(ui, |ui| {
                                ui.set_width(col_w - 28.0);
                                ui.label(
                                    egui::RichText::new("1. Berkas PDF Sumber")
                                        .size(12.5)
                                        .strong()
                                        .color(Color32::from_rgb(215, 222, 235)),
                                );
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    if let Some(ref p) = effective_input {
                                        ui.label(
                                            egui::RichText::new(
                                                p.file_name().unwrap_or_default().to_string_lossy(),
                                            )
                                            .size(13.0)
                                            .strong()
                                            .color(Color32::from_rgb(115, 195, 255)),
                                        )
                                        .on_hover_text(p.display().to_string());
                                    } else {
                                        ui.label(
                                            egui::RichText::new("Belum ada berkas PDF dipilih.")
                                                .size(12.5)
                                                .color(Color32::from_rgb(245, 185, 90)),
                                        );
                                    }
                                    ui.add_space(8.0);
                                    if ui.button("Pilih File PDF...").clicked() {
                                        if let Some(f) =
                                            rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file()
                                        {
                                            state.custom_input_file = Some(f);
                                        }
                                    }
                                    if state.custom_input_file.is_some()
                                        && active_doc_path.is_some()
                                        && ui.small_button("Pakai Dokumen Aktif").clicked()
                                    {
                                        state.custom_input_file = None;
                                    }
                                });
                            });
                        ui.add_space(12.0);
                    }

                    // Main Execution Workspace Card
                    egui::Frame::none()
                        .fill(Color32::from_rgb(33, 37, 45))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 62, 74)))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::same(18.0))
                        .show(ui, |ui| {
                            ui.set_width(col_w - 36.0);
                            ui.label(
                                egui::RichText::new(if meta.needs_input_pdf {
                                    "2. Pengaturan & Eksekusi"
                                } else {
                                    "Pengaturan & Eksekusi"
                                })
                                .size(13.0)
                                .strong()
                                .color(Color32::from_rgb(225, 232, 245)),
                            );
                            ui.add_space(10.0);

                            render_tool_controls(
                                ui,
                                tool_id,
                                state,
                                merge_list,
                                img_list,
                                effective_input.as_deref(),
                                effective_pw,
                                pdfium,
                                status_out,
                            );
                        });

                    // Result Feedback Banner
                    if !state.last_result_msg.is_empty() {
                        ui.add_space(12.0);
                        let (bg, border) = if state.last_result_is_err {
                            (Color32::from_rgb(82, 28, 32), Color32::from_rgb(190, 70, 75))
                        } else {
                            (Color32::from_rgb(22, 68, 44), Color32::from_rgb(55, 175, 105))
                        };
                        egui::Frame::none()
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, border))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(egui::Margin::same(12.0))
                            .show(ui, |ui| {
                                ui.set_width(col_w - 24.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new(&state.last_result_msg)
                                            .size(12.5)
                                            .color(Color32::WHITE),
                                    );
                                    if let Some(ref out_p) = state.last_output_pdf.clone() {
                                        if ui.button("Buka Hasil di RustPDF").clicked() {
                                            action = SuiteAction::OpenPdf(out_p.clone());
                                        }
                                    }
                                });
                            });
                    }

                    ui.add_space(32.0);
                });
            });
        });

    action
}

#[allow(clippy::too_many_arguments)]
fn render_tool_controls(
    ui: &mut egui::Ui,
    tool_id: StirlingToolId,
    state: &mut StirlingSuiteState,
    merge_list: &mut Vec<PathBuf>,
    img_list: &mut Vec<PathBuf>,
    effective_input: Option<&Path>,
    effective_pw: Option<&str>,
    pdfium: Option<&Pdfium>,
    status_out: &mut String,
) {
    match tool_id {
        StirlingToolId::MergePdf => {
            ui.horizontal(|ui| {
                if ui.button("+ Tambah Berkas PDF...").clicked() {
                    if let Some(files) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files() {
                        merge_list.extend(files);
                    }
                }
                if !merge_list.is_empty() && ui.button("Bersihkan Daftar").clicked() {
                    merge_list.clear();
                }
            });
            ui.add_space(8.0);
            if merge_list.is_empty() {
                ui.label(
                    egui::RichText::new("Belum ada berkas PDF ditambahkan. Pilih minimal 2 berkas.")
                        .color(Color32::from_rgb(160, 168, 182)),
                );
            } else {
                let mut remove_i = None;
                for (i, f) in merge_list.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("{}. {}", i + 1, f.file_name().unwrap_or_default().to_string_lossy()));
                        if ui.small_button("×").clicked() {
                            remove_i = Some(i);
                        }
                    });
                }
                if let Some(i) = remove_i {
                    merge_list.remove(i);
                }
            }
            ui.add_space(12.0);
            if merge_list.len() >= 2 && primary_button(ui, "Gabungkan & Simpan PDF...").clicked() {
                if let Some(out) = rfd::FileDialog::new().set_file_name("merged.pdf").save_file() {
                    match PdfToolkit::merge(merge_list, &out) {
                        Ok(st) => {
                            let m = format!("Berhasil menggabungkan {} halaman ({}) dalam {} ms.", st.pages_processed, format_kb(st.output_size_bytes), st.duration_ms);
                            *status_out = m.clone();
                            state.set_ok(m, Some(out));
                        }
                        Err(e) => state.set_err(format!("Gagal gabung: {}", e)),
                    }
                }
            }
        }

        StirlingToolId::SplitRange => {
            ui.label("Ekspresi halaman (contoh: '1-3, 5, 8-end', 'odd', 'even', 'reverse'):");
            ui.add_space(4.0);
            ui.add_sized([280.0, 26.0], egui::TextEdit::singleline(&mut state.page_spec_input));
            ui.add_space(12.0);
            if primary_button(ui, "Ekstrak Halaman ke PDF Baru...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("extracted.pdf").save_file() {
                        match stirling_tools::extract_by_spec(src, effective_pw, &state.page_spec_input, &out) {
                            Ok(st) => {
                                let m = format!("{} halaman berhasil diekstrak ({}) dalam {} ms.", st.pages_processed, format_kb(st.output_size_bytes), st.duration_ms);
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::BurstPages => {
            ui.horizontal(|ui| {
                ui.label("Jumlah halaman per berkas hasil:");
                ui.add(egui::DragValue::new(&mut state.split_chunk_size).clamp_range(1..=500));
                ui.label("(1 = pisah tiap halaman)");
            });
            ui.add_space(12.0);
            if primary_button(ui, "Pilih Folder & Pecah PDF...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        match stirling_tools::split_every_n_pages(src, effective_pw, state.split_chunk_size, &dir) {
                            Ok((st, files)) => {
                                let m = format!("PDF dipecah menjadi {} berkas ({} halaman) dalam {} ms.", files.len(), st.pages_processed, st.duration_ms);
                                *status_out = m.clone();
                                state.set_ok(m, files.first().cloned());
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::RemoveAndReverse => {
            ui.horizontal(|ui| {
                ui.label("Halaman yang akan dihapus (mis. '2, 4-6'):");
                ui.add_sized([180.0, 24.0], egui::TextEdit::singleline(&mut state.remove_spec_input));
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Hapus Halaman Terpilih...").clicked() {
                    if let Some(src) = effective_input {
                        if let Some(out) = rfd::FileDialog::new().set_file_name("trimmed.pdf").save_file() {
                            match stirling_tools::remove_pages_by_spec(src, effective_pw, &state.remove_spec_input, &out) {
                                Ok(st) => {
                                    let m = format!("{} halaman dihapus dalam {} ms.", st.pages_processed, st.duration_ms);
                                    *status_out = m.clone();
                                    state.set_ok(m, Some(out));
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    } else {
                        state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                    }
                }
                if ui.add_sized([210.0, 34.0], egui::Button::new("Hapus Halaman Kosong Otomatis...")).clicked() {
                    if let Some(src) = effective_input {
                        if let Some(out) = rfd::FileDialog::new().set_file_name("no_blank_pages.pdf").save_file() {
                            match stirling_tools::remove_blank_pages(src, effective_pw, &out) {
                                Ok((st, rem)) => {
                                    let m = format!("{} halaman kosong dihapus (tersisa {} halaman, {} ms).", rem.len(), st.pages_processed, st.duration_ms);
                                    *status_out = m.clone();
                                    state.set_ok(m, Some(out));
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    } else {
                        state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                    }
                }
                if ui.add_sized([190.0, 34.0], egui::Button::new("Balik Urutan Halaman (N -> 1)...")).clicked() {
                    if let Some(src) = effective_input {
                        if let Some(out) = rfd::FileDialog::new().set_file_name("reversed.pdf").save_file() {
                            match stirling_tools::reverse_pages(src, effective_pw, &out) {
                                Ok(st) => {
                                    let m = format!("Urutan {} halaman berhasil dibalik ({} ms).", st.pages_processed, st.duration_ms);
                                    *status_out = m.clone();
                                    state.set_ok(m, Some(out));
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    } else {
                        state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                    }
                }
            });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Sisipkan Halaman Kosong").strong());
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Posisi halaman baru:");
                ui.add(egui::DragValue::new(&mut state.blank_insert_pos).clamp_range(1..=9999));
                ui.label("Ukuran:");
                egui::ComboBox::from_id_source("blank_page_size_cb")
                    .selected_text(state.blank_page_size.label())
                    .show_ui(ui, |ui| {
                        for sz in [
                            StandardPageSize::A4,
                            StandardPageSize::Letter,
                            StandardPageSize::Legal,
                            StandardPageSize::A5,
                            StandardPageSize::A3,
                        ] {
                            ui.selectable_value(&mut state.blank_page_size, sz, sz.label());
                        }
                    });
                if ui.add_sized([200.0, 30.0], egui::Button::new("Sisipkan Halaman Kosong...")).clicked() {
                    if let Some(src) = effective_input {
                        if let Some(out) = rfd::FileDialog::new().set_file_name("with_blank_page.pdf").save_file() {
                            match stirling_tools::insert_blank_page(
                                src,
                                effective_pw,
                                state.blank_insert_pos,
                                state.blank_page_size,
                                &out,
                            ) {
                                Ok(st) => {
                                    let m = format!(
                                        "Halaman kosong disisipkan di posisi {} (total {} halaman, {} ms).",
                                        state.blank_insert_pos, st.pages_processed, st.duration_ms
                                    );
                                    *status_out = m.clone();
                                    state.set_ok(m, Some(out));
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    } else {
                        state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                    }
                }
            });
        }

        StirlingToolId::PageNumbersAndHeader => {
            ui.label(egui::RichText::new("A. Nomor Halaman Otomatis").strong());
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Format:");
                ui.add_sized([140.0, 24.0], egui::TextEdit::singleline(&mut state.page_num_cfg.format));
                ui.label("Posisi:");
                egui::ComboBox::from_id_source("pgnum_pos_v2")
                    .selected_text(state.page_num_cfg.position.label())
                    .show_ui(ui, |ui| {
                        for pos in [
                            PageNumPosition::BottomCenter,
                            PageNumPosition::BottomRight,
                            PageNumPosition::BottomLeft,
                            PageNumPosition::TopCenter,
                            PageNumPosition::TopRight,
                            PageNumPosition::TopLeft,
                        ] {
                            ui.selectable_value(&mut state.page_num_cfg.position, pos, pos.label());
                        }
                    });
                ui.label("Ukuran Font:");
                ui.add(egui::DragValue::new(&mut state.page_num_cfg.font_size).clamp_range(6.0..=36.0));
                ui.checkbox(&mut state.page_num_cfg.skip_first_page, "Lewati Halaman 1");
            });
            ui.add_space(8.0);
            if primary_button(ui, "Pasang Nomor Halaman...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("numbered.pdf").save_file() {
                        match stirling_tools::add_page_numbers(src, effective_pw, &state.page_num_cfg, &out) {
                            Ok(st) => {
                                let m = format!("Nomor halaman dipasang pada {} halaman ({} ms).", st.pages_processed, st.duration_ms);
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }

            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            ui.label(egui::RichText::new("B. Header & Footer Kustom").strong());
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Header:");
                ui.add_sized([220.0, 24.0], egui::TextEdit::singleline(&mut state.header_text));
                ui.label("Footer:");
                ui.add_sized([220.0, 24.0], egui::TextEdit::singleline(&mut state.footer_text));
            });
            ui.add_space(8.0);
            if ui.add_sized([220.0, 32.0], egui::Button::new("Pasang Header / Footer...")).clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("header_footer.pdf").save_file() {
                        match stirling_tools::add_header_footer(src, effective_pw, &state.header_text, &state.footer_text, 10.0, &out) {
                            Ok(st) => {
                                let m = format!("Header/Footer diterapkan ke {} halaman.", st.pages_processed);
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::CropMargins => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Atas (mm):");
                ui.add(egui::DragValue::new(&mut state.crop_margins.top_mm).clamp_range(0.0..=100.0));
                ui.label("Bawah (mm):");
                ui.add(egui::DragValue::new(&mut state.crop_margins.bottom_mm).clamp_range(0.0..=100.0));
                ui.label("Kiri (mm):");
                ui.add(egui::DragValue::new(&mut state.crop_margins.left_mm).clamp_range(0.0..=100.0));
                ui.label("Kanan (mm):");
                ui.add(egui::DragValue::new(&mut state.crop_margins.right_mm).clamp_range(0.0..=100.0));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Terapkan ke halaman:");
                ui.add_sized([160.0, 24.0], egui::TextEdit::singleline(&mut state.crop_page_spec));
            });
            ui.add_space(12.0);
            if primary_button(ui, "Crop & Simpan PDF...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("cropped.pdf").save_file() {
                        match stirling_tools::crop_pages(src, effective_pw, state.crop_margins, &state.crop_page_spec, &out) {
                            Ok(st) => {
                                let m = format!("{} halaman berhasil di-crop ({} ms).", st.pages_processed, st.duration_ms);
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::ResizePaper => {
            ui.horizontal(|ui| {
                ui.label("Target Ukuran Kertas:");
                egui::ComboBox::from_id_source("std_paper_sz_v2")
                    .selected_text(state.target_page_size.label())
                    .show_ui(ui, |ui| {
                        for sz in [
                            StandardPageSize::A4,
                            StandardPageSize::Letter,
                            StandardPageSize::Legal,
                            StandardPageSize::A5,
                            StandardPageSize::A3,
                        ] {
                            ui.selectable_value(&mut state.target_page_size, sz, sz.label());
                        }
                    });
            });
            ui.add_space(12.0);
            if primary_button(ui, "Standarisasi & Simpan...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("resized.pdf").save_file() {
                        match stirling_tools::standardize_page_size(src, effective_pw, state.target_page_size, &out) {
                            Ok(st) => {
                                let m = format!("{} halaman diseragamkan ke {}.", st.pages_processed, state.target_page_size.label());
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::NupLayout => {
            ui.horizontal(|ui| {
                ui.label("Tata letak per lembar A4:");
                ui.radio_value(&mut state.nup_layout, NupLayout::TwoUp, "2-in-1 (Landscape)");
                ui.radio_value(&mut state.nup_layout, NupLayout::FourUp, "4-in-1 (Grid 2x2 Portrait)");
            });
            ui.add_space(12.0);
            if primary_button(ui, "Buat PDF N-up...").clicked() {
                match (effective_input, pdfium) {
                    (Some(src), Some(p)) => {
                        if let Some(out) = rfd::FileDialog::new().set_file_name("nup_sheet.pdf").save_file() {
                            match stirling_tools::nup_pages(src, effective_pw, state.nup_layout, p, &out) {
                                Ok(st) => {
                                    let m = format!("{} halaman disusun N-up ({}) dalam {} ms.", st.pages_processed, format_kb(st.output_size_bytes), st.duration_ms);
                                    *status_out = m.clone();
                                    state.set_ok(m, Some(out));
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    }
                    (None, _) => state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into()),
                    (_, None) => state.set_err("Engine PDFium tidak tersedia untuk N-up.".into()),
                }
            }
        }

        StirlingToolId::OverlayPdf => {
            ui.horizontal(|ui| {
                if ui.button("Pilih PDF Overlay / Kop Surat...").clicked() {
                    if let Some(f) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file() {
                        state.overlay_pdf_path = Some(f);
                    }
                }
                if let Some(ref ov) = state.overlay_pdf_path {
                    ui.label(ov.file_name().unwrap_or_default().to_string_lossy());
                }
            });
            ui.add_space(12.0);
            if let Some(ref ov) = state.overlay_pdf_path.clone() {
                if primary_button(ui, "Tempel Overlay ke Semua Halaman...").clicked() {
                    if let Some(src) = effective_input {
                        if let Some(out) = rfd::FileDialog::new().set_file_name("overlayed.pdf").save_file() {
                            match stirling_tools::overlay_pdf(src, effective_pw, ov, &out) {
                                Ok(st) => {
                                    let m = format!("Overlay ditempelkan ke {} halaman ({} ms).", st.pages_processed, st.duration_ms);
                                    *status_out = m.clone();
                                    state.set_ok(m, Some(out));
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    } else {
                        state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                    }
                }
            }
        }

        StirlingToolId::ImagesToPdf => {
            ui.horizontal(|ui| {
                if ui.button("+ Pilih Gambar (JPG / PNG)...").clicked() {
                    if let Some(files) = rfd::FileDialog::new().add_filter("Gambar", &["png", "jpg", "jpeg"]).pick_files() {
                        img_list.extend(files);
                    }
                }
                if !img_list.is_empty() && ui.button("Bersihkan Daftar").clicked() {
                    img_list.clear();
                }
            });
            ui.add_space(8.0);
            for (i, f) in img_list.iter().enumerate() {
                ui.label(format!("{}. {}", i + 1, f.file_name().unwrap_or_default().to_string_lossy()));
            }
            ui.add_space(12.0);
            if !img_list.is_empty() && primary_button(ui, "Gabungkan Gambar Jadi PDF...").clicked() {
                if let Some(out) = rfd::FileDialog::new().set_file_name("images.pdf").save_file() {
                    match PdfToolkit::images_to_pdf(img_list, &out) {
                        Ok(st) => {
                            let m = format!("{} gambar digabung jadi PDF ({}).", st.pages_processed, format_kb(st.output_size_bytes));
                            *status_out = m.clone();
                            state.set_ok(m, Some(out));
                        }
                        Err(e) => state.set_err(e),
                    }
                }
            }
        }

        StirlingToolId::PdfToGrayscale => {
            if primary_button(ui, "Konversi ke Hitam Putih...").clicked() {
                match (effective_input, pdfium) {
                    (Some(src), Some(p)) => {
                        if let Some(out) = rfd::FileDialog::new().set_file_name("grayscale.pdf").save_file() {
                            match stirling_tools::convert_to_grayscale(src, effective_pw, p, &out) {
                                Ok(st) => {
                                    let m = format!("{} halaman dikonversi ke Grayscale ({} -> {}).", st.pages_processed, format_kb(st.original_size_bytes), format_kb(st.output_size_bytes));
                                    *status_out = m.clone();
                                    state.set_ok(m, Some(out));
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    }
                    (None, _) => state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into()),
                    (_, None) => state.set_err("Engine PDFium diperlukan untuk Grayscale.".into()),
                }
            }
        }

        StirlingToolId::PdfToMarkdownHtml => {
            ui.horizontal(|ui| {
                if primary_button(ui, "Ekspor ke Markdown (.md)...").clicked() {
                    if let Some(src) = effective_input {
                        if let Some(out) = rfd::FileDialog::new().set_file_name("document.md").save_file() {
                            match stirling_tools::export_to_markdown(src, effective_pw, &out) {
                                Ok(st) => {
                                    let m = format!("{} halaman diekspor ke Markdown ({}).", st.pages_processed, format_kb(st.output_size_bytes));
                                    *status_out = m.clone();
                                    state.set_ok(m, None);
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    } else {
                        state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                    }
                }
                if ui.add_sized([200.0, 34.0], egui::Button::new("Ekspor ke HTML (.html)...")).clicked() {
                    if let Some(src) = effective_input {
                        if let Some(out) = rfd::FileDialog::new().set_file_name("document.html").save_file() {
                            match stirling_tools::export_to_html(src, effective_pw, &out) {
                                Ok(st) => {
                                    let m = format!("{} halaman diekspor ke HTML ({}).", st.pages_processed, format_kb(st.output_size_bytes));
                                    *status_out = m.clone();
                                    state.set_ok(m, None);
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    } else {
                        state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                    }
                }
            });
        }

        StirlingToolId::MarkdownToPdf => {
            ui.horizontal(|ui| {
                ui.label("Judul Dokumen:");
                ui.add_sized([240.0, 24.0], egui::TextEdit::singleline(&mut state.markdown_title));
                if ui.button("Muat dari .md / .txt...").clicked() {
                    if let Some(f) = rfd::FileDialog::new().add_filter("Markdown/Text", &["md", "txt"]).pick_file() {
                        if let Ok(txt) = std::fs::read_to_string(&f) {
                            state.markdown_body = txt;
                            state.markdown_title = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
                        }
                    }
                }
            });
            ui.add_space(8.0);
            ui.add_sized(
                [ui.available_width(), 170.0],
                egui::TextEdit::multiline(&mut state.markdown_body),
            );
            ui.add_space(12.0);
            if primary_button(ui, "Buat PDF A4 Sekarang...").clicked() {
                if let Some(out) = rfd::FileDialog::new().set_file_name("markdown_doc.pdf").save_file() {
                    match stirling_tools::text_or_markdown_to_pdf(&state.markdown_body, &state.markdown_title, &out) {
                        Ok(st) => {
                            let m = format!("PDF dibuat ({} halaman, {}, {} ms).", st.pages_processed, format_kb(st.output_size_bytes), st.duration_ms);
                            *status_out = m.clone();
                            state.set_ok(m, Some(out));
                        }
                        Err(e) => state.set_err(e),
                    }
                }
            }
        }

        StirlingToolId::ExtractImages => {
            if primary_button(ui, "Pilih Folder & Ekstrak Gambar...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        match stirling_tools::extract_embedded_images(src, effective_pw, &dir) {
                            Ok((st, files)) => {
                                let m = format!("{} gambar berhasil diekstrak ({}) dalam {} ms.", files.len(), format_kb(st.output_size_bytes), st.duration_ms);
                                *status_out = m.clone();
                                state.set_ok(m, None);
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::ComparePdfs => {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Pilih PDF A (Lama)...").clicked() {
                    if let Some(f) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file() {
                        state.compare_file_a = Some(f);
                    }
                }
                if let Some(ref a) = state.compare_file_a {
                    ui.label(a.file_name().unwrap_or_default().to_string_lossy());
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Pilih PDF B (Baru)...").clicked() {
                    if let Some(f) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file() {
                        state.compare_file_b = Some(f);
                    }
                }
                if let Some(ref b) = state.compare_file_b {
                    ui.label(b.file_name().unwrap_or_default().to_string_lossy());
                }
            });
            ui.add_space(10.0);
            if let (Some(ref a), Some(ref b)) = (&state.compare_file_a, &state.compare_file_b) {
                if primary_button(ui, "Bandingkan Sekarang").clicked() {
                    match stirling_tools::compare_pdfs(a, b) {
                        Ok(rep) => {
                            let m = format!("Perbandingan selesai: {} halaman memiliki perbedaan teks.", rep.page_diffs.len());
                            *status_out = m.clone();
                            state.set_ok(m, None);
                            state.compare_report = Some(rep);
                        }
                        Err(e) => state.set_err(e),
                    }
                }
            }
            if let Some(ref rep) = state.compare_report {
                ui.add_space(10.0);
                ui.label(format!(
                    "A: {} ({} hal, {})   vs   B: {} ({} hal, {})",
                    rep.file_a, rep.pages_a, format_kb(rep.size_a),
                    rep.file_b, rep.pages_b, format_kb(rep.size_b)
                ));
                ui.add_space(6.0);
                if rep.page_diffs.is_empty() {
                    ui.colored_label(Color32::from_rgb(100, 220, 140), "Tidak ada perbedaan teks di semua halaman.");
                } else {
                    for pd in rep.page_diffs.iter().take(10) {
                        ui.label(egui::RichText::new(format!("Halaman {}:", pd.page)).strong());
                        for rem in pd.removed_lines.iter().take(5) {
                            ui.colored_label(Color32::from_rgb(255, 125, 125), format!("  - {}", rem));
                        }
                        for add in pd.added_lines.iter().take(5) {
                            ui.colored_label(Color32::from_rgb(120, 235, 140), format!("  + {}", add));
                        }
                    }
                }
            }
        }

        StirlingToolId::SanitizePdf => {
            ui.checkbox(&mut state.sanitize_opts.remove_javascript, "Hapus JavaScript tertanam (/JS, /JavaScript)");
            ui.checkbox(&mut state.sanitize_opts.remove_actions_and_links, "Hapus Auto-Run Actions & Tautan (/OpenAction, /AA, /Launch, /URI)");
            ui.checkbox(&mut state.sanitize_opts.remove_embedded_files, "Hapus Lampiran Tersembunyi & XFA (/EmbeddedFiles, /EF, /XFA)");
            ui.checkbox(&mut state.sanitize_opts.remove_metadata, "Hapus Jejak Metadata (/Info & XMP)");
            ui.checkbox(&mut state.sanitize_opts.remove_annotations, "Hapus Semua Komentar & Anotasi");
            ui.add_space(12.0);
            if primary_button(ui, "Sanitize & Simpan PDF Bersih...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("sanitized.pdf").save_file() {
                        match stirling_tools::sanitize_pdf(src, effective_pw, state.sanitize_opts, &out) {
                            Ok((st, rep)) => {
                                let m = format!(
                                    "Sanitize selesai ({} ms): {} JS, {} action, {} lampiran, {} metadata dibersihkan.",
                                    st.duration_ms, rep.js_removed, rep.actions_removed, rep.attachments_removed, rep.metadata_removed
                                );
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::UnlockAndFlatten => {
            ui.label(egui::RichText::new("A. Hapus Kunci Sandi (Unlock)").strong());
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Kata sandi saat ini:");
                ui.add_sized([200.0, 24.0], egui::TextEdit::singleline(&mut state.unlock_password).password(true));
            });
            ui.add_space(8.0);
            if primary_button(ui, "Buka Kunci & Simpan PDF...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("unlocked.pdf").save_file() {
                        match stirling_tools::unlock_pdf(src, &state.unlock_password, &out) {
                            Ok(st) => {
                                let m = format!("Kunci sandi dihapus ({} halaman, {} ms).", st.pages_processed, st.duration_ms);
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }

            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            ui.label(egui::RichText::new("B. Flatten Anotasi & Form").strong());
            ui.add_space(6.0);
            if ui.add_sized([220.0, 32.0], egui::Button::new("Flatten & Simpan PDF...")).clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("flattened.pdf").save_file() {
                        match stirling_tools::flatten_pdf(src, effective_pw, pdfium, &out) {
                            Ok(st) => {
                                let m = format!("{} halaman berhasil di-flatten ({}).", st.pages_processed, format_kb(st.output_size_bytes));
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::EditMetadata => {
            egui::Grid::new("meta_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("Title:");
                ui.add_sized([340.0, 24.0], egui::TextEdit::singleline(&mut state.meta_edit.title));
                ui.end_row();
                ui.label("Author:");
                ui.add_sized([340.0, 24.0], egui::TextEdit::singleline(&mut state.meta_edit.author));
                ui.end_row();
                ui.label("Subject:");
                ui.add_sized([340.0, 24.0], egui::TextEdit::singleline(&mut state.meta_edit.subject));
                ui.end_row();
                ui.label("Keywords:");
                ui.add_sized([340.0, 24.0], egui::TextEdit::singleline(&mut state.meta_edit.keywords));
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.checkbox(&mut state.meta_edit.strip_all, "Hapus seluruh metadata (/Info & XMP) secara total");
            ui.add_space(12.0);
            if primary_button(ui, "Simpan Metadata PDF...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("metadata_updated.pdf").save_file() {
                        match stirling_tools::edit_metadata(src, effective_pw, &state.meta_edit, &out) {
                            Ok(st) => {
                                let m = format!("Metadata diperbarui ({} ms).", st.duration_ms);
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::AutoRedact => {
            ui.label("Masukkan kata kunci yang ingin disensor permanen (pisahkan dengan koma):");
            ui.add_space(4.0);
            ui.add_sized([420.0, 26.0], egui::TextEdit::singleline(&mut state.auto_redact_keywords));
            ui.add_space(12.0);
            if primary_button(ui, "Sensor Permanen & Simpan...").clicked() {
                match (effective_input, pdfium) {
                    (Some(src), Some(p)) => {
                        let kws: Vec<String> = state.auto_redact_keywords.split(',').map(|s| s.trim().to_string()).collect();
                        if let Some(out) = rfd::FileDialog::new().set_file_name("redacted.pdf").save_file() {
                            match stirling_tools::auto_redact_keywords(src, effective_pw, &kws, p, &out) {
                                Ok((st, hits)) => {
                                    let m = format!("{} kecocokan kata kunci dihancurkan permanen pada {} halaman.", hits, st.pages_processed);
                                    *status_out = m.clone();
                                    state.set_ok(m, Some(out));
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    }
                    (None, _) => state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into()),
                    (_, None) => state.set_err("Engine PDFium diperlukan untuk Auto-Redact.".into()),
                }
            }
        }

        StirlingToolId::CompressPdf => {
            ui.label("Pilih tingkat kompresi:");
            ui.add_space(6.0);
            for lvl in [CompressLevel::Lossless, CompressLevel::Balanced, CompressLevel::Aggressive] {
                ui.radio_value(&mut state.compress_level, lvl, lvl.label());
            }
            ui.add_space(12.0);
            if primary_button(ui, "Kompres & Simpan PDF...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("compressed.pdf").save_file() {
                        match stirling_tools::compress_advanced(src, effective_pw, state.compress_level, pdfium, &out) {
                            Ok(st) => {
                                let saved_pct = if st.original_size_bytes > 0 {
                                    100.0 - (st.output_size_bytes as f64 / st.original_size_bytes as f64 * 100.0)
                                } else {
                                    0.0
                                };
                                let m = format!(
                                    "Kompresi selesai: {} -> {} (hemat {:.1}%, {} ms).",
                                    format_kb(st.original_size_bytes),
                                    format_kb(st.output_size_bytes),
                                    saved_pct,
                                    st.duration_ms
                                );
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::RepairPdf => {
            if primary_button(ui, "Perbaiki & Simpan PDF Baru...").clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("repaired.pdf").save_file() {
                        match stirling_tools::repair_pdf(src, effective_pw, pdfium, &out) {
                            Ok(st) => {
                                let m = format!("PDF berhasil direkonstruksi ({} halaman, {}, {} ms).", st.pages_processed, format_kb(st.output_size_bytes), st.duration_ms);
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::PdfInspectorAndPdfA => {
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Analisis Dokumen & PDF/A").clicked() {
                    if let Some(src) = effective_input {
                        match audit::inspect_document(src, effective_pw) {
                            Ok(info) => {
                                let pdfa = audit::run_pdfa_check(&info);
                                let a11y = audit::run_accessibility_check(&info);
                                let fails = pdfa.iter().filter(|i| i.status == AuditStatus::Fail).count();
                                let m = format!(
                                    "Audit selesai: {} halaman, {} font, {} lampiran, {} item PDF/A perlu perhatian.",
                                    info.page_count,
                                    info.fonts.len(),
                                    info.attachments.len(),
                                    fails
                                );
                                *status_out = m.clone();
                                state.audit_inspection = Some(info);
                                state.audit_pdfa_items = pdfa;
                                state.audit_a11y_items = a11y;
                                state.set_ok(m, None);
                            }
                            Err(e) => state.set_err(e),
                        }
                    } else {
                        state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                    }
                }
                if state.audit_inspection.is_some()
                    && ui.add_sized([220.0, 34.0], egui::Button::new("Ekspor Laporan Audit (HTML)...")).clicked()
                {
                    if let Some(ref info) = state.audit_inspection {
                        let name = effective_input
                            .and_then(|p| p.file_name())
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "dokumen.pdf".to_string());
                        if let Some(out) = rfd::FileDialog::new()
                            .add_filter("HTML", &["html"])
                            .set_file_name("laporan_audit_pdf.html")
                            .save_file()
                        {
                            match audit::export_audit_report_html(
                                &name,
                                info,
                                &state.audit_pdfa_items,
                                &state.audit_a11y_items,
                                &out,
                            ) {
                                Ok(()) => {
                                    let m = format!("Laporan audit disimpan ke {}", out.display());
                                    *status_out = m.clone();
                                    state.set_ok(m, None);
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    }
                }
            });

            if let Some(info) = state.audit_inspection.clone() {
                ui.add_space(10.0);
                egui::Grid::new("pdf_inspect_meta")
                    .num_columns(4)
                    .spacing([18.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("Versi PDF:").strong());
                        ui.label(&info.pdf_version);
                        ui.label(egui::RichText::new("Enkripsi:").strong());
                        ui.label(if info.is_encrypted { "Ya" } else { "Tidak" });
                        ui.end_row();
                        ui.label(egui::RichText::new("Halaman / Objek:").strong());
                        ui.label(format!("{} / {}", info.page_count, info.object_count));
                        ui.label(egui::RichText::new("Trailer /ID:").strong());
                        ui.label(if info.has_id { "Ada" } else { "Tidak ada" });
                        ui.end_row();
                        ui.label(egui::RichText::new("Bookmark / Layer:").strong());
                        ui.label(format!("{} / {}", info.bookmark_count, info.layer_count));
                        ui.label(egui::RichText::new("Form / Lampiran:").strong());
                        ui.label(format!("{} / {}", info.form_field_count, info.attachments.len()));
                        ui.end_row();
                        ui.label(egui::RichText::new("Metadata /Info:").strong());
                        ui.label(if info.has_info { "Ada" } else { "Tidak ada" });
                        ui.label(egui::RichText::new("Tagged PDF:").strong());
                        ui.label(if info.has_mark_info_marked && info.has_struct_tree { "Ya" } else { "Tidak" });
                        ui.end_row();
                    });

                ui.add_space(10.0);
                ui.label(egui::RichText::new("Checklist Kesiapan PDF/A-2b").strong());
                ui.add_space(4.0);
                for item in &state.audit_pdfa_items {
                    let col = match item.status {
                        AuditStatus::Pass => Color32::from_rgb(74, 222, 128),
                        AuditStatus::Warn => Color32::from_rgb(251, 191, 36),
                        AuditStatus::Fail => Color32::from_rgb(248, 113, 113),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(format!("[{}]", item.status.label())).strong().color(col));
                        ui.label(egui::RichText::new(&item.rule).strong());
                        if item.fixable && item.status != AuditStatus::Pass {
                            ui.label(egui::RichText::new("(dapat diperbaiki)").size(11.0).color(Color32::from_rgb(125, 211, 252)));
                        }
                        ui.label(egui::RichText::new(format!("— {}", item.detail)).size(11.5).color(Color32::from_rgb(175, 185, 200)));
                    });
                }

                ui.add_space(10.0);
                ui.label(egui::RichText::new(format!("Inventaris Font ({})", info.fonts.len())).strong());
                if info.fonts.is_empty() {
                    ui.label(egui::RichText::new("Tidak ada font terdeteksi.").size(11.5).color(Color32::from_rgb(160, 170, 185)));
                } else {
                    for f in info.fonts.iter().take(20) {
                        let col = if f.embedded { Color32::from_rgb(74, 222, 128) } else { Color32::from_rgb(248, 113, 113) };
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(if f.embedded { "[Tertanam]" } else { "[Belum tertanam]" }).size(11.5).color(col));
                            ui.label(format!("{} ({})", f.name, f.subtype));
                        });
                    }
                }

                if !info.attachments.is_empty() {
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(format!("Lampiran Tertanam ({})", info.attachments.len())).strong());
                        if ui.button("Ekstrak Semua Lampiran ke Folder...").clicked() {
                            if let Some(src) = effective_input {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    match audit::extract_attachments(src, effective_pw, &dir) {
                                        Ok(files) => {
                                            let m = format!("{} lampiran berhasil diekstrak ke {}", files.len(), dir.display());
                                            *status_out = m.clone();
                                            state.set_ok(m, None);
                                        }
                                        Err(e) => state.set_err(e),
                                    }
                                }
                            }
                        }
                    });
                    for a in info.attachments.iter().take(15) {
                        ui.label(egui::RichText::new(format!("• {} ({})", a.name, format_kb(a.size_bytes))).size(11.5));
                    }
                }
            }
        }

        StirlingToolId::AccessibilityAudit => {
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Jalankan Cek Aksesibilitas").clicked() {
                    if let Some(src) = effective_input {
                        match audit::inspect_document(src, effective_pw) {
                            Ok(info) => {
                                let pdfa = audit::run_pdfa_check(&info);
                                let a11y = audit::run_accessibility_check(&info);
                                let issues = a11y.iter().filter(|i| i.status != AuditStatus::Pass).count();
                                let m = format!(
                                    "Cek aksesibilitas selesai: {} aturan lulus, {} perlu perhatian.",
                                    a11y.len() - issues,
                                    issues
                                );
                                *status_out = m.clone();
                                if state.a11y_fix_title.is_empty() {
                                    state.a11y_fix_title = info.title.clone().unwrap_or_default();
                                }
                                state.audit_inspection = Some(info);
                                state.audit_pdfa_items = pdfa;
                                state.audit_a11y_items = a11y;
                                state.set_ok(m, None);
                            }
                            Err(e) => state.set_err(e),
                        }
                    } else {
                        state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                    }
                }
                if state.audit_inspection.is_some()
                    && ui.add_sized([220.0, 34.0], egui::Button::new("Ekspor Laporan Audit (HTML)...")).clicked()
                {
                    if let Some(ref info) = state.audit_inspection {
                        let name = effective_input
                            .and_then(|p| p.file_name())
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "dokumen.pdf".to_string());
                        if let Some(out) = rfd::FileDialog::new()
                            .add_filter("HTML", &["html"])
                            .set_file_name("laporan_aksesibilitas.html")
                            .save_file()
                        {
                            match audit::export_audit_report_html(
                                &name,
                                info,
                                &state.audit_pdfa_items,
                                &state.audit_a11y_items,
                                &out,
                            ) {
                                Ok(()) => {
                                    let m = format!("Laporan disimpan ke {}", out.display());
                                    *status_out = m.clone();
                                    state.set_ok(m, None);
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    }
                }
            });

            if !state.audit_a11y_items.is_empty() {
                ui.add_space(10.0);
                for item in &state.audit_a11y_items {
                    let col = match item.status {
                        AuditStatus::Pass => Color32::from_rgb(74, 222, 128),
                        AuditStatus::Warn => Color32::from_rgb(251, 191, 36),
                        AuditStatus::Fail => Color32::from_rgb(248, 113, 113),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(format!("[{}]", item.status.label())).strong().color(col));
                        ui.label(egui::RichText::new(&item.rule).strong());
                        if item.fixable && item.status != AuditStatus::Pass {
                            ui.label(egui::RichText::new("(dapat diperbaiki)").size(11.0).color(Color32::from_rgb(125, 211, 252)));
                        }
                        ui.label(egui::RichText::new(format!("— {}", item.detail)).size(11.5).color(Color32::from_rgb(175, 185, 200)));
                    });
                }
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Perbaikan Aman Otomatis (Title, /Lang, /Tabs /S)").strong());
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Judul (Title):");
                ui.add_sized([220.0, 24.0], egui::TextEdit::singleline(&mut state.a11y_fix_title));
                ui.label("Bahasa (/Lang):");
                ui.add_sized([70.0, 24.0], egui::TextEdit::singleline(&mut state.a11y_fix_lang));
            });
            ui.checkbox(
                &mut state.a11y_fix_strip_actions,
                "Bersihkan aksi OpenAction / AA / JavaScript berisiko",
            );
            ui.add_space(6.0);
            if ui.add_sized([240.0, 32.0], egui::Button::new("Terapkan Perbaikan & Simpan...")).clicked() {
                if let Some(src) = effective_input {
                    if let Some(out) = rfd::FileDialog::new().set_file_name("accessible.pdf").save_file() {
                        let title_opt = if state.a11y_fix_title.trim().is_empty() {
                            None
                        } else {
                            Some(state.a11y_fix_title.as_str())
                        };
                        match audit::apply_safe_accessibility_fixes(
                            src,
                            effective_pw,
                            title_opt,
                            &state.a11y_fix_lang,
                            state.a11y_fix_strip_actions,
                            &out,
                        ) {
                            Ok((count, st)) => {
                                let m = format!(
                                    "{} perbaikan aman diterapkan ({} halaman, {} ms).",
                                    count, st.pages_processed, st.duration_ms
                                );
                                *status_out = m.clone();
                                state.set_ok(m, Some(out));
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                } else {
                    state.set_err("Pilih berkas PDF sumber terlebih dahulu.".into());
                }
            }
        }

        StirlingToolId::BatchPipeline => {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Preset cepat:").strong());
                if ui.small_button("Kirim Aman").clicked() {
                    state.pipeline_steps = PipelineConfig::preset_safe_share().steps;
                }
                if ui.small_button("Siap Cetak A4").clicked() {
                    state.pipeline_steps = PipelineConfig::preset_print_archive().steps;
                }
                if ui.small_button("Watermark & Aman").clicked() {
                    state.pipeline_steps = PipelineConfig::preset_watermark_secure(
                        &state.pipeline_watermark,
                        &state.pipeline_password,
                    )
                    .steps;
                }
                if ui.small_button("Kosongkan").clicked() {
                    state.pipeline_steps.clear();
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Tambah langkah:");
                if ui.small_button("+ Sanitize").clicked() {
                    state.pipeline_steps.push(PipelineStep::Sanitize(SanitizeOptions::default()));
                }
                if ui.small_button("+ Hapus Blank").clicked() {
                    state.pipeline_steps.push(PipelineStep::RemoveBlankPages);
                }
                if ui.small_button("+ Putar 90°").clicked() {
                    state.pipeline_steps.push(PipelineStep::RotateAll(state.pipeline_rotate_deg));
                }
                if ui.small_button("+ Standar A4").clicked() {
                    state.pipeline_steps.push(PipelineStep::StandardizeSize(StandardPageSize::A4));
                }
                if ui.small_button("+ Nomor Hal.").clicked() {
                    state.pipeline_steps.push(PipelineStep::AddPageNumbers(PageNumberConfig::default()));
                }
                if ui.small_button("+ Watermark").clicked() {
                    state.pipeline_steps.push(PipelineStep::AddWatermark(state.pipeline_watermark.clone()));
                }
                if ui.small_button("+ Kompres").clicked() {
                    state.pipeline_steps.push(PipelineStep::Compress(CompressLevel::Lossless));
                }
                if ui.small_button("+ Grayscale").clicked() {
                    state.pipeline_steps.push(PipelineStep::ConvertGrayscale);
                }
                if ui.small_button("+ Flatten").clicked() {
                    state.pipeline_steps.push(PipelineStep::Flatten);
                }
            });

            ui.add_space(8.0);
            let mut remove_idx = None;
            for (i, step) in state.pipeline_steps.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("{}. {}", i + 1, step.label()));
                    if ui.small_button("×").clicked() {
                        remove_idx = Some(i);
                    }
                });
            }
            if let Some(i) = remove_idx {
                state.pipeline_steps.remove(i);
            }

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("+ Tambah Banyak PDF (Batch)...").clicked() {
                    if let Some(files) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files() {
                        state.pipeline_files.extend(files);
                    }
                }
                if !state.pipeline_files.is_empty() {
                    ui.label(format!("{} berkas siap diproses", state.pipeline_files.len()));
                    if ui.small_button("Bersihkan").clicked() {
                        state.pipeline_files.clear();
                    }
                }
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Jalankan pada 1 PDF...").clicked() {
                    let chosen = effective_input.map(|p| p.to_path_buf()).or_else(|| {
                        rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file()
                    });
                    if let Some(src) = chosen {
                        if let Some(out) = rfd::FileDialog::new().set_file_name("pipeline_output.pdf").save_file() {
                            match pipeline::run_single(&src, effective_pw, &state.pipeline_steps, pdfium, &out) {
                                Ok((orig, out_b, logs)) => {
                                    let m = format!("Pipeline selesai ({} langkah): {} -> {}", logs.len(), format_kb(orig), format_kb(out_b));
                                    *status_out = m.clone();
                                    state.set_ok(m, Some(out));
                                    state.pipeline_report = Some(PipelineRunReport {
                                        files_processed: 1,
                                        files_failed: 0,
                                        total_orig_bytes: orig,
                                        total_out_bytes: out_b,
                                        duration_ms: 0,
                                        logs,
                                    });
                                }
                                Err(e) => state.set_err(e),
                            }
                        }
                    }
                }
                if !state.pipeline_files.is_empty()
                    && ui.add_sized([220.0, 34.0], egui::Button::new("Jalankan Batch ke Folder...")).clicked()
                {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        match pipeline::run_batch(&state.pipeline_files, &state.pipeline_steps, pdfium, &dir) {
                            Ok(rep) => {
                                let m = format!(
                                    "Batch selesai: {} berhasil, {} gagal ({} -> {}, {} ms).",
                                    rep.files_processed, rep.files_failed,
                                    format_kb(rep.total_orig_bytes), format_kb(rep.total_out_bytes), rep.duration_ms
                                );
                                *status_out = m.clone();
                                state.set_ok(m, None);
                                state.pipeline_report = Some(rep);
                            }
                            Err(e) => state.set_err(e),
                        }
                    }
                }
            });

            if let Some(ref rep) = state.pipeline_report {
                ui.add_space(8.0);
                for line in rep.logs.iter().take(12) {
                    ui.label(egui::RichText::new(line).size(11.5).color(Color32::from_rgb(185, 225, 195)));
                }
            }
        }
    }
}
