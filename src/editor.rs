//! In-place PDF document editor: writes annotations (highlights, ink strokes,
//! signatures, text notes), true redactions (destroying underlying text on
//! redacted pages), page rotations, and page reordering/deletions directly into
//! a PDF file (Save / Save As).

use crate::models::{Annotation, AnnotationTool};
use crate::security::{self, Permissions};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use pdfium_render::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;

/// Resolves a dictionary entry on a page, walking up `/Parent` if inherited
/// and dereferencing indirect object references.
pub fn resolve_page_dict_cloned(
    doc: &Document,
    page_id: ObjectId,
    key: &[u8],
) -> Option<Dictionary> {
    let mut cur_id = Some(page_id);
    let mut depth = 0;
    while let Some(id) = cur_id {
        if depth > 16 {
            break;
        }
        depth += 1;
        let dict = doc.get_object(id).and_then(Object::as_dict).ok()?;
        if let Ok(val) = dict.get(key) {
            match val {
                Object::Dictionary(d) => return Some(d.clone()),
                Object::Reference(r) => {
                    if let Ok(Object::Dictionary(d)) = doc.get_object(*r) {
                        return Some(d.clone());
                    }
                }
                _ => {}
            }
        }
        cur_id = dict.get(b"Parent").and_then(Object::as_reference).ok();
    }
    None
}

/// Resolves `(width, height)` in PDF points from a page's `/MediaBox` (walking
/// `/Parent` if inherited). Defaults to A4 `(595.0, 842.0)`.
pub fn resolve_page_dimensions(doc: &Document, page_id: ObjectId) -> (f32, f32) {
    let mut cur_id = Some(page_id);
    let mut depth = 0;
    while let Some(id) = cur_id {
        if depth > 16 {
            break;
        }
        depth += 1;
        if let Ok(dict) = doc.get_object(id).and_then(Object::as_dict) {
            if let Ok(mb) = dict.get(b"MediaBox") {
                let arr_opt = match mb {
                    Object::Array(a) => Some(a.clone()),
                    Object::Reference(r) => doc
                        .get_object(*r)
                        .ok()
                        .and_then(|o| o.as_array().ok().cloned()),
                    _ => None,
                };
                if let Some(arr) = arr_opt {
                    if arr.len() >= 4 {
                        let x0 = obj_to_f32(&arr[0]).unwrap_or(0.0);
                        let y0 = obj_to_f32(&arr[1]).unwrap_or(0.0);
                        let x1 = obj_to_f32(&arr[2]).unwrap_or(595.0);
                        let y1 = obj_to_f32(&arr[3]).unwrap_or(842.0);
                        let w = (x1 - x0).abs().max(1.0);
                        let h = (y1 - y0).abs().max(1.0);
                        return (w, h);
                    }
                }
            }
            cur_id = dict.get(b"Parent").and_then(Object::as_reference).ok();
        } else {
            break;
        }
    }
    (595.0, 842.0)
}

fn obj_to_f32(obj: &Object) -> Option<f32> {
    match obj {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(f) => Some(*f),
        _ => None,
    }
}

/// Appends a content stream to a page without losing existing streams.
pub fn append_page_content_stream(doc: &mut Document, page_id: ObjectId, stream_id: ObjectId) {
    if let Ok(page_obj) = doc.get_object_mut(page_id) {
        if let Ok(dict) = page_obj.as_dict_mut() {
            match dict.get_mut(b"Contents") {
                Ok(Object::Array(ref mut arr)) => {
                    arr.push(Object::Reference(stream_id));
                }
                Ok(Object::Reference(orig_ref)) => {
                    let old_ref = *orig_ref;
                    dict.set(
                        "Contents",
                        Object::Array(vec![
                            Object::Reference(old_ref),
                            Object::Reference(stream_id),
                        ]),
                    );
                }
                _ => {
                    dict.set("Contents", Object::Reference(stream_id));
                }
            }
        }
    }
}

/// Ensures the page's `/Resources` dictionary is a direct or dereferenced
/// dictionary containing the given font and ExtGState entries, without wiping
/// existing resources when `/Resources` or `/Font` is an indirect reference.
pub fn ensure_annotation_resources(
    doc: &mut Document,
    page_id: ObjectId,
    font_id: ObjectId,
    gs_hl_id: ObjectId,
) {
    let mut res_dict = resolve_page_dict_cloned(doc, page_id, b"Resources").unwrap_or_default();

    // Resolve /Font subdictionary even if it is an indirect reference
    let mut font_sub = match res_dict.get(b"Font") {
        Ok(Object::Dictionary(d)) => d.clone(),
        Ok(Object::Reference(r)) => doc
            .get_object(*r)
            .and_then(Object::as_dict)
            .cloned()
            .unwrap_or_default(),
        _ => Dictionary::new(),
    };
    font_sub.set("F_RPDF", Object::Reference(font_id));
    res_dict.set("Font", Object::Dictionary(font_sub));

    // Resolve /ExtGState subdictionary even if it is an indirect reference
    let mut gs_sub = match res_dict.get(b"ExtGState") {
        Ok(Object::Dictionary(d)) => d.clone(),
        Ok(Object::Reference(r)) => doc
            .get_object(*r)
            .and_then(Object::as_dict)
            .cloned()
            .unwrap_or_default(),
        _ => Dictionary::new(),
    };
    gs_sub.set("GS_HL", Object::Reference(gs_hl_id));
    res_dict.set("ExtGState", Object::Dictionary(gs_sub));

    if let Ok(page_obj) = doc.get_object_mut(page_id) {
        if let Ok(dict) = page_obj.as_dict_mut() {
            dict.set("Resources", Object::Dictionary(res_dict));
        }
    }
}

fn escape_pdf_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 256 => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

/// Applies all in-memory edits (page order, rotations, annotations, and true
/// redactions) and saves the PDF atomically to `output_path`.
pub fn save_edited_document(
    source_path: &Path,
    open_password: Option<&str>,
    page_order: &[usize],
    page_rotations: &HashMap<usize, i32>,
    annotations: &[Annotation],
    encrypt_config: Option<(&str, &str, Permissions)>,
    pdfium: Option<&Pdfium>,
    output_path: &Path,
) -> Result<(), String> {
    let mut doc = Document::load(source_path)
        .map_err(|e| format!("Gagal memuat struktur PDF: {}", e))?;

    if doc.is_encrypted() {
        let pw = open_password.unwrap_or("");
        doc.decrypt(pw)
            .map_err(|e| format!("Gagal mendekripsi PDF saat menyimpan: {}", e))?;
        doc.trailer.remove(b"Encrypt");
    }

    let pages_map = doc.get_pages();
    let total_orig_pages = pages_map.len();
    let effective_order: Vec<usize> = if page_order.is_empty() {
        (1..=total_orig_pages).collect()
    } else {
        page_order.to_vec()
    };

    if effective_order.is_empty() {
        return Err("Dokumen harus memiliki minimal 1 halaman".to_string());
    }

    // Shared font & graphics state for annotations
    let mut font_dict = Dictionary::new();
    font_dict.set("Type", "Font");
    font_dict.set("Subtype", "Type1");
    font_dict.set("BaseFont", "Helvetica");
    let font_id = doc.add_object(Object::Dictionary(font_dict));

    let mut gs_dict = Dictionary::new();
    gs_dict.set("Type", "ExtGState");
    gs_dict.set("CA", Object::Real(0.42));
    gs_dict.set("ca", Object::Real(0.42));
    let gs_hl_id = doc.add_object(Object::Dictionary(gs_dict));

    // Copy inherited attributes (/Resources, /MediaBox, /CropBox, /Rotate) onto
    // each page before flattening the page tree so nothing is lost.
    for (&_p_num, &page_id) in &pages_map {
        for key in [&b"Resources"[..], &b"MediaBox"[..], &b"CropBox"[..]] {
            let has_direct = doc
                .get_object(page_id)
                .and_then(Object::as_dict)
                .map(|d| d.has(key))
                .unwrap_or(false);
            if !has_direct {
                if key == b"Resources" {
                    if let Some(inherited) = resolve_page_dict_cloned(&doc, page_id, key) {
                        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(page_id) {
                            d.set(key.to_vec(), Object::Dictionary(inherited));
                        }
                    }
                } else {
                    let (w, h) = resolve_page_dimensions(&doc, page_id);
                    if let Ok(Object::Dictionary(d)) = doc.get_object_mut(page_id) {
                        d.set(
                            key.to_vec(),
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
        }
    }

    // Apply annotations and redactions per original page number
    for &orig_page in &effective_order {
        let Some(&page_id) = pages_map.get(&(orig_page as u32)) else {
            continue;
        };
        let (page_w, page_h) = resolve_page_dimensions(&doc, page_id);

        let page_anns: Vec<&Annotation> = annotations
            .iter()
            .filter(|a| a.page == orig_page)
            .collect();

        let redactions: Vec<&&Annotation> = page_anns
            .iter()
            .filter(|a| a.tool == AnnotationTool::Redact && a.points.len() >= 2)
            .collect();

        // If this page has redactions and PDFium is available, perform TRUE
        // physical redaction: rasterize the page, burn black boxes over the
        // redacted areas, and replace the page's content stream & resources so
        // the underlying secret text is permanently destroyed from the file.
        let mut page_raster_redacted = false;
        if !redactions.is_empty() {
            if let Some(pdfium_engine) = pdfium {
                if let Ok(pdf_doc) = pdfium_engine.load_pdf_from_file(source_path, open_password) {
                    if let Ok(pdf_page) =
                        pdf_doc.pages().get((orig_page as u16).saturating_sub(1).into())
                    {
                        let config = PdfRenderConfig::new()
                            .set_target_width(1600)
                            .render_form_data(true)
                            .render_annotations(true);
                        if let Ok(bitmap) = pdf_page.render_with_config(&config) {
                            if let Ok(dyn_img) = bitmap.as_image() {
                                let mut rgb = dyn_img.into_rgb8();
                                let (img_w, img_h) = (rgb.width(), rgb.height());

                                for red in &redactions {
                                    let (x0, y0) = red.points[0];
                                    let (x1, y1) = red.points[1];
                                    let min_x = (x0.min(x1) / page_w).clamp(0.0, 1.0);
                                    let max_x = (x0.max(x1) / page_w).clamp(0.0, 1.0);
                                    // Points are stored with (0,0) at top-left of normalized page
                                    let min_y = (y0.min(y1) / page_h).clamp(0.0, 1.0);
                                    let max_y = (y0.max(y1) / page_h).clamp(0.0, 1.0);

                                    let px0 = ((min_x * img_w as f32).floor() as u32).min(img_w);
                                    let px1 = ((max_x * img_w as f32).ceil() as u32).min(img_w);
                                    let py0 = ((min_y * img_h as f32).floor() as u32).min(img_h);
                                    let py1 = ((max_y * img_h as f32).ceil() as u32).min(img_h);

                                    for py in py0..py1 {
                                        for px in px0..px1 {
                                            rgb.put_pixel(px, py, image::Rgb([0, 0, 0]));
                                        }
                                    }
                                }

                                let mut encoder =
                                    ZlibEncoder::new(Vec::new(), Compression::default());
                                if encoder.write_all(rgb.as_raw()).is_ok() {
                                    if let Ok(compressed) = encoder.finish() {
                                        let mut img_dict = Dictionary::new();
                                        img_dict.set("Type", "XObject");
                                        img_dict.set("Subtype", "Image");
                                        img_dict.set("Width", Object::Integer(img_w as i64));
                                        img_dict.set("Height", Object::Integer(img_h as i64));
                                        img_dict.set("ColorSpace", "DeviceRGB");
                                        img_dict.set("BitsPerComponent", Object::Integer(8));
                                        img_dict.set("Filter", "FlateDecode");
                                        let img_id = doc.add_object(Object::Stream(Stream::new(
                                            img_dict,
                                            compressed,
                                        )));

                                        let content_ops = format!(
                                            "q\n{:.2} 0 0 {:.2} 0 0 cm\n/ImRedact Do\nQ\n",
                                            page_w, page_h
                                        );
                                        let content_id = doc.add_object(Object::Stream(
                                            Stream::new(Dictionary::new(), content_ops.into_bytes()),
                                        ));

                                        let mut xobj = Dictionary::new();
                                        xobj.set("ImRedact", Object::Reference(img_id));
                                        let mut new_res = Dictionary::new();
                                        new_res.set("XObject", Object::Dictionary(xobj));

                                        if let Ok(Object::Dictionary(d)) =
                                            doc.get_object_mut(page_id)
                                        {
                                            d.set("Contents", Object::Reference(content_id));
                                            d.set("Resources", Object::Dictionary(new_res));
                                            d.remove(b"Annots");
                                            page_raster_redacted = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Fallback when PDFium is unavailable: strip text strings inside the
            // page's existing content streams and paint black boxes.
            if !page_raster_redacted {
                strip_page_text_streams(&mut doc, page_id);
            }
        }

        if !page_anns.is_empty() {
            ensure_annotation_resources(&mut doc, page_id, font_id, gs_hl_id);
            let mut ops = String::from("q\n");

            for ann in &page_anns {
                let r = ann.color_rgba[0] as f32 / 255.0;
                let g = ann.color_rgba[1] as f32 / 255.0;
                let b = ann.color_rgba[2] as f32 / 255.0;

                match ann.tool {
                    AnnotationTool::Highlight if ann.rect_mode && ann.points.len() >= 2 => {
                        let (x0, y0) = ann.points[0];
                        let (x1, y1) = ann.points[1];
                        let rx = x0.min(x1);
                        let rw = (x1 - x0).abs().max(2.0);
                        let rh = (y1 - y0).abs().max(2.0);
                        let ry = page_h - y0.max(y1);
                        ops.push_str(&format!(
                            "q /GS_HL gs {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                            r, g, b, rx, ry, rw, rh
                        ));
                    }
                    AnnotationTool::Highlight | AnnotationTool::Pen => {
                        if ann.points.len() >= 2 {
                            ops.push_str("q\n1 J 1 j\n");
                            if ann.tool == AnnotationTool::Highlight {
                                ops.push_str("/GS_HL gs\n");
                            }
                            ops.push_str(&format!(
                                "{:.3} {:.3} {:.3} RG {:.2} w\n",
                                r,
                                g,
                                b,
                                ann.thickness.max(1.0)
                            ));
                            let (sx, sy) = ann.points[0];
                            ops.push_str(&format!("{:.2} {:.2} m\n", sx, page_h - sy));
                            for &(px, py) in &ann.points[1..] {
                                ops.push_str(&format!("{:.2} {:.2} l\n", px, page_h - py));
                            }
                            ops.push_str("S\nQ\n");
                        }
                    }
                    AnnotationTool::TextNote => {
                        if let (Some(&(px, py)), Some(txt)) = (ann.points.first(), &ann.text) {
                            if !txt.trim().is_empty() {
                                let pdf_y = (page_h - py).clamp(12.0, page_h - 12.0);
                                let box_w = (txt.chars().count() as f32 * 6.5 + 16.0).clamp(90.0, 320.0);
                                let box_h = 22.0;
                                // Soft sticky-note background card + border + text
                                ops.push_str(&format!(
                                    "q\n1.0 0.96 0.72 rg 0.85 0.68 0.12 RG 1 w {:.2} {:.2} {:.2} {:.2} re B\n",
                                    px,
                                    pdf_y - box_h + 4.0,
                                    box_w,
                                    box_h
                                ));
                                ops.push_str(&format!(
                                    "0.12 0.12 0.12 rg BT /F_RPDF 10.5 Tf {:.2} {:.2} Td ({}) Tj ET\nQ\n",
                                    px + 6.0,
                                    pdf_y - 10.0,
                                    escape_pdf_string(txt)
                                ));
                            }
                        }
                    }
                    AnnotationTool::Redact if !page_raster_redacted && ann.points.len() >= 2 => {
                        let (x0, y0) = ann.points[0];
                        let (x1, y1) = ann.points[1];
                        let rx = x0.min(x1);
                        let rw = (x1 - x0).abs().max(2.0);
                        let rh = (y1 - y0).abs().max(2.0);
                        let ry = page_h - y0.max(y1);
                        ops.push_str(&format!(
                            "q 0 0 0 rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                            rx, ry, rw, rh
                        ));
                    }
                    _ => {}
                }
            }

            ops.push_str("Q\n");
            let stream = Stream::new(Dictionary::new(), ops.into_bytes());
            let stream_id = doc.add_object(Object::Stream(stream));
            append_page_content_stream(&mut doc, page_id, stream_id);
        }
    }

    // Apply rotations
    for (&p, &angle) in page_rotations {
        if angle % 360 == 0 {
            continue;
        }
        if let Some(&page_id) = pages_map.get(&(p as u32)) {
            if let Ok(Object::Dictionary(dict)) = doc.get_object_mut(page_id) {
                let cur_rot = dict.get(b"Rotate").and_then(Object::as_i64).unwrap_or(0);
                let new_rot = (cur_rot + angle as i64).rem_euclid(360);
                dict.set("Rotate", Object::Integer(new_rot));
            }
        }
    }

    // Update page order and prune deleted pages if modified
    let default_order: Vec<usize> = (1..=total_orig_pages).collect();
    if effective_order != default_order {
        let catalog_pages_id = doc
            .catalog()
            .and_then(|c| c.get(b"Pages"))
            .and_then(Object::as_reference)
            .map_err(|e| format!("Katalog Pages tidak valid: {}", e))?;

        let mut new_kids = Vec::with_capacity(effective_order.len());
        for &p in &effective_order {
            if let Some(&page_id) = pages_map.get(&(p as u32)) {
                if let Ok(Object::Dictionary(d)) = doc.get_object_mut(page_id) {
                    d.set("Parent", Object::Reference(catalog_pages_id));
                }
                new_kids.push(Object::Reference(page_id));
            }
        }

        if let Ok(Object::Dictionary(pages_dict)) = doc.get_object_mut(catalog_pages_id) {
            pages_dict.set("Kids", Object::Array(new_kids));
            pages_dict.set("Count", Object::Integer(effective_order.len() as i64));
        }

        let deleted: Vec<u32> = pages_map
            .keys()
            .copied()
            .filter(|&p| !effective_order.contains(&(p as usize)))
            .collect();
        if !deleted.is_empty() {
            doc.delete_pages(&deleted);
        }
    }

    doc.prune_objects();

    // Encrypt if requested (either new protection or preserving existing password)
    if let Some((user_pw, owner_pw, perms)) = encrypt_config {
        if !user_pw.is_empty() {
            security::encrypt_document(&mut doc, user_pw, owner_pw, perms)?;
        }
    }

    // Atomic save: write to a temporary sibling file then rename over output_path
    let tmp_path = output_path.with_extension(format!("rustpdf_{}.tmp", std::process::id()));
    doc.save(&tmp_path)
        .map_err(|e| format!("Gagal menulis berkas PDF sementara: {}", e))?;

    if let Err(rename_err) = fs::rename(&tmp_path, output_path) {
        // Fallback if rename across volumes or locked handle
        fs::copy(&tmp_path, output_path)
            .map_err(|e| format!("Gagal menyimpan ke tujuan ({}): {}", rename_err, e))?;
        let _ = fs::remove_file(&tmp_path);
    }

    Ok(())
}

/// Fallback redaction helper when PDFium is not loaded: removes text-showing
/// operators (`Tj`, `TJ`, `'`, `"`) from the page's content stream so secret
/// text cannot be extracted.
fn strip_page_text_streams(doc: &mut Document, page_id: ObjectId) {
    let stream_ids: Vec<ObjectId> = match doc
        .get_object(page_id)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"Contents"))
    {
        Ok(Object::Reference(r)) => vec![*r],
        Ok(Object::Array(arr)) => arr.iter().filter_map(|o| o.as_reference().ok()).collect(),
        _ => Vec::new(),
    };

    for sid in stream_ids {
        if let Ok(Object::Stream(ref mut stream)) = doc.get_object_mut(sid) {
            let _ = stream.decompress();
            if let Ok(mut content) = lopdf::content::Content::decode(&stream.content) {
                content.operations.retain(|op| {
                    !matches!(
                        op.operator.as_str(),
                        "Tj" | "TJ" | "'" | "\""
                    )
                });
                if let Ok(encoded) = content.encode() {
                    stream.set_content(encoded);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    fn make_doc_with_indirect_resources() -> (Document, ObjectId) {
        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let font_dict_id = doc.add_object(dictionary! { "F1" => font_id });
        let res_id = doc.add_object(dictionary! { "Font" => font_dict_id });
        let content_id = doc.add_object(Stream::new(
            dictionary! {},
            b"BT /F1 18 Tf 72 720 Td (Halo Dunia Rahasia) Tj ET".to_vec(),
        ));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Contents" => content_id,
            "Resources" => res_id,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        (doc, page_id)
    }

    #[test]
    fn indirect_resources_are_preserved_when_adding_annotations() {
        let (mut doc, page_id) = make_doc_with_indirect_resources();
        let f_new = doc.add_object(dictionary! { "Type" => "Font" });
        let gs_new = doc.add_object(dictionary! { "Type" => "ExtGState" });
        ensure_annotation_resources(&mut doc, page_id, f_new, gs_new);

        let res = resolve_page_dict_cloned(&doc, page_id, b"Resources").unwrap();
        let fonts = res.get(b"Font").unwrap().as_dict().unwrap();
        assert!(fonts.has(b"F1"), "Original F1 font must not be wiped");
        assert!(fonts.has(b"F_RPDF"), "New annotation font must be added");
    }

    #[test]
    fn fallback_redaction_strips_secret_text() {
        let (mut doc, page_id) = make_doc_with_indirect_resources();
        assert!(doc.extract_text(&[1]).unwrap().contains("Rahasia"));
        strip_page_text_streams(&mut doc, page_id);
        let after = doc.extract_text(&[1]).unwrap_or_default();
        assert!(!after.contains("Rahasia"), "Redacted text must be removed, got: {after}");
    }

    #[test]
    fn in_place_save_persists_annotations_and_rotations() {
        let (mut doc, _) = make_doc_with_indirect_resources();
        let tmp_dir = std::env::temp_dir();
        let path = tmp_dir.join(format!("rustpdf_test_inplace_{}.pdf", std::process::id()));
        doc.save(&path).unwrap();

        let mut rots = HashMap::new();
        rots.insert(1usize, 90i32);
        let anns = vec![
            Annotation {
                page: 1,
                tool: AnnotationTool::Highlight,
                points: vec![(50.0, 100.0), (200.0, 120.0)],
                color_rgba: [255, 235, 59, 128],
                thickness: 14.0,
                text: None,
                rect_mode: true,
            },
            Annotation {
                page: 1,
                tool: AnnotationTool::TextNote,
                points: vec![(80.0, 200.0)],
                color_rgba: [255, 235, 120, 255],
                thickness: 1.0,
                text: Some("Catatan Penting".to_string()),
                rect_mode: false,
            },
        ];

        save_edited_document(&path, None, &[1], &rots, &anns, None, None, &path).unwrap();

        let reloaded = Document::load(&path).unwrap();
        let extracted = reloaded.extract_text(&[1]).unwrap();
        assert!(extracted.contains("Halo Dunia"), "Original text must remain intact: {extracted}");
        assert!(extracted.contains("Catatan Penting"), "Saved note text must be present: {extracted}");

        let p1_id = *reloaded.get_pages().get(&1).unwrap();
        let rot = reloaded
            .get_object(p1_id)
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"Rotate")
            .unwrap()
            .as_i64()
            .unwrap();
        assert_eq!(rot, 90);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn watermark_preserves_indirect_resources_and_text() {
        let (mut doc, _) = make_doc_with_indirect_resources();
        let tmp_dir = std::env::temp_dir();
        let path = tmp_dir.join(format!("rustpdf_test_wm_{}.pdf", std::process::id()));
        doc.save(&path).unwrap();

        crate::toolkit::PdfToolkit::add_text_watermark(&path, "DOKUMEN ASLI", &path).unwrap();

        let reloaded = Document::load(&path).unwrap();
        let extracted = reloaded.extract_text(&[1]).unwrap();
        assert!(extracted.contains("Halo Dunia"), "Original text must not be wiped by watermark: {extracted}");
        assert!(extracted.contains("DOKUMEN ASLI"), "Watermark text must be embedded: {extracted}");
        let _ = fs::remove_file(&path);
    }
}
