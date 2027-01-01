//! Stirling-PDF inspired native Rust PDF operations engine.
//!
//! Brings Stirling-PDF's most useful document tools natively into RustPDF with
//! zero JVM, zero Docker, zero LibreOffice/Ghostscript bloat, and 100% offline
//! local execution.

use crate::editor::{append_page_content_stream, resolve_page_dict_cloned, resolve_page_dimensions};
use crate::models::{Annotation, AnnotationTool, ToolkitStats};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use image::codecs::jpeg::JpegEncoder;
use image::{ColorType, DynamicImage, ImageBuffer, Luma, Rgb};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

// ---------------------------------------------------------------------------
// Shared Helpers
// ---------------------------------------------------------------------------

pub(crate) fn load_unlocked(path: &Path, open_password: Option<&str>) -> Result<Document, String> {
    let mut doc = Document::load(path)
        .map_err(|e| format!("Gagal membaca PDF '{}': {}", path.display(), e))?;
    if doc.is_encrypted() {
        let pw = open_password.unwrap_or("");
        doc.decrypt(pw).map_err(|_| {
            "Dokumen terkunci kata sandi. Masukkan kata sandi yang benar atau buka kunci dulu."
                .to_string()
        })?;
        doc.trailer.remove(b"Encrypt");
    }
    Ok(doc)
}

pub(crate) fn save_atomic(doc: &mut Document, output_path: &Path) -> Result<(), String> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let tmp = output_path.with_extension(format!("rpdf_{}.tmp", std::process::id()));
    doc.save(&tmp)
        .map_err(|e| format!("Gagal menyimpan PDF '{}': {}", output_path.display(), e))?;
    if fs::rename(&tmp, output_path).is_err() {
        fs::copy(&tmp, output_path)
            .map_err(|e| format!("Gagal menyalin hasil ke '{}': {}", output_path.display(), e))?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

fn escape_pdf_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if (c as u32) >= 32 && (c as u32) < 127 => out.push(c),
            '—' | '–' => out.push('-'),
            '•' => out.push('*'),
            '\t' => out.push_str("    "),
            c if (c as u32) >= 128 && (c as u32) <= 255 => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

fn ensure_page_font(doc: &mut Document, page_id: ObjectId, font_key: &str, font_id: ObjectId) {
    let mut res_dict = resolve_page_dict_cloned(doc, page_id, b"Resources").unwrap_or_default();
    let mut font_sub = match res_dict.get(b"Font") {
        Ok(Object::Dictionary(d)) => d.clone(),
        Ok(Object::Reference(r)) => doc
            .get_object(*r)
            .and_then(Object::as_dict)
            .cloned()
            .unwrap_or_default(),
        _ => Dictionary::new(),
    };
    font_sub.set(font_key, Object::Reference(font_id));
    res_dict.set("Font", Object::Dictionary(font_sub));
    if let Ok(Object::Dictionary(d)) = doc.get_object_mut(page_id) {
        d.set("Resources", Object::Dictionary(res_dict));
    }
}

fn materialize_page_attrs(doc: &mut Document, page_id: ObjectId) {
    let has_res = doc
        .get_object(page_id)
        .and_then(Object::as_dict)
        .map(|d| d.has(b"Resources"))
        .unwrap_or(false);
    if !has_res {
        if let Some(res) = resolve_page_dict_cloned(doc, page_id, b"Resources") {
            if let Ok(Object::Dictionary(d)) = doc.get_object_mut(page_id) {
                d.set("Resources", Object::Dictionary(res));
            }
        }
    }
    let has_mb = doc
        .get_object(page_id)
        .and_then(Object::as_dict)
        .map(|d| d.has(b"MediaBox"))
        .unwrap_or(false);
    if !has_mb {
        let (w, h) = resolve_page_dimensions(doc, page_id);
        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(page_id) {
            d.set(
                "MediaBox",
                Object::Array(vec![
                    Object::Integer(0),
                    Object::Integer(0),
                    Object::Real(w),
                    Object::Real(h),
                ]),
            );
        }
    }
}

fn rebuild_pages_in_order(doc: &mut Document, ordered_pages: &[usize]) -> Result<(), String> {
    if ordered_pages.is_empty() {
        return Err("Hasil dokumen tidak boleh kosong (0 halaman).".to_string());
    }
    let pages_map = doc.get_pages();
    let mut new_kids = Vec::with_capacity(ordered_pages.len());

    let catalog_pages_id = doc
        .catalog()
        .and_then(|c| c.get(b"Pages"))
        .and_then(Object::as_reference)
        .map_err(|e| format!("Struktur /Pages tidak valid: {}", e))?;

    for &pnum in ordered_pages {
        let &pid = pages_map
            .get(&(pnum as u32))
            .ok_or_else(|| format!("Halaman {} tidak ditemukan", pnum))?;
        materialize_page_attrs(doc, pid);
        // Clone page object if it appears multiple times so duplicates stay independent
        let target_id = if new_kids.iter().any(|o| matches!(o, Object::Reference(r) if *r == pid)) {
            let cloned = doc
                .get_object(pid)
                .map_err(|e| e.to_string())?
                .clone();
            doc.add_object(cloned)
        } else {
            pid
        };
        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(target_id) {
            d.set("Parent", Object::Reference(catalog_pages_id));
        }
        new_kids.push(Object::Reference(target_id));
    }

    let count = new_kids.len() as i64;
    if let Ok(Object::Dictionary(d)) = doc.get_object_mut(catalog_pages_id) {
        d.set("Kids", Object::Array(new_kids));
        d.set("Count", Object::Integer(count));
    }
    doc.prune_objects();
    Ok(())
}

/// Parses page expressions like `"1-3, 5, 7-9"`, `"odd"`, `"even"`, `"all"`, or `"reverse"`.
pub fn parse_page_spec(spec: &str, total_pages: usize) -> Result<Vec<usize>, String> {
    if total_pages == 0 {
        return Err("Dokumen tidak memiliki halaman".to_string());
    }
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") {
        return Ok((1..=total_pages).collect());
    }
    if trimmed.eq_ignore_ascii_case("odd") || trimmed.eq_ignore_ascii_case("ganjil") {
        return Ok((1..=total_pages).filter(|p| p % 2 == 1).collect());
    }
    if trimmed.eq_ignore_ascii_case("even") || trimmed.eq_ignore_ascii_case("genap") {
        let evens: Vec<usize> = (1..=total_pages).filter(|p| p % 2 == 0).collect();
        return if evens.is_empty() {
            Err("Tidak ada halaman genap pada dokumen 1 halaman".to_string())
        } else {
            Ok(evens)
        };
    }
    if trimmed.eq_ignore_ascii_case("reverse") {
        return Ok((1..=total_pages).rev().collect());
    }

    let mut result = Vec::new();
    for part in trimmed.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        if let Some((a_str, b_str)) = token.split_once('-') {
            let a: usize = a_str
                .trim()
                .parse()
                .map_err(|_| format!("Angka halaman tidak valid: '{}'", a_str.trim()))?;
            let b: usize = if b_str.trim().eq_ignore_ascii_case("end") || b_str.trim().is_empty() {
                total_pages
            } else {
                b_str
                    .trim()
                    .parse()
                    .map_err(|_| format!("Angka halaman tidak valid: '{}'", b_str.trim()))?
            };
            if a < 1 || b < 1 || a > total_pages || b > total_pages {
                return Err(format!(
                    "Rentang {}-{} di luar jumlah halaman (1..={})",
                    a, b, total_pages
                ));
            }
            if a <= b {
                result.extend(a..=b);
            } else {
                result.extend((b..=a).rev());
            }
        } else {
            let p: usize = token
                .parse()
                .map_err(|_| format!("Nomor halaman tidak valid: '{}'", token))?;
            if p < 1 || p > total_pages {
                return Err(format!(
                    "Halaman {} di luar jangkauan (1..={})",
                    p, total_pages
                ));
            }
            result.push(p);
        }
    }
    if result.is_empty() {
        return Err("Tidak ada halaman yang dipilih".to_string());
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// 1. Page Operations (Split Every N, Split Spec, Remove, Reverse, Blank)
// ---------------------------------------------------------------------------

/// Splits a PDF into multiple files, each containing up to `chunk_size` pages.
pub fn split_every_n_pages(
    input_path: &Path,
    open_password: Option<&str>,
    chunk_size: usize,
    output_dir: &Path,
) -> Result<(ToolkitStats, Vec<PathBuf>), String> {
    let start = Instant::now();
    if chunk_size == 0 {
        return Err("Jumlah halaman per berkas minimal 1".to_string());
    }
    fs::create_dir_all(output_dir).map_err(|e| format!("Gagal membuat folder tujuan: {}", e))?;
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let base_doc = load_unlocked(input_path, open_password)?;
    let total = base_doc.get_pages().len();
    if total == 0 {
        return Err("Dokumen PDF kosong".to_string());
    }

    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "document".to_string());

    let mut out_files = Vec::new();
    let mut total_out_bytes = 0u64;
    let mut part_idx = 1usize;
    let mut page = 1usize;

    while page <= total {
        let end = (page + chunk_size - 1).min(total);
        let mut part_doc = base_doc.clone();
        let keep: Vec<usize> = (page..=end).collect();
        rebuild_pages_in_order(&mut part_doc, &keep)?;
        let out_file = output_dir.join(format!("{}_part{:03}_p{}-{}.pdf", stem, part_idx, page, end));
        save_atomic(&mut part_doc, &out_file)?;
        total_out_bytes += fs::metadata(&out_file).map(|m| m.len()).unwrap_or(0);
        out_files.push(out_file);
        page = end + 1;
        part_idx += 1;
    }

    Ok((
        ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: total_out_bytes,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: total,
        },
        out_files,
    ))
}

/// Extracts arbitrary page ranges/expressions (`"1-3, 5, odd"`) into one PDF.
pub fn extract_by_spec(
    input_path: &Path,
    open_password: Option<&str>,
    spec: &str,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;
    let total = doc.get_pages().len();
    let keep = parse_page_spec(spec, total)?;
    rebuild_pages_in_order(&mut doc, &keep)?;
    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: keep.len(),
    })
}

/// Removes pages matching `spec` (e.g. `"2, 4-6"`) and saves the remaining document.
pub fn remove_pages_by_spec(
    input_path: &Path,
    open_password: Option<&str>,
    spec: &str,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;
    let total = doc.get_pages().len();
    let remove_set: HashSet<usize> = parse_page_spec(spec, total)?.into_iter().collect();
    let keep: Vec<usize> = (1..=total).filter(|p| !remove_set.contains(p)).collect();
    if keep.is_empty() {
        return Err("Tidak dapat menghapus semua halaman dari dokumen.".to_string());
    }
    rebuild_pages_in_order(&mut doc, &keep)?;
    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: remove_set.len(),
    })
}

/// Reverses page order (`N, N-1, ..., 1`).
pub fn reverse_pages(
    input_path: &Path,
    open_password: Option<&str>,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    extract_by_spec(input_path, open_password, "reverse", output_path)
}

/// Checks whether a page has virtually no drawing/text/image content.
fn is_page_structurally_blank(doc: &Document, page_id: ObjectId, page_num: u32) -> bool {
    // Check if the page has any XObject (images or forms)
    if let Some(res) = resolve_page_dict_cloned(doc, page_id, b"Resources") {
        let has_xobj = match res.get(b"XObject") {
            Ok(Object::Dictionary(d)) => !d.is_empty(),
            Ok(Object::Reference(r)) => doc
                .get_object(*r)
                .and_then(Object::as_dict)
                .map(|d| !d.is_empty())
                .unwrap_or(false),
            _ => false,
        };
        if has_xobj {
            return false;
        }
    }
    // Check extracted text
    if let Ok(text) = doc.extract_text(&[page_num]) {
        if !text.trim().is_empty() {
            return false;
        }
    }
    // Check raw content stream length (non-trivial vector graphics)
    let raw = doc.get_page_content(page_id).unwrap_or_default();
    let non_ws = raw.iter().filter(|b| !b.is_ascii_whitespace()).count();
    non_ws < 12
}

/// Removes blank pages from a PDF and returns `(stats, removed_page_numbers)`.
pub fn remove_blank_pages(
    input_path: &Path,
    open_password: Option<&str>,
    output_path: &Path,
) -> Result<(ToolkitStats, Vec<usize>), String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;
    let pages = doc.get_pages();
    let mut sorted: Vec<(u32, ObjectId)> = pages.into_iter().collect();
    sorted.sort_by_key(|(n, _)| *n);

    let mut keep = Vec::new();
    let mut removed = Vec::new();
    for (pnum, pid) in &sorted {
        if is_page_structurally_blank(&doc, *pid, *pnum) {
            removed.push(*pnum as usize);
        } else {
            keep.push(*pnum as usize);
        }
    }
    if keep.is_empty() {
        return Err("Semua halaman terdeteksi kosong; operasi dibatalkan agar file tidak rusak.".to_string());
    }
    if !removed.is_empty() {
        rebuild_pages_in_order(&mut doc, &keep)?;
    }
    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok((
        ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: keep.len(),
        },
        removed,
    ))
}

// ---------------------------------------------------------------------------
// 2. Page Layout, Numbers, Crop, Resize, Header/Footer, Overlay, N-up
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageNumPosition {
    BottomCenter,
    BottomRight,
    BottomLeft,
    TopCenter,
    TopRight,
    TopLeft,
}

impl PageNumPosition {
    pub fn label(self) -> &'static str {
        match self {
            Self::BottomCenter => "Bawah Tengah",
            Self::BottomRight => "Bawah Kanan",
            Self::BottomLeft => "Bawah Kiri",
            Self::TopCenter => "Atas Tengah",
            Self::TopRight => "Atas Kanan",
            Self::TopLeft => "Atas Kiri",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageNumberConfig {
    pub position: PageNumPosition,
    /// Template supporting `{n}` and `{total}`, e.g. `"{n} / {total}"` or `"Halaman {n}"`.
    pub format: String,
    pub font_size: f32,
    pub margin_pt: f32,
    pub start_number: usize,
    pub skip_first_page: bool,
}

impl Default for PageNumberConfig {
    fn default() -> Self {
        Self {
            position: PageNumPosition::BottomCenter,
            format: "{n} / {total}".to_string(),
            font_size: 11.0,
            margin_pt: 28.0,
            start_number: 1,
            skip_first_page: false,
        }
    }
}

pub fn add_page_numbers(
    input_path: &Path,
    open_password: Option<&str>,
    cfg: &PageNumberConfig,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;
    let pages = doc.get_pages();
    let mut sorted: Vec<(u32, ObjectId)> = pages.into_iter().collect();
    sorted.sort_by_key(|(n, _)| *n);
    let total = sorted.len();

    let mut font_dict = Dictionary::new();
    font_dict.set("Type", "Font");
    font_dict.set("Subtype", "Type1");
    font_dict.set("BaseFont", "Helvetica");
    let font_id = doc.add_object(Object::Dictionary(font_dict));

    let fsize = cfg.font_size.clamp(6.0, 48.0);
    let margin = cfg.margin_pt.clamp(8.0, 144.0);
    let mut processed = 0usize;

    for (idx, (_pnum, page_id)) in sorted.iter().enumerate() {
        if cfg.skip_first_page && idx == 0 {
            continue;
        }
        let num = cfg.start_number + idx;
        let label = cfg
            .format
            .replace("{n}", &num.to_string())
            .replace("{total}", &(cfg.start_number + total - 1).to_string());
        let (w, h) = resolve_page_dimensions(&doc, *page_id);
        let approx_w = label.len() as f32 * fsize * 0.52;
        let x = match cfg.position {
            PageNumPosition::BottomLeft | PageNumPosition::TopLeft => margin,
            PageNumPosition::BottomCenter | PageNumPosition::TopCenter => ((w - approx_w) * 0.5).max(margin),
            PageNumPosition::BottomRight | PageNumPosition::TopRight => (w - margin - approx_w).max(margin),
        };
        let y = match cfg.position {
            PageNumPosition::BottomLeft | PageNumPosition::BottomCenter | PageNumPosition::BottomRight => margin,
            PageNumPosition::TopLeft | PageNumPosition::TopCenter | PageNumPosition::TopRight => (h - margin - fsize).max(margin),
        };
        let safe = escape_pdf_text(&label);
        let content = format!(
            "q\n0.25 0.25 0.25 rg\nBT\n/F_PGNUM {:.1} Tf\n{:.2} {:.2} Td\n({}) Tj\nET\nQ\n",
            fsize, x, y, safe
        );
        let sid = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content.into_bytes())));
        ensure_page_font(&mut doc, *page_id, "F_PGNUM", font_id);
        append_page_content_stream(&mut doc, *page_id, sid);
        processed += 1;
    }

    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: processed,
    })
}

/// Adds clean header and/or footer text across all pages.
pub fn add_header_footer(
    input_path: &Path,
    open_password: Option<&str>,
    header_text: &str,
    footer_text: &str,
    font_size: f32,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    if header_text.trim().is_empty() && footer_text.trim().is_empty() {
        return Err("Isi minimal teks Header atau Footer".to_string());
    }
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;
    let pages = doc.get_pages();
    let mut sorted: Vec<(u32, ObjectId)> = pages.into_iter().collect();
    sorted.sort_by_key(|(n, _)| *n);
    let total = sorted.len();

    let mut font_dict = Dictionary::new();
    font_dict.set("Type", "Font");
    font_dict.set("Subtype", "Type1");
    font_dict.set("BaseFont", "Helvetica");
    let font_id = doc.add_object(Object::Dictionary(font_dict));
    let fsize = font_size.clamp(6.0, 36.0);

    for (idx, (_pnum, page_id)) in sorted.iter().enumerate() {
        let (w, h) = resolve_page_dimensions(&doc, *page_id);
        let mut ops = String::from("q\n0.3 0.3 0.3 rg\n");
        if !header_text.trim().is_empty() {
            let txt = header_text
                .replace("{n}", &(idx + 1).to_string())
                .replace("{total}", &total.to_string());
            let approx_w = txt.len() as f32 * fsize * 0.52;
            let x = ((w - approx_w) * 0.5).max(24.0);
            let y = (h - 24.0 - fsize).max(24.0);
            ops.push_str(&format!(
                "BT\n/F_HF {:.1} Tf\n{:.2} {:.2} Td\n({}) Tj\nET\n",
                fsize,
                x,
                y,
                escape_pdf_text(&txt)
            ));
        }
        if !footer_text.trim().is_empty() {
            let txt = footer_text
                .replace("{n}", &(idx + 1).to_string())
                .replace("{total}", &total.to_string());
            let approx_w = txt.len() as f32 * fsize * 0.52;
            let x = ((w - approx_w) * 0.5).max(24.0);
            ops.push_str(&format!(
                "BT\n/F_HF {:.1} Tf\n{:.2} 22.00 Td\n({}) Tj\nET\n",
                fsize,
                x,
                escape_pdf_text(&txt)
            ));
        }
        ops.push_str("Q\n");
        let sid = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), ops.into_bytes())));
        ensure_page_font(&mut doc, *page_id, "F_HF", font_id);
        append_page_content_stream(&mut doc, *page_id, sid);
    }

    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: total,
    })
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct CropMarginsMm {
    pub top_mm: f32,
    pub bottom_mm: f32,
    pub left_mm: f32,
    pub right_mm: f32,
}

/// Crops pages by removing margins (in millimeters) via `/CropBox` & `/MediaBox`.
pub fn crop_pages(
    input_path: &Path,
    open_password: Option<&str>,
    margins: CropMarginsMm,
    page_spec: &str,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;
    let pages = doc.get_pages();
    let target_set: HashSet<usize> = parse_page_spec(page_spec, pages.len())?.into_iter().collect();

    const MM_TO_PT: f32 = 72.0 / 25.4;
    let l = margins.left_mm.max(0.0) * MM_TO_PT;
    let r = margins.right_mm.max(0.0) * MM_TO_PT;
    let t = margins.top_mm.max(0.0) * MM_TO_PT;
    let b = margins.bottom_mm.max(0.0) * MM_TO_PT;

    let mut processed = 0usize;
    for (pnum, pid) in pages {
        if !target_set.contains(&(pnum as usize)) {
            continue;
        }
        let (w, h) = resolve_page_dimensions(&doc, pid);
        let nx0 = l;
        let ny0 = b;
        let nx1 = w - r;
        let ny1 = h - t;
        if nx1 - nx0 < 36.0 || ny1 - ny0 < 36.0 {
            return Err(format!(
                "Margin crop terlalu besar untuk halaman {} ({:.0}x{:.0} pt)",
                pnum, w, h
            ));
        }
        let rect = Object::Array(vec![
            Object::Real(nx0),
            Object::Real(ny0),
            Object::Real(nx1),
            Object::Real(ny1),
        ]);
        if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(pid) {
            dict.set("CropBox", rect.clone());
            dict.set("MediaBox", rect);
        }
        processed += 1;
    }

    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: processed,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StandardPageSize {
    A4,
    Letter,
    Legal,
    A5,
    A3,
}

impl StandardPageSize {
    pub fn dimensions_pt(self) -> (f32, f32) {
        match self {
            Self::A4 => (595.28, 841.89),
            Self::Letter => (612.0, 792.0),
            Self::Legal => (612.0, 1008.0),
            Self::A5 => (419.53, 595.28),
            Self::A3 => (841.89, 1190.55),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4 (210 × 297 mm)",
            Self::Letter => "Letter (8.5 × 11 in)",
            Self::Legal => "Legal (8.5 × 14 in)",
            Self::A5 => "A5 (148 × 210 mm)",
            Self::A3 => "A3 (297 × 420 mm)",
        }
    }
}

/// Scales and centers every page to a uniform paper size using PDF CTM wrappers.
pub fn standardize_page_size(
    input_path: &Path,
    open_password: Option<&str>,
    target: StandardPageSize,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;
    let (tw, th) = target.dimensions_pt();
    let pages: Vec<(u32, ObjectId)> = doc.get_pages().into_iter().collect();

    for (_pnum, pid) in &pages {
        let (ow, oh) = resolve_page_dimensions(&doc, *pid);
        // Preserve landscape orientation when source is wider than tall
        let (dst_w, dst_h) = if ow > oh { (th, tw) } else { (tw, th) };
        let scale = (dst_w / ow).min(dst_h / oh);
        let dx = (dst_w - ow * scale) * 0.5;
        let dy = (dst_h - oh * scale) * 0.5;

        let prefix = format!("q\n{:.5} 0 0 {:.5} {:.2} {:.2} cm\n", scale, scale, dx, dy);
        let prefix_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), prefix.into_bytes())));
        let suffix_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), b"\nQ\n".to_vec())));

        if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(*pid) {
            let new_contents = match dict.get(b"Contents").cloned() {
                Ok(Object::Array(mut arr)) => {
                    arr.insert(0, Object::Reference(prefix_id));
                    arr.push(Object::Reference(suffix_id));
                    Object::Array(arr)
                }
                Ok(Object::Reference(r)) => Object::Array(vec![
                    Object::Reference(prefix_id),
                    Object::Reference(r),
                    Object::Reference(suffix_id),
                ]),
                _ => Object::Array(vec![Object::Reference(prefix_id), Object::Reference(suffix_id)]),
            };
            dict.set("Contents", new_contents);
            let mb = Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Real(dst_w),
                Object::Real(dst_h),
            ]);
            dict.set("MediaBox", mb.clone());
            dict.set("CropBox", mb);
        }
    }

    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: pages.len(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NupLayout {
    TwoUp,
    FourUp,
}

/// Packs 2 or 4 pages per A4 sheet via high-resolution PDFium rendering into JPEG streams.
pub fn nup_pages(
    input_path: &Path,
    open_password: Option<&str>,
    layout: NupLayout,
    pdfium: &Pdfium,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let pdf_doc = pdfium
        .load_pdf_from_file(input_path, open_password)
        .map_err(|e| format!("Gagal memuat PDF dengan PDFium: {:?}", e))?;
    let total_pages = pdf_doc.pages().len() as usize;
    if total_pages == 0 {
        return Err("Dokumen kosong".to_string());
    }

    let (cols, rows, sheet_w, sheet_h) = match layout {
        NupLayout::TwoUp => (2usize, 1usize, 841.89f32, 595.28f32), // Landscape A4
        NupLayout::FourUp => (2usize, 2usize, 595.28f32, 841.89f32), // Portrait A4
    };
    let per_sheet = cols * rows;
    let margin = 20.0f32;
    let gap = 12.0f32;
    let cell_w = (sheet_w - margin * 2.0 - gap * (cols as f32 - 1.0)) / cols as f32;
    let cell_h = (sheet_h - margin * 2.0 - gap * (rows as f32 - 1.0)) / rows as f32;

    let render_cfg = PdfRenderConfig::new()
        .set_target_width(1200)
        .render_form_data(true)
        .render_annotations(true);

    let mut out_doc = Document::with_version("1.7");
    let pages_id = out_doc.new_object_id();
    let mut sheet_ids = Vec::new();

    for chunk_start in (0..total_pages).step_by(per_sheet) {
        let mut xobjs = Dictionary::new();
        let mut content = String::new();

        for slot in 0..per_sheet {
            let p_idx = chunk_start + slot;
            if p_idx >= total_pages {
                break;
            }
            let page = pdf_doc
                .pages()
                .get(p_idx as i32)
                .map_err(|e| format!("Gagal baca halaman {}: {:?}", p_idx + 1, e))?;
            let bmp = page
                .render_with_config(&render_cfg)
                .map_err(|e| format!("Gagal render halaman {}: {:?}", p_idx + 1, e))?;
            let img = bmp
                .as_image()
                .map_err(|e| format!("Gagal konversi halaman {}: {:?}", p_idx + 1, e))?
                .into_rgb8();
            let (iw, ih) = (img.width(), img.height());
            let mut jpeg_buf = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut jpeg_buf, 82);
            enc.encode(img.as_raw(), iw, ih, ColorType::Rgb8.into())
                .map_err(|e| format!("Gagal encode JPEG: {}", e))?;

            let mut img_dict = Dictionary::new();
            img_dict.set("Type", "XObject");
            img_dict.set("Subtype", "Image");
            img_dict.set("Width", Object::Integer(iw as i64));
            img_dict.set("Height", Object::Integer(ih as i64));
            img_dict.set("ColorSpace", "DeviceRGB");
            img_dict.set("BitsPerComponent", Object::Integer(8));
            img_dict.set("Filter", "DCTDecode");
            let img_id = out_doc.add_object(Object::Stream(Stream::new(img_dict, jpeg_buf)));
            let xname = format!("Im{}", slot);
            xobjs.set(xname.clone(), Object::Reference(img_id));

            let c = slot % cols;
            let r = slot / cols;
            let scale = (cell_w / iw as f32).min(cell_h / ih as f32);
            let draw_w = iw as f32 * scale;
            let draw_h = ih as f32 * scale;
            let cx = margin + c as f32 * (cell_w + gap) + (cell_w - draw_w) * 0.5;
            let cy = sheet_h - margin - (r as f32 + 1.0) * cell_h - r as f32 * gap
                + (cell_h - draw_h) * 0.5;

            content.push_str(&format!(
                "q\n{:.2} 0 0 {:.2} {:.2} {:.2} cm\n/{} Do\nQ\n",
                draw_w, draw_h, cx, cy, xname
            ));
        }

        let cid = out_doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content.into_bytes())));
        let mut res = Dictionary::new();
        res.set("XObject", Object::Dictionary(xobjs));
        let mut page_dict = Dictionary::new();
        page_dict.set("Type", "Page");
        page_dict.set("Parent", Object::Reference(pages_id));
        page_dict.set(
            "MediaBox",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Real(sheet_w),
                Object::Real(sheet_h),
            ]),
        );
        page_dict.set("Contents", Object::Reference(cid));
        page_dict.set("Resources", Object::Dictionary(res));
        let sid = out_doc.add_object(Object::Dictionary(page_dict));
        sheet_ids.push(Object::Reference(sid));
    }

    let mut pages_dict = Dictionary::new();
    pages_dict.set("Type", "Pages");
    pages_dict.set("Count", Object::Integer(sheet_ids.len() as i64));
    pages_dict.set("Kids", Object::Array(sheet_ids));
    out_doc.objects.insert(pages_id, Object::Dictionary(pages_dict));
    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", Object::Reference(pages_id));
    let cat_id = out_doc.add_object(Object::Dictionary(catalog));
    out_doc.trailer.set("Root", Object::Reference(cat_id));

    save_atomic(&mut out_doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: total_pages,
    })
}

// ---------------------------------------------------------------------------
// 3. Security, Privacy, Sanitize, Unlock, Metadata, Flatten, Auto-Redact
// ---------------------------------------------------------------------------

/// Removes password protection and saves a clean unlocked PDF.
pub fn unlock_pdf(
    input_path: &Path,
    password: &str,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, Some(password))?;
    let page_count = doc.get_pages().len();
    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: page_count,
    })
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SanitizeOptions {
    pub remove_javascript: bool,
    pub remove_embedded_files: bool,
    pub remove_actions_and_links: bool,
    pub remove_metadata: bool,
    pub remove_annotations: bool,
}

impl Default for SanitizeOptions {
    fn default() -> Self {
        Self {
            remove_javascript: true,
            remove_embedded_files: true,
            remove_actions_and_links: true,
            remove_metadata: true,
            remove_annotations: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SanitizeReport {
    pub js_removed: usize,
    pub actions_removed: usize,
    pub attachments_removed: usize,
    pub metadata_removed: usize,
    pub annotations_removed: usize,
}

impl SanitizeReport {
    pub fn total_removed(&self) -> usize {
        self.js_removed
            + self.actions_removed
            + self.attachments_removed
            + self.metadata_removed
            + self.annotations_removed
    }
}

/// Deeply sanitizes a PDF against embedded JS, auto-run actions, hidden attachments, and metadata leaks.
pub fn sanitize_pdf(
    input_path: &Path,
    open_password: Option<&str>,
    opts: SanitizeOptions,
    output_path: &Path,
) -> Result<(ToolkitStats, SanitizeReport), String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;
    let mut report = SanitizeReport::default();

    if opts.remove_metadata {
        if doc.trailer.remove(b"Info").is_some() {
            report.metadata_removed += 1;
        }
    }

    let obj_ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
    for id in obj_ids {
        if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(id) {
            if opts.remove_javascript {
                if dict.remove(b"JS").is_some() {
                    report.js_removed += 1;
                }
                if dict.remove(b"JavaScript").is_some() {
                    report.js_removed += 1;
                }
            }
            if opts.remove_actions_and_links {
                for key in [&b"OpenAction"[..], &b"AA"[..], &b"Launch"[..], &b"URI"[..], &b"GoToR"[..]] {
                    if dict.remove(key).is_some() {
                        report.actions_removed += 1;
                    }
                }
            }
            if opts.remove_embedded_files {
                for key in [&b"EmbeddedFiles"[..], &b"EF"[..], &b"XFA"[..]] {
                    if dict.remove(key).is_some() {
                        report.attachments_removed += 1;
                    }
                }
            }
            if opts.remove_metadata && dict.remove(b"Metadata").is_some() {
                report.metadata_removed += 1;
            }
            if opts.remove_annotations && dict.remove(b"Annots").is_some() {
                report.annotations_removed += 1;
            }
        }
    }

    doc.prune_objects();
    let page_count = doc.get_pages().len();
    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok((
        ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: page_count,
        },
        report,
    ))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MetadataEdit {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub creator: String,
    pub producer: String,
    pub strip_all: bool,
}

/// Updates or completely strips document metadata (`/Info` + XMP `/Metadata`).
pub fn edit_metadata(
    input_path: &Path,
    open_password: Option<&str>,
    meta: &MetadataEdit,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;

    if meta.strip_all {
        doc.trailer.remove(b"Info");
        if let Ok(cat_id) = doc.trailer.get(b"Root").and_then(Object::as_reference) {
            if let Ok(Object::Dictionary(cat)) = doc.get_object_mut(cat_id) {
                cat.remove(b"Metadata");
            }
        }
    } else {
        let mut info = Dictionary::new();
        let set_field = |d: &mut Dictionary, k: &str, v: &str| {
            if !v.trim().is_empty() {
                d.set(k, Object::String(v.as_bytes().to_vec(), StringFormat::Literal));
            }
        };
        set_field(&mut info, "Title", &meta.title);
        set_field(&mut info, "Author", &meta.author);
        set_field(&mut info, "Subject", &meta.subject);
        set_field(&mut info, "Keywords", &meta.keywords);
        set_field(&mut info, "Creator", &meta.creator);
        set_field(&mut info, "Producer", &meta.producer);
        let info_id = doc.add_object(Object::Dictionary(info));
        doc.trailer.set("Info", Object::Reference(info_id));
    }

    doc.prune_objects();
    let page_count = doc.get_pages().len();
    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: page_count,
    })
}

/// Automatically searches for keywords (case-insensitive) via PDFium and permanently
/// raster-redacts all occurrences so secret text is physically destroyed.
pub fn auto_redact_keywords(
    input_path: &Path,
    open_password: Option<&str>,
    keywords: &[String],
    pdfium: &Pdfium,
    output_path: &Path,
) -> Result<(ToolkitStats, usize), String> {
    let start = Instant::now();
    let clean_kws: Vec<String> = keywords
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if clean_kws.is_empty() {
        return Err("Masukkan minimal satu kata kunci untuk disensor.".to_string());
    }
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let pdf_doc = pdfium
        .load_pdf_from_file(input_path, open_password)
        .map_err(|e| format!("Gagal memuat PDF dengan PDFium: {:?}", e))?;

    let total_pages = pdf_doc.pages().len() as usize;
    let mut redactions: Vec<Annotation> = Vec::new();

    for (idx, page) in pdf_doc.pages().iter().enumerate() {
        let p_num = idx + 1;
        let pw = page.width().value.max(1.0);
        let ph = page.height().value.max(1.0);
        if let Ok(text_page) = page.text() {
            for kw in &clean_kws {
                if let Ok(search) = text_page.search(kw, &PdfSearchOptions::new()) {
                    for segs in search.iter(PdfSearchDirection::SearchForward) {
                        for seg in segs.iter() {
                            let b = seg.bounds();
                            let x0 = b.left().value.clamp(0.0, pw);
                            let x1 = b.right().value.clamp(0.0, pw);
                            // Convert PDF bottom-up Y to editor's top-down coordinates
                            let y0 = (ph - b.top().value).clamp(0.0, ph);
                            let y1 = (ph - b.bottom().value).clamp(0.0, ph);
                            redactions.push(Annotation {
                                page: p_num,
                                tool: AnnotationTool::Redact,
                                points: vec![(x0, y0), (x1, y1)],
                                color_rgba: [0, 0, 0, 255],
                                thickness: 1.0,
                                text: None,
                                rect_mode: true,
                            });
                        }
                    }
                }
            }
        }
    }

    let hits = redactions.len();
    if hits == 0 {
        return Err("Tidak ditemukan kecocokan kata kunci di dokumen ini.".to_string());
    }

    let order: Vec<usize> = (1..=total_pages).collect();
    let rotations = std::collections::HashMap::new();
    crate::editor::save_edited_document(
        input_path,
        open_password,
        &order,
        &rotations,
        &redactions,
        None,
        Some(pdfium),
        output_path,
    )?;

    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok((
        ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: total_pages,
        },
        hits,
    ))
}

// ---------------------------------------------------------------------------
// 4. Advanced Compression, Grayscale, Markdown/HTML/Text, Image Extraction, Diff, Repair
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompressLevel {
    /// Lossless: prunes orphan objects, removes metadata/thumbs, max-level Flate recompression.
    Lossless,
    /// Balanced: re-encodes pages via PDFium to compact JPEG (Q=75, 1400px wide).
    Balanced,
    /// Aggressive: compact JPEG (Q=52, 1050px wide) — best for huge scanned PDFs.
    Aggressive,
}

impl CompressLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lossless => "Level 1: Lossless (Teks Tajam, Tanpa Raster)",
            Self::Balanced => "Level 2: Seimbang (JPEG 75% · Ideal untuk Scan)",
            Self::Aggressive => "Level 3: Maksimal (JPEG 52% · Ukuran Terkecil)",
        }
    }
}

/// Renders every page of `input_path` into a freshly built JPEG-compressed PDF (optionally grayscale).
fn rasterize_pdf_compact(
    input_path: &Path,
    open_password: Option<&str>,
    target_width: i32,
    jpeg_quality: u8,
    grayscale: bool,
    pdfium: &Pdfium,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let pdf_doc = pdfium
        .load_pdf_from_file(input_path, open_password)
        .map_err(|e| format!("Gagal membuka PDF di PDFium: {:?}", e))?;
    let total_pages = pdf_doc.pages().len() as usize;
    if total_pages == 0 {
        return Err("Dokumen kosong".to_string());
    }

    let render_cfg = PdfRenderConfig::new()
        .set_target_width(target_width)
        .render_form_data(true)
        .render_annotations(true);

    let mut out_doc = Document::with_version("1.7");
    let pages_id = out_doc.new_object_id();
    let mut page_ids = Vec::with_capacity(total_pages);

    for (idx, page) in pdf_doc.pages().iter().enumerate() {
        let pw = page.width().value.max(1.0);
        let ph = page.height().value.max(1.0);
        let bmp = page
            .render_with_config(&render_cfg)
            .map_err(|e| format!("Gagal render halaman {}: {:?}", idx + 1, e))?;
        let dyn_img = bmp
            .as_image()
            .map_err(|e| format!("Gagal konversi halaman {}: {:?}", idx + 1, e))?;

        let mut jpeg_buf = Vec::new();
        let (iw, ih, color_space) = if grayscale {
            let gray = dyn_img.into_luma8();
            let (w, h) = (gray.width(), gray.height());
            let mut enc = JpegEncoder::new_with_quality(&mut jpeg_buf, jpeg_quality);
            enc.encode(gray.as_raw(), w, h, ColorType::L8.into())
                .map_err(|e| format!("Gagal encode JPEG grayscale: {}", e))?;
            (w, h, "DeviceGray")
        } else {
            let rgb = dyn_img.into_rgb8();
            let (w, h) = (rgb.width(), rgb.height());
            let mut enc = JpegEncoder::new_with_quality(&mut jpeg_buf, jpeg_quality);
            enc.encode(rgb.as_raw(), w, h, ColorType::Rgb8.into())
                .map_err(|e| format!("Gagal encode JPEG: {}", e))?;
            (w, h, "DeviceRGB")
        };

        let mut img_dict = Dictionary::new();
        img_dict.set("Type", "XObject");
        img_dict.set("Subtype", "Image");
        img_dict.set("Width", Object::Integer(iw as i64));
        img_dict.set("Height", Object::Integer(ih as i64));
        img_dict.set("ColorSpace", color_space);
        img_dict.set("BitsPerComponent", Object::Integer(8));
        img_dict.set("Filter", "DCTDecode");
        let img_id = out_doc.add_object(Object::Stream(Stream::new(img_dict, jpeg_buf)));

        let content = format!("q\n{:.2} 0 0 {:.2} 0 0 cm\n/Im0 Do\nQ\n", pw, ph);
        let cid = out_doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content.into_bytes())));
        let mut xobjs = Dictionary::new();
        xobjs.set("Im0", Object::Reference(img_id));
        let mut res = Dictionary::new();
        res.set("XObject", Object::Dictionary(xobjs));

        let mut pdict = Dictionary::new();
        pdict.set("Type", "Page");
        pdict.set("Parent", Object::Reference(pages_id));
        pdict.set(
            "MediaBox",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Real(pw),
                Object::Real(ph),
            ]),
        );
        pdict.set("Contents", Object::Reference(cid));
        pdict.set("Resources", Object::Dictionary(res));
        let pid = out_doc.add_object(Object::Dictionary(pdict));
        page_ids.push(Object::Reference(pid));
    }

    let mut pages_dict = Dictionary::new();
    pages_dict.set("Type", "Pages");
    pages_dict.set("Count", Object::Integer(page_ids.len() as i64));
    pages_dict.set("Kids", Object::Array(page_ids));
    out_doc.objects.insert(pages_id, Object::Dictionary(pages_dict));
    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", Object::Reference(pages_id));
    let cat_id = out_doc.add_object(Object::Dictionary(catalog));
    out_doc.trailer.set("Root", Object::Reference(cat_id));

    save_atomic(&mut out_doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: total_pages,
    })
}

/// Multi-level Stirling-style PDF compressor.
pub fn compress_advanced(
    input_path: &Path,
    open_password: Option<&str>,
    level: CompressLevel,
    pdfium: Option<&Pdfium>,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    match level {
        CompressLevel::Lossless => {
            let start = Instant::now();
            let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
            let mut doc = load_unlocked(input_path, open_password)?;
            doc.prune_objects();
            doc.delete_zero_length_streams();

            // Recompress FlateDecode & uncompressed streams at Compression::best()
            for obj in doc.objects.values_mut() {
                if let Object::Stream(stream) = obj {
                    let is_image = stream
                        .dict
                        .get(b"Subtype")
                        .and_then(Object::as_name)
                        .map(|n| n == b"Image")
                        .unwrap_or(false);
                    if is_image {
                        continue;
                    }
                    let has_filter = stream.dict.has(b"Filter");
                    let is_flate = stream
                        .dict
                        .get(b"Filter")
                        .and_then(Object::as_name)
                        .map(|n| n == b"FlateDecode")
                        .unwrap_or(false);
                    if !has_filter || is_flate {
                        if let Ok(raw) = if is_flate {
                            stream.decompressed_content()
                        } else {
                            Ok(stream.content.clone())
                        } {
                            let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
                            if enc.write_all(&raw).is_ok() {
                                if let Ok(best) = enc.finish() {
                                    if best.len() < stream.content.len() || !has_filter {
                                        stream.dict.set("Filter", "FlateDecode");
                                        stream.set_content(best);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            doc.renumber_objects();
            let page_count = doc.get_pages().len();
            save_atomic(&mut doc, output_path)?;
            let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
            Ok(ToolkitStats {
                original_size_bytes: orig_size,
                output_size_bytes: out_size,
                duration_ms: start.elapsed().as_millis(),
                pages_processed: page_count,
            })
        }
        CompressLevel::Balanced => {
            let pdfium = pdfium.ok_or("Engine PDFium diperlukan untuk kompresi Level 2")?;
            rasterize_pdf_compact(input_path, open_password, 1400, 75, false, pdfium, output_path)
        }
        CompressLevel::Aggressive => {
            let pdfium = pdfium.ok_or("Engine PDFium diperlukan untuk kompresi Level 3")?;
            rasterize_pdf_compact(input_path, open_password, 1050, 52, false, pdfium, output_path)
        }
    }
}

/// Converts a PDF to crisp Grayscale (Black & White) PDF.
pub fn convert_to_grayscale(
    input_path: &Path,
    open_password: Option<&str>,
    pdfium: &Pdfium,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    rasterize_pdf_compact(input_path, open_password, 1600, 82, true, pdfium, output_path)
}

/// Flattens annotations & AcroForm fields into static non-editable PDF pages.
pub fn flatten_pdf(
    input_path: &Path,
    open_password: Option<&str>,
    pdfium: Option<&Pdfium>,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    if let Some(pdfium) = pdfium {
        return rasterize_pdf_compact(input_path, open_password, 1650, 88, false, pdfium, output_path);
    }
    // Structural fallback when PDFium is unavailable: strip editable form & annotation hooks
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;
    if let Ok(cat_id) = doc.trailer.get(b"Root").and_then(Object::as_reference) {
        if let Ok(Object::Dictionary(cat)) = doc.get_object_mut(cat_id) {
            cat.remove(b"AcroForm");
        }
    }
    for (_, pid) in doc.get_pages() {
        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(pid) {
            d.remove(b"Annots");
        }
    }
    doc.prune_objects();
    let page_count = doc.get_pages().len();
    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: page_count,
    })
}

/// Exports PDF text into clean structured Markdown (`.md`).
pub fn export_to_markdown(
    input_path: &Path,
    open_password: Option<&str>,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let doc = load_unlocked(input_path, open_password)?;
    let mut pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    pages.sort();

    let title = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Document".to_string());
    let mut md = format!("# {}\n\n", title);
    for &p in &pages {
        md.push_str(&format!("## Halaman {}\n\n", p));
        if let Ok(txt) = doc.extract_text(&[p]) {
            let cleaned = txt.trim();
            if cleaned.is_empty() {
                md.push_str("*(Tidak ada teks terdeteksi pada halaman ini)*\n\n");
            } else {
                md.push_str(cleaned);
                md.push_str("\n\n");
            }
        }
        md.push_str("---\n\n");
    }
    fs::write(output_path, md.as_bytes()).map_err(|e| format!("Gagal menyimpan Markdown: {}", e))?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: pages.len(),
    })
}

/// Exports PDF text into a clean standalone HTML document (`.html`).
pub fn export_to_html(
    input_path: &Path,
    open_password: Option<&str>,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let doc = load_unlocked(input_path, open_password)?;
    let mut pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    pages.sort();

    let title = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Document".to_string());
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let mut html = format!(
        "<!DOCTYPE html>\n<html lang=\"id\"><head><meta charset=\"utf-8\"><title>{}</title>\
        <style>body{{font-family:system-ui,sans-serif;max-width:860px;margin:2rem auto;padding:0 1rem;line-height:1.6;color:#222;background:#f7f7f9}}\
        section{{background:#fff;padding:1.5rem 2rem;margin-bottom:1.5rem;border-radius:10px;box-shadow:0 2px 8px rgba(0,0,0,.06)}}\
        h2{{margin-top:0;font-size:1rem;color:#666;border-bottom:1px solid #eee;padding-bottom:.4rem}}\
        pre{{white-space:pre-wrap;font-family:inherit;margin:0}}</style></head><body><h1>{}</h1>\n",
        esc(&title),
        esc(&title)
    );
    for &p in &pages {
        let text = doc.extract_text(&[p]).unwrap_or_default();
        html.push_str(&format!(
            "<section><h2>Halaman {}</h2><pre>{}</pre></section>\n",
            p,
            esc(text.trim())
        ));
    }
    html.push_str("</body></html>\n");
    fs::write(output_path, html.as_bytes()).map_err(|e| format!("Gagal menyimpan HTML: {}", e))?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: pages.len(),
    })
}

/// Converts Markdown or Plain Text directly into a clean, multi-page A4 PDF (100% pure Rust).
pub fn text_or_markdown_to_pdf(
    source_text: &str,
    doc_title: &str,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();

    let mut f_reg = Dictionary::new();
    f_reg.set("Type", "Font");
    f_reg.set("Subtype", "Type1");
    f_reg.set("BaseFont", "Helvetica");
    let f_reg_id = doc.add_object(Object::Dictionary(f_reg));

    let mut f_bold = Dictionary::new();
    f_bold.set("Type", "Font");
    f_bold.set("Subtype", "Type1");
    f_bold.set("BaseFont", "Helvetica-Bold");
    let f_bold_id = doc.add_object(Object::Dictionary(f_bold));

    // Layout: A4 (595 x 842 pt), 56 pt margin
    let (pw, ph, margin) = (595.28f32, 841.89f32, 56.0f32);
    let max_line_w = pw - margin * 2.0;

    // Represent laid-out lines as (font_key, font_size, text, extra_gap_before)
    let mut styled_lines: Vec<(&'static str, f32, String, f32)> = Vec::new();
    for raw_line in source_text.lines() {
        let line = raw_line.trim_end();
        if line.trim().is_empty() {
            styled_lines.push(("F1", 11.0, String::new(), 4.0));
            continue;
        }
        let (font_key, size, gap, content) = if let Some(h) = line.strip_prefix("### ") {
            ("F2", 13.0, 8.0, h.trim().to_string())
        } else if let Some(h) = line.strip_prefix("## ") {
            ("F2", 16.0, 10.0, h.trim().to_string())
        } else if let Some(h) = line.strip_prefix("# ") {
            ("F2", 20.0, 12.0, h.trim().to_string())
        } else if let Some(b) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            ("F1", 11.0, 1.0, format!("  * {}", b.trim()))
        } else {
            ("F1", 11.0, 0.0, line.to_string())
        };

        let max_chars = ((max_line_w / (size * 0.52)) as usize).max(20);
        let words: Vec<&str> = content.split_whitespace().collect();
        let mut cur = String::new();
        let mut first = true;
        for w in words {
            if !cur.is_empty() && cur.len() + 1 + w.len() > max_chars {
                styled_lines.push((font_key, size, std::mem::take(&mut cur), if first { gap } else { 0.0 }));
                first = false;
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(w);
        }
        if !cur.is_empty() {
            styled_lines.push((font_key, size, cur, if first { gap } else { 0.0 }));
        }
    }

    if styled_lines.is_empty() {
        styled_lines.push(("F1", 11.0, String::new(), 0.0));
    }

    // Paginate into A4 pages
    let mut page_streams: Vec<String> = Vec::new();
    let mut cur_ops = String::new();
    let mut y = ph - margin;

    for (font_key, size, text, gap) in styled_lines {
        let leading = size * 1.42;
        if y - gap - leading < margin + 16.0 {
            page_streams.push(std::mem::take(&mut cur_ops));
            y = ph - margin;
        }
        y -= gap;
        if !text.is_empty() {
            cur_ops.push_str(&format!(
                "BT\n/{} {:.1} Tf\n{:.2} {:.2} Td\n({}) Tj\nET\n",
                font_key,
                size,
                margin,
                y - size,
                escape_pdf_text(&text)
            ));
        }
        y -= leading;
    }
    if !cur_ops.is_empty() || page_streams.is_empty() {
        page_streams.push(cur_ops);
    }

    let total_pages = page_streams.len();
    let mut page_refs = Vec::with_capacity(total_pages);
    for (idx, mut ops) in page_streams.into_iter().enumerate() {
        // Subtle page number footer
        ops.push_str(&format!(
            "q\n0.45 0.45 0.45 rg\nBT\n/F1 9.5 Tf\n{:.2} 28.00 Td\n({} / {}) Tj\nET\nQ\n",
            pw * 0.5 - 15.0,
            idx + 1,
            total_pages
        ));
        let cid = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), ops.into_bytes())));
        let mut fonts = Dictionary::new();
        fonts.set("F1", Object::Reference(f_reg_id));
        fonts.set("F2", Object::Reference(f_bold_id));
        let mut res = Dictionary::new();
        res.set("Font", Object::Dictionary(fonts));
        let mut pdict = Dictionary::new();
        pdict.set("Type", "Page");
        pdict.set("Parent", Object::Reference(pages_id));
        pdict.set(
            "MediaBox",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Real(pw),
                Object::Real(ph),
            ]),
        );
        pdict.set("Contents", Object::Reference(cid));
        pdict.set("Resources", Object::Dictionary(res));
        let pid = doc.add_object(Object::Dictionary(pdict));
        page_refs.push(Object::Reference(pid));
    }

    let mut pages_dict = Dictionary::new();
    pages_dict.set("Type", "Pages");
    pages_dict.set("Count", Object::Integer(total_pages as i64));
    pages_dict.set("Kids", Object::Array(page_refs));
    doc.objects.insert(pages_id, Object::Dictionary(pages_dict));

    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", Object::Reference(pages_id));
    let cat_id = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(cat_id));

    if !doc_title.trim().is_empty() {
        let mut info = Dictionary::new();
        info.set("Title", Object::String(doc_title.as_bytes().to_vec(), StringFormat::Literal));
        info.set("Producer", Object::String(b"RustPDF Native Suite".to_vec(), StringFormat::Literal));
        let iid = doc.add_object(Object::Dictionary(info));
        doc.trailer.set("Info", Object::Reference(iid));
    }

    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: source_text.len() as u64,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: total_pages,
    })
}

/// Extracts all embedded `/Image` XObjects directly from inside a PDF into `output_dir`.
pub fn extract_embedded_images(
    input_path: &Path,
    open_password: Option<&str>,
    output_dir: &Path,
) -> Result<(ToolkitStats, Vec<PathBuf>), String> {
    let start = Instant::now();
    fs::create_dir_all(output_dir).map_err(|e| format!("Gagal membuat folder tujuan: {}", e))?;
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let doc = load_unlocked(input_path, open_password)?;
    let mut extracted = Vec::new();
    let mut total_out_bytes = 0u64;
    let mut idx = 1usize;

    for obj in doc.objects.values() {
        let Object::Stream(stream) = obj else { continue };
        let is_img = stream
            .dict
            .get(b"Subtype")
            .and_then(Object::as_name)
            .map(|n| n == b"Image")
            .unwrap_or(false);
        if !is_img {
            continue;
        }
        let filter_name = stream
            .dict
            .get(b"Filter")
            .and_then(Object::as_name)
            .ok();

        if filter_name == Some(&b"DCTDecode"[..]) {
            let out = output_dir.join(format!("image_{:03}.jpg", idx));
            fs::write(&out, &stream.content).map_err(|e| e.to_string())?;
            total_out_bytes += stream.content.len() as u64;
            extracted.push(out);
            idx += 1;
            continue;
        }

        let w = stream.dict.get(b"Width").and_then(Object::as_i64).unwrap_or(0) as u32;
        let h = stream.dict.get(b"Height").and_then(Object::as_i64).unwrap_or(0) as u32;
        if w == 0 || h == 0 {
            continue;
        }
        let raw = match stream.decompressed_content() {
            Ok(b) => b,
            Err(_) => stream.content.clone(),
        };
        let cs = stream.dict.get(b"ColorSpace").and_then(Object::as_name).ok();
        let dyn_img_opt: Option<DynamicImage> = if cs == Some(&b"DeviceGray"[..])
            && raw.len() == (w as usize * h as usize)
        {
            ImageBuffer::<Luma<u8>, _>::from_raw(w, h, raw).map(DynamicImage::ImageLuma8)
        } else if raw.len() == (w as usize * h as usize * 3) {
            ImageBuffer::<Rgb<u8>, _>::from_raw(w, h, raw).map(DynamicImage::ImageRgb8)
        } else {
            None
        };
        if let Some(img) = dyn_img_opt {
            let out = output_dir.join(format!("image_{:03}.png", idx));
            if img.save(&out).is_ok() {
                total_out_bytes += fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
                extracted.push(out);
                idx += 1;
            }
        }
    }

    if extracted.is_empty() {
        return Err("Tidak ditemukan gambar tertanam yang dapat diekstrak pada PDF ini.".to_string());
    }

    Ok((
        ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: total_out_bytes,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: extracted.len(),
        },
        extracted,
    ))
}

#[derive(Debug, Clone)]
pub struct PageDiff {
    pub page: usize,
    pub added_lines: Vec<String>,
    pub removed_lines: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PdfCompareReport {
    pub file_a: String,
    pub file_b: String,
    pub pages_a: usize,
    pub pages_b: usize,
    pub size_a: u64,
    pub size_b: u64,
    pub page_diffs: Vec<PageDiff>,
}

/// Compares two PDFs page-by-page and reports text additions/removals.
pub fn compare_pdfs(
    path_a: &Path,
    path_b: &Path,
) -> Result<PdfCompareReport, String> {
    let size_a = fs::metadata(path_a).map(|m| m.len()).unwrap_or(0);
    let size_b = fs::metadata(path_b).map(|m| m.len()).unwrap_or(0);
    let doc_a = load_unlocked(path_a, None)?;
    let doc_b = load_unlocked(path_b, None)?;
    let pages_a = doc_a.get_pages().len();
    let pages_b = doc_b.get_pages().len();
    let max_p = pages_a.max(pages_b);

    let mut page_diffs = Vec::new();
    for p in 1..=max_p {
        let ta = if p <= pages_a {
            doc_a.extract_text(&[p as u32]).unwrap_or_default()
        } else {
            String::new()
        };
        let tb = if p <= pages_b {
            doc_b.extract_text(&[p as u32]).unwrap_or_default()
        } else {
            String::new()
        };
        let lines_a: BTreeMap<String, usize> = ta
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .fold(BTreeMap::new(), |mut acc, l| {
                *acc.entry(l).or_insert(0) += 1;
                acc
            });
        let lines_b: BTreeMap<String, usize> = tb
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .fold(BTreeMap::new(), |mut acc, l| {
                *acc.entry(l).or_insert(0) += 1;
                acc
            });

        let mut added = Vec::new();
        let mut removed = Vec::new();
        for (line, cnt_b) in &lines_b {
            let cnt_a = lines_a.get(line).copied().unwrap_or(0);
            if cnt_b > &cnt_a {
                added.push(line.clone());
            }
        }
        for (line, cnt_a) in &lines_a {
            let cnt_b = lines_b.get(line).copied().unwrap_or(0);
            if cnt_a > &cnt_b {
                removed.push(line.clone());
            }
        }
        if !added.is_empty() || !removed.is_empty() {
            page_diffs.push(PageDiff {
                page: p,
                added_lines: added,
                removed_lines: removed,
            });
        }
    }

    Ok(PdfCompareReport {
        file_a: path_a.file_name().unwrap_or_default().to_string_lossy().to_string(),
        file_b: path_b.file_name().unwrap_or_default().to_string_lossy().to_string(),
        pages_a,
        pages_b,
        size_a,
        size_b,
        page_diffs,
    })
}

/// Repairs a PDF by pruning broken/orphan objects, rebuilding XRef table, and rewriting clean PDF 1.7.
pub fn repair_pdf(
    input_path: &Path,
    open_password: Option<&str>,
    pdfium: Option<&Pdfium>,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    if let Ok(mut doc) = load_unlocked(input_path, open_password) {
        doc.prune_objects();
        doc.delete_zero_length_streams();
        doc.renumber_objects();
        let page_count = doc.get_pages().len();
        if page_count > 0 && save_atomic(&mut doc, output_path).is_ok() {
            let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
            return Ok(ToolkitStats {
                original_size_bytes: orig_size,
                output_size_bytes: out_size,
                duration_ms: start.elapsed().as_millis(),
                pages_processed: page_count,
            });
        }
    }
    // Fallback: rebuild cleanly by rasterizing via PDFium if lopdf failed on corrupt XRef
    let pdfium = pdfium.ok_or("Dokumen rusak berat dan PDFium tidak tersedia untuk rekonstruksi.")?;
    rasterize_pdf_compact(input_path, open_password, 1650, 90, false, pdfium, output_path)
}

/// Overlays page 1 of `overlay_path` (e.g. letterhead or stamp PDF) onto every page of `base_path`.
pub fn overlay_pdf(
    base_path: &Path,
    open_password: Option<&str>,
    overlay_path: &Path,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(base_path).map(|m| m.len()).unwrap_or(0);
    let mut base_doc = load_unlocked(base_path, open_password)?;
    let mut ov_doc = load_unlocked(overlay_path, None)?;

    let ov_pages = ov_doc.get_pages();
    let &ov_pid = ov_pages
        .get(&1)
        .ok_or("Berkas overlay tidak memiliki halaman 1")?;
    let (ov_w, ov_h) = resolve_page_dimensions(&ov_doc, ov_pid);
    let ov_content = ov_doc
        .get_page_content(ov_pid)
        .map_err(|e| format!("Gagal membaca konten overlay: {}", e))?;
    let ov_res = resolve_page_dict_cloned(&ov_doc, ov_pid, b"Resources").unwrap_or_default();

    // Copy all objects from overlay doc with non-colliding IDs
    let offset = base_doc.max_id + 1;
    ov_doc.renumber_objects_with(offset);
    let ov_res_renum = ov_doc
        .get_pages()
        .get(&1)
        .and_then(|pid| resolve_page_dict_cloned(&ov_doc, *pid, b"Resources"))
        .unwrap_or(ov_res);
    for (id, obj) in ov_doc.objects {
        base_doc.objects.insert(id, obj);
    }
    base_doc.max_id = base_doc.objects.keys().map(|(id, _)| *id).max().unwrap_or(offset);

    // Build Form XObject from overlay page 1
    let mut xobj_dict = Dictionary::new();
    xobj_dict.set("Type", "XObject");
    xobj_dict.set("Subtype", "Form");
    xobj_dict.set("FormType", Object::Integer(1));
    xobj_dict.set(
        "BBox",
        Object::Array(vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Real(ov_w),
            Object::Real(ov_h),
        ]),
    );
    xobj_dict.set("Resources", Object::Dictionary(ov_res_renum));
    let form_id = base_doc.add_object(Object::Stream(Stream::new(xobj_dict, ov_content)));

    let pages: Vec<(u32, ObjectId)> = base_doc.get_pages().into_iter().collect();
    for (_pnum, pid) in &pages {
        let (pw, ph) = resolve_page_dimensions(&base_doc, *pid);
        let sx = pw / ov_w.max(1.0);
        let sy = ph / ov_h.max(1.0);
        let mut res_dict = resolve_page_dict_cloned(&base_doc, *pid, b"Resources").unwrap_or_default();
        let mut xsub = match res_dict.get(b"XObject") {
            Ok(Object::Dictionary(d)) => d.clone(),
            Ok(Object::Reference(r)) => base_doc
                .get_object(*r)
                .and_then(Object::as_dict)
                .cloned()
                .unwrap_or_default(),
            _ => Dictionary::new(),
        };
        xsub.set("RPDF_OV", Object::Reference(form_id));
        res_dict.set("XObject", Object::Dictionary(xsub));
        if let Ok(Object::Dictionary(d)) = base_doc.get_object_mut(*pid) {
            d.set("Resources", Object::Dictionary(res_dict));
        }
        let draw = format!("q\n{:.5} 0 0 {:.5} 0 0 cm\n/RPDF_OV Do\nQ\n", sx, sy);
        let sid = base_doc.add_object(Object::Stream(Stream::new(Dictionary::new(), draw.into_bytes())));
        append_page_content_stream(&mut base_doc, *pid, sid);
    }

    save_atomic(&mut base_doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: pages.len(),
    })
}

/// Walks up the /Parent chain and returns the first value found for `key`.
fn find_inherited_attr(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut current = doc
        .get_object(page_id)
        .and_then(Object::as_dict)
        .ok()?
        .get(b"Parent")
        .and_then(Object::as_reference)
        .ok();
    let mut depth = 0;
    while let Some(id) = current {
        depth += 1;
        if depth > 32 {
            break;
        }
        let dict = doc.get_object(id).and_then(Object::as_dict).ok()?;
        if let Ok(val) = dict.get(key) {
            let resolved = match val {
                Object::Reference(r) => doc.get_object(*r).ok().cloned().unwrap_or(Object::Null),
                other => other.clone(),
            };
            return Some(resolved);
        }
        current = dict.get(b"Parent").and_then(Object::as_reference).ok();
    }
    None
}

/// Inserts a blank page at `insert_position` (1-based index of the new page;
/// `1` inserts at the very beginning, values `> total_pages` append at the end).
pub fn insert_blank_page(
    input_path: &Path,
    open_password: Option<&str>,
    insert_position: usize,
    page_size: StandardPageSize,
    output_path: &Path,
) -> Result<ToolkitStats, String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;

    let pages_map: BTreeMap<u32, ObjectId> = doc.get_pages();
    let mut ordered_pages: Vec<ObjectId> = pages_map.values().copied().collect();
    if ordered_pages.is_empty() {
        return Err("Dokumen sumber tidak memiliki halaman.".to_string());
    }

    let pages_root_id = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"Pages").ok())
        .and_then(|o| o.as_reference().ok())
        .ok_or_else(|| "Struktur /Pages root tidak ditemukan.".to_string())?;

    let (pw, ph) = page_size.dimensions_pt();
    let blank_stream = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), Vec::new())));
    let mut page_dict = Dictionary::new();
    page_dict.set("Type", Object::Name(b"Page".to_vec()));
    page_dict.set("Parent", Object::Reference(pages_root_id));
    page_dict.set(
        "MediaBox",
        Object::Array(vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Real(pw),
            Object::Real(ph),
        ]),
    );
    page_dict.set("Resources", Object::Dictionary(Dictionary::new()));
    page_dict.set("Contents", Object::Reference(blank_stream));
    let blank_page_id = doc.add_object(Object::Dictionary(page_dict));

    // Copy inherited attributes onto each page before flattening, otherwise pages
    // that rely on an intermediate /Pages node lose fonts, size, or rotation.
    for &pid in &ordered_pages {
        materialize_page_attrs(&mut doc, pid);
        for key in [b"CropBox".as_slice(), b"Rotate".as_slice()] {
            let has_key = doc
                .get_object(pid)
                .and_then(Object::as_dict)
                .map(|d| d.has(key))
                .unwrap_or(true);
            if has_key {
                continue;
            }
            if let Some(val) = find_inherited_attr(&doc, pid, key) {
                if let Ok(Object::Dictionary(d)) = doc.get_object_mut(pid) {
                    d.set(key.to_vec(), val);
                }
            }
        }
    }

    let idx = insert_position.saturating_sub(1).min(ordered_pages.len());
    ordered_pages.insert(idx, blank_page_id);

    // Ensure every retained page points directly to the flattened root /Pages
    for &pid in &ordered_pages {
        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(pid) {
            d.set("Parent", Object::Reference(pages_root_id));
        }
    }

    if let Ok(Object::Dictionary(root_pages)) = doc.get_object_mut(pages_root_id) {
        root_pages.set(
            "Kids",
            Object::Array(ordered_pages.iter().copied().map(Object::Reference).collect()),
        );
        root_pages.set("Count", Object::Integer(ordered_pages.len() as i64));
    }

    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok(ToolkitStats {
        original_size_bytes: orig_size,
        output_size_bytes: out_size,
        duration_ms: start.elapsed().as_millis(),
        pages_processed: ordered_pages.len(),
    })
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    fn make_multi_page_pdf(pages_text: &[&str], path: &Path) {
        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let mut kids = Vec::new();
        for text in pages_text {
            let content = if text.is_empty() {
                Vec::new()
            } else {
                format!("BT /F1 14 Tf 72 720 Td ({}) Tj ET", escape_pdf_text(text)).into_bytes()
            };
            let cid = doc.add_object(Stream::new(dictionary! {}, content));
            let pid = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Contents" => cid,
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
            });
            kids.push(pid.into());
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => pages_text.len() as i64,
            }),
        );
        let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", cat);
        doc.save(path).unwrap();
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rustpdf_st_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn page_spec_parsing_handles_ranges_odd_even_reverse() {
        assert_eq!(parse_page_spec("1-3, 5", 6).unwrap(), vec![1, 2, 3, 5]);
        assert_eq!(parse_page_spec("odd", 5).unwrap(), vec![1, 3, 5]);
        assert_eq!(parse_page_spec("even", 5).unwrap(), vec![2, 4]);
        assert_eq!(parse_page_spec("reverse", 4).unwrap(), vec![4, 3, 2, 1]);
        assert_eq!(parse_page_spec("3-1", 5).unwrap(), vec![3, 2, 1]);
        assert!(parse_page_spec("1-9", 5).is_err());
    }

    #[test]
    fn split_reverse_remove_and_blank_detection() {
        let dir = temp_dir("pages");
        let src = dir.join("sample.pdf");
        make_multi_page_pdf(&["Page One", "", "Page Three", "Page Four"], &src);

        // Blank page removal should remove page 2
        let no_blank = dir.join("noblank.pdf");
        let (_, removed) = remove_blank_pages(&src, None, &no_blank).unwrap();
        assert_eq!(removed, vec![2]);
        let doc = Document::load(&no_blank).unwrap();
        assert_eq!(doc.get_pages().len(), 3);

        // Reverse pages
        let rev = dir.join("rev.pdf");
        reverse_pages(&no_blank, None, &rev).unwrap();
        let rev_doc = Document::load(&rev).unwrap();
        assert!(rev_doc.extract_text(&[1]).unwrap().contains("Page Four"));
        assert!(rev_doc.extract_text(&[3]).unwrap().contains("Page One"));

        // Split every 2 pages
        let split_dir = dir.join("chunks");
        let (_, files) = split_every_n_pages(&src, None, 2, &split_dir).unwrap();
        assert_eq!(files.len(), 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_strips_javascript_actions_and_metadata() {
        let dir = temp_dir("sanitize");
        let src = dir.join("dirty.pdf");
        make_multi_page_pdf(&["Hello"], &src);
        let mut doc = Document::load(&src).unwrap();
        let cat_id = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
        if let Ok(Object::Dictionary(cat)) = doc.get_object_mut(cat_id) {
            cat.set("OpenAction", Object::Dictionary(dictionary! { "S" => "JavaScript", "JS" => "app.alert('xss')" }));
        }
        let info_id = doc.add_object(dictionary! { "Author" => "Secret Person" });
        doc.trailer.set("Info", Object::Reference(info_id));
        doc.save(&src).unwrap();

        let clean = dir.join("clean.pdf");
        let (_, rep) = sanitize_pdf(&src, None, SanitizeOptions::default(), &clean).unwrap();
        assert!(rep.actions_removed >= 1);
        assert!(rep.metadata_removed >= 1);
        let reloaded = Document::load(&clean).unwrap();
        assert!(reloaded.trailer.get(b"Info").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn page_numbers_crop_markdown_and_compare_work() {
        let dir = temp_dir("misc");
        let md_pdf = dir.join("from_md.pdf");
        text_or_markdown_to_pdf("# Laporan\n\nIni paragraf pertama.\n- Poin satu\n- Poin dua", "Laporan", &md_pdf).unwrap();

        let numbered = dir.join("numbered.pdf");
        add_page_numbers(&md_pdf, None, &PageNumberConfig::default(), &numbered).unwrap();
        let doc = Document::load(&numbered).unwrap();
        assert!(doc.extract_text(&[1]).unwrap().contains("1 / 1"));

        let md_out = dir.join("out.md");
        export_to_markdown(&numbered, None, &md_out).unwrap();
        let md_txt = fs::read_to_string(&md_out).unwrap();
        assert!(md_txt.contains("Laporan"));

        // Compare two slightly different PDFs
        let b_pdf = dir.join("b.pdf");
        text_or_markdown_to_pdf("# Laporan\n\nIni paragraf kedua yang baru.", "Laporan B", &b_pdf).unwrap();
        let cmp = compare_pdfs(&md_pdf, &b_pdf).unwrap();
        assert_eq!(cmp.page_diffs.len(), 1);
        assert!(!cmp.page_diffs[0].added_lines.is_empty());

        // Crop pages
        let cropped = dir.join("cropped.pdf");
        crop_pages(
            &md_pdf,
            None,
            CropMarginsMm { top_mm: 10.0, bottom_mm: 10.0, left_mm: 10.0, right_mm: 10.0 },
            "all",
            &cropped,
        )
        .unwrap();
        let cdoc = Document::load(&cropped).unwrap();
        let &pid = cdoc.get_pages().get(&1).unwrap();
        let (cw, ch) = resolve_page_dimensions(&cdoc, pid);
        assert!(cw < 595.0 && ch < 841.0);

        // Insert blank page at position 2
        let with_blank = dir.join("with_blank.pdf");
        let st = insert_blank_page(&md_pdf, None, 2, StandardPageSize::A4, &with_blank).unwrap();
        assert_eq!(st.pages_processed, 2);
        let bdoc = Document::load(&with_blank).unwrap();
        assert_eq!(bdoc.get_pages().len(), 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn insert_blank_page_keeps_inherited_attributes_in_nested_page_tree() {
        let dir = std::env::temp_dir().join(format!("rustpdf_nested_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("nested.pdf");

        // Root /Pages -> intermediate /Pages (holds Resources, MediaBox, Rotate) -> page
        let mut doc = Document::with_version("1.7");
        let root_id = doc.new_object_id();
        let mid_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let cid = doc.add_object(Stream::new(
            dictionary! {},
            b"BT /F1 14 Tf 72 500 Td (Halo) Tj ET".to_vec(),
        ));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => mid_id, "Contents" => cid,
        });
        doc.objects.insert(mid_id, Object::Dictionary(dictionary! {
            "Type" => "Pages", "Parent" => root_id, "Kids" => vec![page_id.into()], "Count" => 1,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Rotate" => 90,
        }));
        doc.objects.insert(root_id, Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => vec![mid_id.into()], "Count" => 1,
        }));
        let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root_id });
        doc.trailer.set("Root", cat);
        doc.save(&src).unwrap();

        let out = dir.join("out.pdf");
        insert_blank_page(&src, None, 1, StandardPageSize::A4, &out).unwrap();

        let odoc = Document::load(&out).unwrap();
        let pages = odoc.get_pages();
        assert_eq!(pages.len(), 2);
        let orig = odoc.get_object(*pages.get(&2).unwrap()).unwrap().as_dict().unwrap();
        assert!(orig.has(b"Resources"), "inherited Resources must be kept");
        assert!(orig.has(b"MediaBox"), "inherited MediaBox must be kept");
        assert_eq!(orig.get(b"Rotate").unwrap().as_i64().unwrap(), 90);

        let _ = fs::remove_dir_all(&dir);
    }
}
