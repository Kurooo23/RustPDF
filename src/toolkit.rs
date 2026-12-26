use crate::editor::{append_page_content_stream, resolve_page_dict_cloned, resolve_page_dimensions};
use crate::models::ToolkitStats;
use crate::security::{self, Permissions};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use pdfium_render::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct PdfToolkit;

#[allow(dead_code)]
impl PdfToolkit {
    /// Materializes inherited `/Resources` and `/MediaBox` onto a page node so it
    /// can be safely moved to a new `/Pages` root without losing fonts or dimensions.
    fn materialize_inherited_page_attrs(doc: &mut Document, page_id: ObjectId) {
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

    /// Merge multiple PDF files into a single destination file
    pub fn merge(files: &[PathBuf], output_path: &Path) -> Result<ToolkitStats, String> {
        let start = Instant::now();
        if files.is_empty() {
            return Err("Daftar berkas PDF untuk digabungkan kosong".to_string());
        }

        let mut max_id = 1;
        let mut p_documents = Vec::new();
        let mut orig_total_bytes = 0u64;

        for file in files {
            orig_total_bytes += fs::metadata(file).map(|m| m.len()).unwrap_or(0);
            let mut doc = Document::load(file)
                .map_err(|e| format!("Gagal membaca {}: {}", file.display(), e))?;
            if doc.is_encrypted() && doc.decrypt("").is_err() {
                return Err(format!(
                    "Berkas '{}' terkunci kata sandi. Buka dan simpan tanpa sandi terlebih dahulu.",
                    file.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
            doc.trailer.remove(b"Encrypt");
            for (_, pid) in doc.get_pages() {
                Self::materialize_inherited_page_attrs(&mut doc, pid);
            }
            doc.renumber_objects_with(max_id);
            max_id = doc.max_id + 1;
            p_documents.push(doc);
        }

        let mut initial_doc = p_documents.remove(0);
        let catalog_pages_id = initial_doc
            .catalog()
            .and_then(|c| c.get(b"Pages"))
            .and_then(Object::as_reference)
            .map_err(|e| e.to_string())?;

        let mut all_page_refs: Vec<Object> = initial_doc
            .get_pages()
            .into_values()
            .map(|pid| {
                if let Ok(Object::Dictionary(d)) = initial_doc.get_object_mut(pid) {
                    d.set("Parent", Object::Reference(catalog_pages_id));
                }
                Object::Reference(pid)
            })
            .collect();

        for doc in p_documents {
            let doc_pages = doc.get_pages();
            for (id, object) in doc.objects {
                initial_doc.objects.insert(id, object);
            }
            for (_page_num, page_id) in doc_pages {
                if let Ok(Object::Dictionary(d)) = initial_doc.get_object_mut(page_id) {
                    d.set("Parent", Object::Reference(catalog_pages_id));
                }
                all_page_refs.push(Object::Reference(page_id));
            }
        }

        let total_pages = all_page_refs.len();
        if let Ok(Object::Dictionary(dict)) = initial_doc.get_object_mut(catalog_pages_id) {
            dict.set("Kids", Object::Array(all_page_refs));
            dict.set("Count", Object::Integer(total_pages as i64));
        }

        initial_doc
            .save(output_path)
            .map_err(|e| format!("Gagal menyimpan PDF gabungan: {}", e))?;

        let output_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
        Ok(ToolkitStats {
            original_size_bytes: orig_total_bytes,
            output_size_bytes: output_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: total_pages,
        })
    }

    /// Rotate selected pages by 90, 180, or 270 degrees
    pub fn rotate_pages(
        input_path: &Path,
        pages_to_rotate: &[usize],
        angle: i32,
        output_path: &Path,
    ) -> Result<ToolkitStats, String> {
        let start = Instant::now();
        let mut doc = Document::load(input_path)
            .map_err(|e| format!("Gagal membuka PDF: {}", e))?;

        let pages = doc.get_pages();
        for (page_num, page_id) in pages {
            if pages_to_rotate.is_empty() || pages_to_rotate.contains(&(page_num as usize)) {
                if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(page_id) {
                    let current_rot = dict
                        .get(b"Rotate")
                        .and_then(|o| o.as_i64())
                        .unwrap_or(0);
                    let new_rot = (current_rot + angle as i64).rem_euclid(360);
                    dict.set("Rotate", Object::Integer(new_rot));
                }
            }
        }

        let tmp = output_path.with_extension("rot_tmp.pdf");
        doc.save(&tmp)
            .map_err(|e| format!("Gagal menyimpan perubahan rotasi: {}", e))?;
        if fs::rename(&tmp, output_path).is_err() {
            let _ = fs::copy(&tmp, output_path);
            let _ = fs::remove_file(&tmp);
        }

        let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
        let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);

        Ok(ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: pages_to_rotate.len(),
        })
    }

    /// Split PDF: extract a range of pages into a new document
    pub fn extract_pages(
        input_path: &Path,
        start_page: usize,
        end_page: usize,
        output_path: &Path,
    ) -> Result<ToolkitStats, String> {
        let start = Instant::now();
        let mut doc = Document::load(input_path)
            .map_err(|e| format!("Gagal membaca dokumen: {}", e))?;

        let pages = doc.get_pages();
        let page_count = pages.len();

        if start_page < 1 || end_page > page_count || start_page > end_page {
            return Err(format!(
                "Rentang halaman tidak valid: {}-{} (Total dokumen: {} halaman)",
                start_page, end_page, page_count
            ));
        }

        for (&_p, &pid) in &pages {
            Self::materialize_inherited_page_attrs(&mut doc, pid);
        }

        let mut pages_to_delete = Vec::new();
        for (page_num, _) in &pages {
            let p = *page_num as usize;
            if p < start_page || p > end_page {
                pages_to_delete.push(*page_num);
            }
        }

        doc.delete_pages(&pages_to_delete);
        doc.prune_objects();
        doc.save(output_path)
            .map_err(|e| format!("Gagal menyimpan hasil ekstrak: {}", e))?;

        let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
        let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);

        Ok(ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: (end_page - start_page + 1),
        })
    }

    /// Compress and optimize document streams
    pub fn compress_pdf(input_path: &Path, output_path: &Path) -> Result<ToolkitStats, String> {
        let start = Instant::now();
        let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
        let mut doc = Document::load(input_path)
            .map_err(|e| format!("Gagal membaca dokumen: {}", e))?;

        doc.prune_objects();
        doc.delete_zero_length_streams();
        doc.renumber_objects();
        doc.compress();

        let tmp = output_path.with_extension("cmp_tmp.pdf");
        doc.save(&tmp)
            .map_err(|e| format!("Gagal menyimpan PDF terkompresi: {}", e))?;
        if fs::rename(&tmp, output_path).is_err() {
            let _ = fs::copy(&tmp, output_path);
            let _ = fs::remove_file(&tmp);
        }

        let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);

        Ok(ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: doc.get_pages().len(),
        })
    }

    /// Reorder pages, apply per-page rotations, and prune deleted pages
    pub fn reorder_and_save(
        input_path: &Path,
        new_page_order: &[usize],
        rotations: &HashMap<usize, i32>,
        output_path: &Path,
    ) -> Result<ToolkitStats, String> {
        let start = Instant::now();
        let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
        crate::editor::save_edited_document(
            input_path,
            None,
            new_page_order,
            rotations,
            &[],
            None,
            None,
            output_path,
        )?;
        let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);

        Ok(ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: new_page_order.len(),
        })
    }

    /// Encrypts a PDF with a real password and permission flags
    pub fn protect_pdf(
        input_path: &Path,
        open_password: Option<&str>,
        user_password: &str,
        owner_password: &str,
        permissions: Permissions,
        output_path: &Path,
    ) -> Result<ToolkitStats, String> {
        let start = Instant::now();
        let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
        let mut doc = Document::load(input_path)
            .map_err(|e| format!("Gagal membaca dokumen: {}", e))?;

        if doc.is_encrypted() {
            doc.decrypt(open_password.unwrap_or(""))
                .map_err(|e| format!("Gagal membuka kunci dokumen asli: {}", e))?;
            doc.trailer.remove(b"Encrypt");
        }

        let page_count = doc.get_pages().len();
        security::encrypt_document(&mut doc, user_password, owner_password, permissions)?;

        let tmp = output_path.with_extension("prot_tmp.pdf");
        doc.save(&tmp)
            .map_err(|e| format!("Gagal menyimpan PDF terenkripsi: {}", e))?;
        if fs::rename(&tmp, output_path).is_err() {
            let _ = fs::copy(&tmp, output_path);
            let _ = fs::remove_file(&tmp);
        }

        let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
        Ok(ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: page_count,
        })
    }

    /// Export every page of PDF to high-resolution PNG images
    pub fn export_pdf_to_images(
        pdf_path: &Path,
        output_dir: &Path,
        pdfium: &Pdfium,
    ) -> Result<ToolkitStats, String> {
        let start = Instant::now();
        let pdf_doc = pdfium
            .load_pdf_from_file(pdf_path, None)
            .map_err(|e| format!("Gagal membaca PDF dengan PDFium: {:?}", e))?;

        let total_pages = pdf_doc.pages().len() as usize;
        let render_config = PdfRenderConfig::new()
            .set_target_width(1600)
            .render_form_data(true)
            .render_annotations(true);

        for (idx, page) in pdf_doc.pages().iter().enumerate() {
            let bitmap = page
                .render_with_config(&render_config)
                .map_err(|e| format!("Gagal me-render halaman {}: {:?}", idx + 1, e))?;
            let dyn_img = bitmap
                .as_image()
                .map_err(|e| format!("Gagal konversi halaman {}: {:?}", idx + 1, e))?;
            let out_file = output_dir.join(format!("page_{:03}.png", idx + 1));
            dyn_img
                .save(&out_file)
                .map_err(|e| format!("Gagal menyimpan {}: {}", out_file.display(), e))?;
        }

        Ok(ToolkitStats {
            original_size_bytes: fs::metadata(pdf_path).map(|m| m.len()).unwrap_or(0),
            output_size_bytes: 0,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: total_pages,
        })
    }

    /// Extract all document text into a clean text file
    pub fn extract_all_text(input_path: &Path, output_path: &Path) -> Result<ToolkitStats, String> {
        let start = Instant::now();
        let doc = Document::load(input_path)
            .map_err(|e| format!("Gagal membaca dokumen: {}", e))?;

        let pages = doc.get_pages();
        let mut sorted_pages: Vec<u32> = pages.keys().copied().collect();
        sorted_pages.sort();

        let mut full_text = String::new();
        full_text.push_str(&format!(
            "=== DOKUMEN: {} ===\n\n",
            input_path.file_name().unwrap_or_default().to_string_lossy()
        ));

        for &p in &sorted_pages {
            full_text.push_str(&format!("--- [Halaman {}] ---\n", p));
            if let Ok(text) = doc.extract_text(&[p]) {
                full_text.push_str(&text);
                full_text.push('\n');
            }
            full_text.push('\n');
        }

        fs::write(output_path, full_text.as_bytes())
            .map_err(|e| format!("Gagal menyimpan teks: {}", e))?;

        let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
        let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);

        Ok(ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: sorted_pages.len(),
        })
    }

    /// Add semi-transparent diagonal watermark across all pages without wiping
    /// indirect `/Resources` or `/Font` dictionaries.
    pub fn add_text_watermark(
        input_path: &Path,
        watermark_text: &str,
        output_path: &Path,
    ) -> Result<ToolkitStats, String> {
        let start = Instant::now();
        let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
        let mut doc = Document::load(input_path)
            .map_err(|e| format!("Gagal membaca dokumen: {}", e))?;

        let pages = doc.get_pages();
        let safe_text = watermark_text
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");

        let mut font_dict = Dictionary::new();
        font_dict.set("Type", "Font");
        font_dict.set("Subtype", "Type1");
        font_dict.set("BaseFont", "Helvetica-Bold");
        let font_id = doc.add_object(Object::Dictionary(font_dict));

        let mut gs_dict = Dictionary::new();
        gs_dict.set("Type", "ExtGState");
        gs_dict.set("ca", Object::Real(0.25));
        gs_dict.set("CA", Object::Real(0.25));
        let gs_id = doc.add_object(Object::Dictionary(gs_dict));

        let wm_stream_content = format!(
            "q\n/GS_WM gs\n0.55 0.55 0.55 rg\nBT\n/F_WM 52 Tf\n0.7071 0.7071 -0.7071 0.7071 140 240 Tm\n({}) Tj\nET\nQ\n",
            safe_text
        );
        let stream = Stream::new(Dictionary::new(), wm_stream_content.into_bytes());
        let wm_stream_id = doc.add_object(Object::Stream(stream));

        for (_p_num, page_id) in &pages {
            // Safely resolve /Resources and /Font even when stored as indirect references
            let mut res_dict =
                resolve_page_dict_cloned(&doc, *page_id, b"Resources").unwrap_or_default();

            let mut font_subdict = match res_dict.get(b"Font") {
                Ok(Object::Dictionary(d)) => d.clone(),
                Ok(Object::Reference(r)) => doc
                    .get_object(*r)
                    .and_then(Object::as_dict)
                    .cloned()
                    .unwrap_or_default(),
                _ => Dictionary::new(),
            };
            font_subdict.set("F_WM", Object::Reference(font_id));
            res_dict.set("Font", Object::Dictionary(font_subdict));

            let mut gs_subdict = match res_dict.get(b"ExtGState") {
                Ok(Object::Dictionary(d)) => d.clone(),
                Ok(Object::Reference(r)) => doc
                    .get_object(*r)
                    .and_then(Object::as_dict)
                    .cloned()
                    .unwrap_or_default(),
                _ => Dictionary::new(),
            };
            gs_subdict.set("GS_WM", Object::Reference(gs_id));
            res_dict.set("ExtGState", Object::Dictionary(gs_subdict));

            if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(*page_id) {
                dict.set("Resources", Object::Dictionary(res_dict));
            }
            append_page_content_stream(&mut doc, *page_id, wm_stream_id);
        }

        let tmp = output_path.with_extension("wm_tmp.pdf");
        doc.save(&tmp)
            .map_err(|e| format!("Gagal menyimpan PDF: {}", e))?;
        if fs::rename(&tmp, output_path).is_err() {
            let _ = fs::copy(&tmp, output_path);
            let _ = fs::remove_file(&tmp);
        }

        let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);

        Ok(ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: pages.len(),
        })
    }

    /// Convert multiple image files (JPG, PNG) into a single PDF document
    pub fn images_to_pdf(
        image_paths: &[PathBuf],
        output_path: &Path,
    ) -> Result<ToolkitStats, String> {
        let start = Instant::now();
        if image_paths.is_empty() {
            return Err("Pilih minimal satu berkas gambar".to_string());
        }

        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let mut page_ids = Vec::new();

        for img_path in image_paths {
            let dyn_img = image::open(img_path)
                .map_err(|e| format!("Gagal membaca gambar {}: {}", img_path.display(), e))?;
            let (w, h) = (dyn_img.width(), dyn_img.height());
            let rgb_img = dyn_img.into_rgb8();
            let raw_bytes = rgb_img.into_raw();

            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder
                .write_all(&raw_bytes)
                .map_err(|e| e.to_string())?;
            let compressed_data = encoder.finish().map_err(|e| e.to_string())?;

            let mut img_dict = Dictionary::new();
            img_dict.set("Type", "XObject");
            img_dict.set("Subtype", "Image");
            img_dict.set("Width", Object::Integer(w as i64));
            img_dict.set("Height", Object::Integer(h as i64));
            img_dict.set("ColorSpace", "DeviceRGB");
            img_dict.set("BitsPerComponent", Object::Integer(8));
            img_dict.set("Filter", "FlateDecode");

            let img_stream = Stream::new(img_dict, compressed_data);
            let img_id = doc.add_object(Object::Stream(img_stream));

            let content = format!("q\n{} 0 0 {} 0 0 cm\n/Im0 Do\nQ\n", w, h);
            let content_stream = Stream::new(Dictionary::new(), content.into_bytes());
            let content_id = doc.add_object(Object::Stream(content_stream));

            let mut xobject_dict = Dictionary::new();
            xobject_dict.set("Im0", Object::Reference(img_id));
            let mut res_dict = Dictionary::new();
            res_dict.set("XObject", Object::Dictionary(xobject_dict));

            let mut page_dict = Dictionary::new();
            page_dict.set("Type", "Page");
            page_dict.set("Parent", Object::Reference(pages_id));
            page_dict.set(
                "MediaBox",
                Object::Array(vec![
                    Object::Integer(0),
                    Object::Integer(0),
                    Object::Integer(w as i64),
                    Object::Integer(h as i64),
                ]),
            );
            page_dict.set("Contents", Object::Reference(content_id));
            page_dict.set("Resources", Object::Dictionary(res_dict));

            let page_id = doc.add_object(Object::Dictionary(page_dict));
            page_ids.push(Object::Reference(page_id));
        }

        let mut pages_dict = Dictionary::new();
        pages_dict.set("Type", "Pages");
        pages_dict.set("Kids", Object::Array(page_ids));
        pages_dict.set("Count", Object::Integer(image_paths.len() as i64));
        doc.objects.insert(pages_id, Object::Dictionary(pages_dict));

        let mut catalog_dict = Dictionary::new();
        catalog_dict.set("Type", "Catalog");
        catalog_dict.set("Pages", Object::Reference(pages_id));
        let catalog_id = doc.add_object(Object::Dictionary(catalog_dict));
        doc.trailer.set("Root", Object::Reference(catalog_id));

        doc.save(output_path)
            .map_err(|e| format!("Gagal menyimpan PDF dari gambar: {}", e))?;

        let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
        Ok(ToolkitStats {
            original_size_bytes: 0,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: image_paths.len(),
        })
    }
}
