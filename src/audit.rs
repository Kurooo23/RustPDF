//! Offline PDF inspection, PDF/A-2b readiness survey, accessibility check, and
//! embedded attachment extraction using `lopdf`.
//!
//! All checks inspect the PDF object graph strictly locally with zero network
//! calls or external tools.

use crate::models::ToolkitStats;
use crate::stirling_tools::{load_unlocked, save_atomic};
use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditStatus {
    Pass,
    Warn,
    Fail,
}

impl AuditStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AuditItem {
    pub category: &'static str,
    pub rule: String,
    pub status: AuditStatus,
    pub detail: String,
    pub fixable: bool,
}

#[derive(Debug, Clone)]
pub struct FontInfo {
    pub name: String,
    pub subtype: String,
    pub embedded: bool,
}

#[derive(Debug, Clone)]
pub struct AttachmentInfo {
    pub name: String,
    pub size_bytes: u64,
    pub object_id: Option<ObjectId>,
}

#[derive(Debug, Clone, Default)]
pub struct DocumentInspection {
    pub pdf_version: String,
    pub page_count: usize,
    pub object_count: usize,
    pub is_encrypted: bool,
    pub can_extract_text_perm: bool,
    pub has_id: bool,
    pub has_info: bool,
    pub has_xmp: bool,
    pub xmp_pdfa_part: Option<String>,
    pub xmp_pdfa_conformance: Option<String>,
    pub has_output_intent_pdfa: bool,
    pub has_mark_info_marked: bool,
    pub has_struct_tree: bool,
    pub language: Option<String>,
    pub title: Option<String>,
    pub bookmark_count: usize,
    pub layer_count: usize,
    pub form_field_count: usize,
    pub form_fields_missing_tooltip: usize,
    pub form_field_names: Vec<String>,
    pub need_appearances: bool,
    pub fonts: Vec<FontInfo>,
    pub attachments: Vec<AttachmentInfo>,
    pub forbidden_actions: Vec<String>,
    pub lzw_stream_count: usize,
    pub unprintable_or_hidden_annots: usize,
    pub image_only_pages: Vec<usize>,
    pub pages_missing_tabs_s: Vec<usize>,
}

fn deref_dict<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d),
        Object::Reference(r) => doc.get_object(*r).and_then(Object::as_dict).ok(),
        _ => None,
    }
}

fn decode_pdf_string(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let utf16: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&utf16)
    } else {
        String::from_utf8_lossy(bytes).to_string()
    }
}

fn extract_xml_tag_value(xml: &str, tag: &str) -> Option<String> {
    // Handles both <pdfaid:part>2</pdfaid:part> and pdfaid:part="2"
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    if let Some(start) = xml.find(&open) {
        let after = &xml[start + open.len()..];
        if let Some(end) = after.find(&close) {
            let val = after[..end].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    let attr = format!("{}=\"", tag);
    if let Some(start) = xml.find(&attr) {
        let after = &xml[start + attr.len()..];
        if let Some(end) = after.find('"') {
            let val = after[..end].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn descriptor_is_embedded(doc: &Document, desc_obj: &Object) -> bool {
    let Some(desc) = deref_dict(doc, desc_obj) else {
        return false;
    };
    desc.has(b"FontFile") || desc.has(b"FontFile2") || desc.has(b"FontFile3")
}

fn collect_fonts_from_dict(doc: &Document, res_dict: &Dictionary, out: &mut BTreeMap<String, FontInfo>) {
    let font_dict_opt = res_dict.get(b"Font").ok().and_then(|o| deref_dict(doc, o));
    let Some(font_dict) = font_dict_opt else {
        return;
    };
    for (_key, val) in font_dict.iter() {
        let Some(fdict) = deref_dict(doc, val) else {
            continue;
        };
        let subtype = fdict
            .get(b"Subtype")
            .and_then(Object::as_name)
            .map(|b| String::from_utf8_lossy(b).to_string())
            .unwrap_or_else(|_| "Unknown".to_string());
        let base_font = fdict
            .get(b"BaseFont")
            .and_then(Object::as_name)
            .map(|b| String::from_utf8_lossy(b).to_string())
            .unwrap_or_else(|_| format!("({} font)", subtype));

        let embedded = match subtype.as_str() {
            "Type3" => true, // Type3 glyph programs live inline in the PDF
            "Type0" => {
                // Check DescendantFonts[0] -> FontDescriptor
                let mut ok = false;
                if let Ok(desc_arr_obj) = fdict.get(b"DescendantFonts") {
                    let arr_opt = match desc_arr_obj {
                        Object::Array(a) => Some(a),
                        Object::Reference(r) => doc.get_object(*r).and_then(Object::as_array).ok(),
                        _ => None,
                    };
                    if let Some(arr) = arr_opt {
                        for item in arr {
                            if let Some(df) = deref_dict(doc, item) {
                                if let Ok(fd) = df.get(b"FontDescriptor") {
                                    if descriptor_is_embedded(doc, fd) {
                                        ok = true;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                ok
            }
            _ => fdict
                .get(b"FontDescriptor")
                .map(|fd| descriptor_is_embedded(doc, fd))
                .unwrap_or(false),
        };

        let key = format!("{}::{}", base_font, subtype);
        out.entry(key)
            .and_modify(|existing| {
                existing.embedded = existing.embedded || embedded;
            })
            .or_insert(FontInfo {
                name: base_font,
                subtype,
                embedded,
            });
    }
}

fn collect_name_tree_entries(
    doc: &Document,
    node_obj: &Object,
    visited: &mut BTreeSet<ObjectId>,
    out: &mut Vec<(String, Object)>,
) {
    if let Object::Reference(id) = node_obj {
        if !visited.insert(*id) {
            return;
        }
    }
    let Some(dict) = deref_dict(doc, node_obj) else {
        return;
    };
    if let Ok(names_obj) = dict.get(b"Names") {
        let arr_opt = match names_obj {
            Object::Array(a) => Some(a),
            Object::Reference(r) => doc.get_object(*r).and_then(Object::as_array).ok(),
            _ => None,
        };
        if let Some(arr) = arr_opt {
            for pair in arr.chunks_exact(2) {
                let name = match &pair[0] {
                    Object::String(b, _) => decode_pdf_string(b),
                    Object::Reference(r) => doc
                        .get_object(*r)
                        .and_then(Object::as_str)
                        .map(decode_pdf_string)
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                out.push((name, pair[1].clone()));
            }
        }
    }
    if let Ok(kids_obj) = dict.get(b"Kids") {
        let arr_opt = match kids_obj {
            Object::Array(a) => Some(a),
            Object::Reference(r) => doc.get_object(*r).and_then(Object::as_array).ok(),
            _ => None,
        };
        if let Some(arr) = arr_opt {
            for kid in arr {
                collect_name_tree_entries(doc, kid, visited, out);
            }
        }
    }
}

fn collect_embedded_stream_id(doc: &Document, filespec_obj: &Object) -> (Option<String>, Option<ObjectId>, u64) {
    let Some(fs_dict) = deref_dict(doc, filespec_obj) else {
        return (None, None, 0);
    };
    let name = fs_dict
        .get(b"UF")
        .or_else(|_| fs_dict.get(b"F"))
        .and_then(Object::as_str)
        .ok()
        .map(decode_pdf_string);

    let ef_dict = fs_dict.get(b"EF").ok().and_then(|o| deref_dict(doc, o));
    let stream_ref = ef_dict.and_then(|d| {
        d.get(b"UF")
            .or_else(|_| d.get(b"F"))
            .ok()
            .and_then(|o| o.as_reference().ok())
    });

    let size = stream_ref
        .and_then(|id| doc.get_object(id).ok())
        .and_then(|o| o.as_stream().ok())
        .map(|s| {
            s.dict
                .get(b"Params")
                .ok()
                .and_then(|p| deref_dict(doc, p))
                .and_then(|pd| pd.get(b"Size").ok())
                .and_then(|o| o.as_i64().ok())
                .map(|v| v.max(0) as u64)
                .unwrap_or_else(|| s.content.len() as u64)
        })
        .unwrap_or(0);

    (name, stream_ref, size)
}

fn count_bookmarks(doc: &Document, outlines_obj: &Object) -> usize {
    let Some(root) = deref_dict(doc, outlines_obj) else {
        return 0;
    };
    let Ok(first) = root.get(b"First") else {
        return 0;
    };
    let mut stack = vec![first.clone()];
    let mut visited = BTreeSet::new();
    let mut count = 0usize;
    while let Some(cur) = stack.pop() {
        let Ok(id) = cur.as_reference() else {
            continue;
        };
        if !visited.insert(id) || visited.len() > 5000 {
            continue;
        }
        count += 1;
        if let Ok(d) = doc.get_object(id).and_then(Object::as_dict) {
            if let Ok(next) = d.get(b"Next") {
                stack.push(next.clone());
            }
            if let Ok(child) = d.get(b"First") {
                stack.push(child.clone());
            }
        }
    }
    count
}

fn stream_uses_lzw(stream_dict: &Dictionary) -> bool {
    match stream_dict.get(b"Filter") {
        Ok(Object::Name(n)) => n == b"LZWDecode",
        Ok(Object::Array(arr)) => arr.iter().any(|o| matches!(o, Object::Name(n) if n == b"LZWDecode")),
        _ => false,
    }
}

fn is_forbidden_pdfa_action(action_name: &[u8]) -> bool {
    matches!(
        action_name,
        b"JavaScript"
            | b"Launch"
            | b"Sound"
            | b"Movie"
            | b"ResetForm"
            | b"ImportData"
            | b"Hide"
            | b"SetOCGState"
            | b"Rendition"
            | b"Trans"
            | b"GoTo3DView"
            | b"SetState"
            | b"NOP"
    )
}

fn page_has_text_and_images(doc: &Document, page_dict: &Dictionary) -> (bool, bool) {
    let mut has_image_xobj = false;
    if let Ok(res_obj) = page_dict.get(b"Resources") {
        if let Some(res) = deref_dict(doc, res_obj) {
            if let Ok(xobj_obj) = res.get(b"XObject") {
                if let Some(xobj) = deref_dict(doc, xobj_obj) {
                    for (_k, v) in xobj.iter() {
                        if let Ok(id) = v.as_reference() {
                            if let Ok(Object::Stream(s)) = doc.get_object(id) {
                                if s.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Image") {
                                    has_image_xobj = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut has_text_ops = false;
    let content_ids: Vec<ObjectId> = match page_dict.get(b"Contents") {
        Ok(Object::Reference(r)) => vec![*r],
        Ok(Object::Array(arr)) => arr.iter().filter_map(|o| o.as_reference().ok()).collect(),
        _ => Vec::new(),
    };
    for cid in content_ids {
        if let Ok(Object::Stream(s)) = doc.get_object(cid) {
            let bytes = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
            let txt = String::from_utf8_lossy(&bytes);
            if txt.contains(" Tj")
                || txt.contains(" TJ")
                || txt.contains("\nTj")
                || txt.contains("\nTJ")
                || txt.contains("]TJ")
                || txt.contains(")Tj")
            {
                has_text_ops = true;
                break;
            }
        }
    }

    (has_text_ops, has_image_xobj)
}

/// Inspects PDF structure, fonts, metadata, attachments, PDF/A markers, and
/// accessibility signals from the object graph.
pub fn inspect_document(path: &Path, open_password: Option<&str>) -> Result<DocumentInspection, String> {
    let raw_doc = Document::load(path)
        .map_err(|e| format!("Gagal membaca PDF '{}': {}", path.display(), e))?;
    let was_encrypted = raw_doc.is_encrypted();
    let can_extract_text_perm = if was_encrypted {
        crate::security::read_permissions(&raw_doc)
            .map(|p| p.copy)
            .unwrap_or(false)
    } else {
        true
    };

    let doc = if was_encrypted {
        load_unlocked(path, open_password)?
    } else {
        raw_doc
    };

    let pages = doc.get_pages();
    let mut info = DocumentInspection {
        pdf_version: doc.version.clone(),
        page_count: pages.len(),
        object_count: doc.objects.len(),
        is_encrypted: was_encrypted,
        can_extract_text_perm,
        has_id: doc.trailer.has(b"ID"),
        has_info: doc.trailer.has(b"Info"),
        ..Default::default()
    };

    // Trailer /Info Title
    if let Ok(info_obj) = doc.trailer.get(b"Info") {
        if let Some(idict) = deref_dict(&doc, info_obj) {
            if let Ok(title_bytes) = idict.get(b"Title").and_then(Object::as_str) {
                let t = decode_pdf_string(title_bytes).trim().to_string();
                if !t.is_empty() {
                    info.title = Some(t);
                }
            }
        }
    }

    // Catalog checks
    if let Ok(cat) = doc.catalog() {
        // XMP Metadata
        if let Ok(meta_ref) = cat.get(b"Metadata") {
            if let Ok(mid) = meta_ref.as_reference() {
                if let Ok(Object::Stream(s)) = doc.get_object(mid) {
                    info.has_xmp = true;
                    let bytes = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
                    let xml = String::from_utf8_lossy(&bytes);
                    info.xmp_pdfa_part = extract_xml_tag_value(&xml, "pdfaid:part");
                    info.xmp_pdfa_conformance = extract_xml_tag_value(&xml, "pdfaid:conformance");
                }
            }
        }

        // OutputIntents (GTS_PDFA1)
        if let Ok(oi_obj) = cat.get(b"OutputIntents") {
            let arr_opt = match oi_obj {
                Object::Array(a) => Some(a),
                Object::Reference(r) => doc.get_object(*r).and_then(Object::as_array).ok(),
                _ => None,
            };
            if let Some(arr) = arr_opt {
                info.has_output_intent_pdfa = arr.iter().any(|item| {
                    deref_dict(&doc, item)
                        .and_then(|d| d.get(b"S").and_then(Object::as_name).ok())
                        == Some(b"GTS_PDFA1")
                });
            }
        }

        // MarkInfo & StructTreeRoot
        if let Ok(mi) = cat.get(b"MarkInfo") {
            if let Some(midict) = deref_dict(&doc, mi) {
                info.has_mark_info_marked = midict.get(b"Marked").and_then(Object::as_bool).unwrap_or(false);
            }
        }
        info.has_struct_tree = cat.has(b"StructTreeRoot");

        // Primary Language
        if let Ok(lang_bytes) = cat.get(b"Lang").and_then(Object::as_str) {
            let lang = decode_pdf_string(lang_bytes).trim().to_string();
            if !lang.is_empty() {
                info.language = Some(lang);
            }
        }

        // Bookmarks
        if let Ok(outlines_obj) = cat.get(b"Outlines") {
            info.bookmark_count = count_bookmarks(&doc, outlines_obj);
        }

        // Optional Content Layers (/OCProperties)
        if let Ok(oc_obj) = cat.get(b"OCProperties") {
            if let Some(oc_dict) = deref_dict(&doc, oc_obj) {
                if let Ok(ocgs) = oc_dict.get(b"OCGs") {
                    let arr_opt = match ocgs {
                        Object::Array(a) => Some(a),
                        Object::Reference(r) => doc.get_object(*r).and_then(Object::as_array).ok(),
                        _ => None,
                    };
                    if let Some(arr) = arr_opt {
                        info.layer_count = arr.len();
                    }
                }
            }
        }

        // AcroForm fields
        if let Ok(af_obj) = cat.get(b"AcroForm") {
            if let Some(af_dict) = deref_dict(&doc, af_obj) {
                info.need_appearances = af_dict
                    .get(b"NeedAppearances")
                    .and_then(Object::as_bool)
                    .unwrap_or(false);
                if let Ok(fields_obj) = af_dict.get(b"Fields") {
                    let arr_opt = match fields_obj {
                        Object::Array(a) => Some(a),
                        Object::Reference(r) => doc.get_object(*r).and_then(Object::as_array).ok(),
                        _ => None,
                    };
                    if let Some(arr) = arr_opt {
                        info.form_field_count = arr.len();
                        for f in arr {
                            if let Some(fd) = deref_dict(&doc, f) {
                                let name = fd
                                    .get(b"T")
                                    .and_then(Object::as_str)
                                    .map(decode_pdf_string)
                                    .unwrap_or_else(|_| "(tanpa nama)".to_string());
                                info.form_field_names.push(name);
                                if !fd.has(b"TU") {
                                    info.form_fields_missing_tooltip += 1;
                                }
                            }
                        }
                    }
                }
            }
        }

        // EmbeddedFiles in /Names
        if let Ok(names_obj) = cat.get(b"Names") {
            if let Some(names_dict) = deref_dict(&doc, names_obj) {
                if let Ok(ef_obj) = names_dict.get(b"EmbeddedFiles") {
                    let mut entries = Vec::new();
                    let mut visited = BTreeSet::new();
                    collect_name_tree_entries(&doc, ef_obj, &mut visited, &mut entries);
                    for (tree_name, val) in entries {
                        let (spec_name, obj_id, size_bytes) = collect_embedded_stream_id(&doc, &val);
                        info.attachments.push(AttachmentInfo {
                            name: spec_name.unwrap_or_else(|| {
                                if tree_name.is_empty() {
                                    "attachment.bin".to_string()
                                } else {
                                    tree_name
                                }
                            }),
                            size_bytes,
                            object_id: obj_id,
                        });
                    }
                }
                if names_dict.has(b"JavaScript") {
                    info.forbidden_actions.push("Names/JavaScript".to_string());
                }
            }
        }
        if cat.has(b"OpenAction") {
            if let Ok(oa) = cat.get(b"OpenAction") {
                if let Some(oad) = deref_dict(&doc, oa) {
                    if let Ok(s) = oad.get(b"S").and_then(Object::as_name) {
                        if is_forbidden_pdfa_action(s) {
                            info.forbidden_actions
                                .push(format!("OpenAction/{}", String::from_utf8_lossy(s)));
                        }
                    }
                }
            }
        }
        if cat.has(b"AA") {
            info.forbidden_actions.push("Catalog/AA".to_string());
        }
    }

    // Per-page inspection: fonts, image-only, /Tabs /S, annotations
    let mut font_map: BTreeMap<String, FontInfo> = BTreeMap::new();
    for (&page_num, &page_id) in &pages {
        if let Some(res_dict) = crate::editor::resolve_page_dict_cloned(&doc, page_id, b"Resources") {
            collect_fonts_from_dict(&doc, &res_dict, &mut font_map);
        }
        if let Ok(pdict) = doc.get_object(page_id).and_then(Object::as_dict) {
            let (has_text, has_img) = page_has_text_and_images(&doc, pdict);
            if has_img && !has_text {
                info.image_only_pages.push(page_num as usize);
            }
            if pdict.get(b"Tabs").and_then(Object::as_name).ok() != Some(b"S") {
                info.pages_missing_tabs_s.push(page_num as usize);
            }
            if pdict.has(b"AA") {
                info.forbidden_actions.push(format!("Page {}/AA", page_num));
            }
            if let Ok(annots_obj) = pdict.get(b"Annots") {
                let arr_opt = match annots_obj {
                    Object::Array(a) => Some(a),
                    Object::Reference(r) => doc.get_object(*r).and_then(Object::as_array).ok(),
                    _ => None,
                };
                if let Some(arr) = arr_opt {
                    for a in arr {
                        if let Some(ad) = deref_dict(&doc, a) {
                            let flags = ad.get(b"F").and_then(Object::as_i64).unwrap_or(0);
                            let is_hidden = (flags & 2) != 0;
                            let is_print = (flags & 4) != 0;
                            let subtype = ad.get(b"Subtype").and_then(Object::as_name).ok();
                            if is_hidden || (subtype != Some(b"Link") && subtype != Some(b"Popup") && !is_print) {
                                info.unprintable_or_hidden_annots += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    info.fonts = font_map.into_values().collect();

    // Global object scan for LZW streams and forbidden action dictionaries
    let mut forbidden_set: BTreeSet<String> = info.forbidden_actions.iter().cloned().collect();
    for obj in doc.objects.values() {
        match obj {
            Object::Stream(s) => {
                if stream_uses_lzw(&s.dict) {
                    info.lzw_stream_count += 1;
                }
            }
            Object::Dictionary(d) => {
                if let Ok(s) = d.get(b"S").and_then(Object::as_name) {
                    if is_forbidden_pdfa_action(s) {
                        forbidden_set.insert(format!("Action/{}", String::from_utf8_lossy(s)));
                    }
                }
                if d.has(b"JS") {
                    forbidden_set.insert("JavaScript (/JS)".to_string());
                }
            }
            _ => {}
        }
    }
    info.forbidden_actions = forbidden_set.into_iter().collect();

    Ok(info)
}

/// Evaluates PDF/A-2b readiness rules based on the inspected object graph.
pub fn run_pdfa_check(info: &DocumentInspection) -> Vec<AuditItem> {
    let mut items = Vec::new();

    // 1. Encryption
    items.push(AuditItem {
        category: "Keamanan",
        rule: "Tidak terenkripsi (ISO 19005-2 §6.1.3)".to_string(),
        status: if info.is_encrypted { AuditStatus::Fail } else { AuditStatus::Pass },
        detail: if info.is_encrypted {
            "PDF masih terenkripsi kata sandi. PDF/A melarang enkripsi — gunakan alat Unlock PDF."
                .to_string()
        } else {
            "Dokumen tidak terenkripsi.".to_string()
        },
        fixable: info.is_encrypted,
    });

    // 2. Trailer /ID
    items.push(AuditItem {
        category: "Struktur",
        rule: "Trailer memiliki /ID (ISO 19005-2 §6.1.3)".to_string(),
        status: if info.has_id { AuditStatus::Pass } else { AuditStatus::Warn },
        detail: if info.has_id {
            "Penanda dokumen /ID tersedia.".to_string()
        } else {
            "Entry /ID tidak ditemukan di trailer PDF.".to_string()
        },
        fixable: true,
    });

    // 3. XMP Metadata & pdfaid
    let has_pdfaid = info.xmp_pdfa_part.is_some() && info.xmp_pdfa_conformance.is_some();
    items.push(AuditItem {
        category: "Metadata",
        rule: "Metadata XMP & identitas PDF/A (pdfaid)".to_string(),
        status: if has_pdfaid {
            AuditStatus::Pass
        } else if info.has_xmp {
            AuditStatus::Warn
        } else {
            AuditStatus::Fail
        },
        detail: match (&info.xmp_pdfa_part, &info.xmp_pdfa_conformance) {
            (Some(p), Some(c)) => format!("Teridentifikasi sebagai PDF/A-{}{}.", p, c),
            _ if info.has_xmp => "Stream XMP ada, tetapi tag pdfaid:part / pdfaid:conformance belum terpasang.".to_string(),
            _ => "Stream metadata XMP belum ditemukan di catalog dokumen.".to_string(),
        },
        fixable: false,
    });

    // 4. OutputIntent
    items.push(AuditItem {
        category: "Warna",
        rule: "OutputIntent GTS_PDFA1 (profil warna ICC)".to_string(),
        status: if info.has_output_intent_pdfa { AuditStatus::Pass } else { AuditStatus::Fail },
        detail: if info.has_output_intent_pdfa {
            "OutputIntent GTS_PDFA1 tersedia.".to_string()
        } else {
            "OutputIntent GTS_PDFA1 belum disematkan untuk menjamin konsistensi warna arsip."
                .to_string()
        },
        fixable: false,
    });

    // 5. Embedded Fonts
    let unembedded: Vec<&str> = info
        .fonts
        .iter()
        .filter(|f| !f.embedded)
        .map(|f| f.name.as_str())
        .collect();
    items.push(AuditItem {
        category: "Font",
        rule: "Semua font tertanam (embedded)".to_string(),
        status: if unembedded.is_empty() { AuditStatus::Pass } else { AuditStatus::Fail },
        detail: if info.fonts.is_empty() {
            "Tidak ada font yang terdeteksi (kemungkinan dokumen berbasis gambar/scan).".to_string()
        } else if unembedded.is_empty() {
            format!("Seluruh {} font sudah tertanam.", info.fonts.len())
        } else {
            format!(
                "{} dari {} font belum tertanam: {}",
                unembedded.len(),
                info.fonts.len(),
                unembedded.iter().take(6).copied().collect::<Vec<_>>().join(", ")
            )
        },
        fixable: false,
    });

    // 6. Forbidden Actions (JS, Launch, etc.)
    items.push(AuditItem {
        category: "Aksi",
        rule: "Bebas JavaScript & aksi terlarang".to_string(),
        status: if info.forbidden_actions.is_empty() {
            AuditStatus::Pass
        } else {
            AuditStatus::Fail
        },
        detail: if info.forbidden_actions.is_empty() {
            "Tidak ditemukan aksi JavaScript/Launch/AA terlarang.".to_string()
        } else {
            format!(
                "Ditemukan: {} (bisa dibersihkan lewat alat Sanitize PDF).",
                info.forbidden_actions.join(", ")
            )
        },
        fixable: true,
    });

    // 7. LZW Compression
    items.push(AuditItem {
        category: "Stream",
        rule: "Tidak menggunakan filter LZWDecode".to_string(),
        status: if info.lzw_stream_count == 0 { AuditStatus::Pass } else { AuditStatus::Fail },
        detail: if info.lzw_stream_count == 0 {
            "Tidak ada stream LZWDecode.".to_string()
        } else {
            format!("{} stream masih memakai filter LZWDecode.", info.lzw_stream_count)
        },
        fixable: false,
    });

    // 8. NeedAppearances
    items.push(AuditItem {
        category: "Form",
        rule: "AcroForm NeedAppearances tidak aktif".to_string(),
        status: if info.need_appearances { AuditStatus::Fail } else { AuditStatus::Pass },
        detail: if info.need_appearances {
            "Flag /NeedAppearances bernilai true; ratakan form (Flatten) atau regenerate appearance."
                .to_string()
        } else {
            "Aman (/NeedAppearances tidak aktif).".to_string()
        },
        fixable: true,
    });

    // 9. Annotations
    items.push(AuditItem {
        category: "Anotasi",
        rule: "Anotasi terlihat & siap cetak".to_string(),
        status: if info.unprintable_or_hidden_annots == 0 {
            AuditStatus::Pass
        } else {
            AuditStatus::Warn
        },
        detail: if info.unprintable_or_hidden_annots == 0 {
            "Tidak ada anotasi tersembunyi atau non-printable.".to_string()
        } else {
            format!(
                "{} anotasi ditandai hidden atau tidak punya flag Print.",
                info.unprintable_or_hidden_annots
            )
        },
        fixable: false,
    });

    items
}

/// Evaluates practical document accessibility rules.
pub fn run_accessibility_check(info: &DocumentInspection) -> Vec<AuditItem> {
    let mut items = Vec::new();

    // 1. Permission flag
    items.push(AuditItem {
        category: "Dokumen",
        rule: "Izin aksesibilitas & ekstraksi teks".to_string(),
        status: if info.can_extract_text_perm { AuditStatus::Pass } else { AuditStatus::Fail },
        detail: if info.can_extract_text_perm {
            "Dokumen mengizinkan pembaca layar mengekstrak teks.".to_string()
        } else {
            "Dokumen dikunci sehingga ekstraksi teks/pembaca layar dibatasi.".to_string()
        },
        fixable: false,
    });

    // 2. Title
    items.push(AuditItem {
        category: "Dokumen",
        rule: "Judul dokumen (Title) tersedia".to_string(),
        status: if info.title.is_some() { AuditStatus::Pass } else { AuditStatus::Fail },
        detail: match &info.title {
            Some(t) => format!("Title: \"{}\"", t),
            None => "Metadata /Info Title masih kosong.".to_string(),
        },
        fixable: true,
    });

    // 3. Primary Language
    items.push(AuditItem {
        category: "Dokumen",
        rule: "Bahasa utama (/Lang) ditentukan".to_string(),
        status: if info.language.is_some() { AuditStatus::Pass } else { AuditStatus::Fail },
        detail: match &info.language {
            Some(l) => format!("Bahasa utama: {}", l),
            None => "Catalog /Lang belum disetel (mis. 'id' untuk Indonesia atau 'en' untuk Inggris)."
                .to_string(),
        },
        fixable: true,
    });

    // 4. Tagged PDF
    let is_tagged = info.has_mark_info_marked && info.has_struct_tree;
    items.push(AuditItem {
        category: "Struktur",
        rule: "Tagged PDF (/MarkInfo & /StructTreeRoot)".to_string(),
        status: if is_tagged { AuditStatus::Pass } else { AuditStatus::Fail },
        detail: if is_tagged {
            "Struktur tag aksesibilitas tersedia.".to_string()
        } else {
            "Dokumen belum memiliki tag struktur lengkap (/MarkInfo /Marked true + /StructTreeRoot)."
                .to_string()
        },
        fixable: false,
    });

    // 5. Bookmarks for long documents
    let bm_status = if info.page_count <= 3 || info.bookmark_count > 0 {
        AuditStatus::Pass
    } else {
        AuditStatus::Warn
    };
    items.push(AuditItem {
        category: "Navigasi",
        rule: "Bookmark / Daftar Isi untuk dokumen panjang".to_string(),
        status: bm_status,
        detail: if info.bookmark_count > 0 {
            format!("{} bookmark terdeteksi.", info.bookmark_count)
        } else if info.page_count <= 3 {
            format!("Dokumen singkat ({} halaman), bookmark bersifat opsional.", info.page_count)
        } else {
            format!("Dokumen {} halaman belum memiliki bookmark navigasi.", info.page_count)
        },
        fixable: false,
    });

    // 6. Image-only pages
    items.push(AuditItem {
        category: "Konten Halaman",
        rule: "Bebas halaman gambar-saja (perlu OCR)".to_string(),
        status: if info.image_only_pages.is_empty() {
            AuditStatus::Pass
        } else {
            AuditStatus::Warn
        },
        detail: if info.image_only_pages.is_empty() {
            "Tidak terdeteksi halaman yang hanya berisi gambar tanpa teks.".to_string()
        } else {
            let list: Vec<String> = info.image_only_pages.iter().take(10).map(|p| p.to_string()).collect();
            format!(
                "{} halaman terindikasi berbasis gambar saja (halaman: {}).",
                info.image_only_pages.len(),
                list.join(", ")
            )
        },
        fixable: false,
    });

    // 7. Tab order (/Tabs /S)
    items.push(AuditItem {
        category: "Navigasi",
        rule: "Urutan tab mengikuti struktur (/Tabs /S)".to_string(),
        status: if info.pages_missing_tabs_s.is_empty() {
            AuditStatus::Pass
        } else {
            AuditStatus::Warn
        },
        detail: if info.pages_missing_tabs_s.is_empty() {
            "Seluruh halaman sudah menggunakan /Tabs /S.".to_string()
        } else {
            format!(
                "{} dari {} halaman belum disetel /Tabs /S.",
                info.pages_missing_tabs_s.len(),
                info.page_count
            )
        },
        fixable: true,
    });

    // 8. Form field tooltips (/TU)
    items.push(AuditItem {
        category: "Form",
        rule: "Label/tooltip (/TU) pada field formulir".to_string(),
        status: if info.form_field_count == 0 || info.form_fields_missing_tooltip == 0 {
            AuditStatus::Pass
        } else {
            AuditStatus::Warn
        },
        detail: if info.form_field_count == 0 {
            "Tidak ada field formulir interaktif.".to_string()
        } else if info.form_fields_missing_tooltip == 0 {
            format!("Seluruh {} field formulir memiliki tooltip /TU.", info.form_field_count)
        } else {
            format!(
                "{} dari {} field formulir belum memiliki tooltip /TU.",
                info.form_fields_missing_tooltip, info.form_field_count
            )
        },
        fixable: false,
    });

    items
}

/// Applies safe, non-destructive accessibility and hygiene fixes:
/// sets `/Lang`, optional `/Info /Title`, `/Tabs /S` on all pages, and
/// optionally strips risky JavaScript/OpenAction/AA entries.
pub fn apply_safe_accessibility_fixes(
    input_path: &Path,
    open_password: Option<&str>,
    title: Option<&str>,
    lang: &str,
    strip_forbidden_actions: bool,
    output_path: &Path,
) -> Result<(usize, ToolkitStats), String> {
    let start = Instant::now();
    let orig_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let mut doc = load_unlocked(input_path, open_password)?;
    let mut fixes_applied = 0usize;

    // 1. Primary language in Catalog
    let clean_lang = lang.trim();
    if !clean_lang.is_empty() {
        if let Ok(cat) = doc.catalog_mut() {
            cat.set(
                "Lang",
                Object::String(clean_lang.as_bytes().to_vec(), StringFormat::Literal),
            );
            fixes_applied += 1;
        }
    }

    // 2. Document Title in /Info dictionary
    if let Some(raw_title) = title {
        let clean_title = raw_title.trim();
        if !clean_title.is_empty() {
            let info_id = doc
                .trailer
                .get(b"Info")
                .ok()
                .and_then(|o| o.as_reference().ok());
            if let Some(id) = info_id {
                if let Ok(Object::Dictionary(d)) = doc.get_object_mut(id) {
                    d.set(
                        "Title",
                        Object::String(clean_title.as_bytes().to_vec(), StringFormat::Literal),
                    );
                    fixes_applied += 1;
                }
            } else {
                let mut d = Dictionary::new();
                d.set(
                    "Title",
                    Object::String(clean_title.as_bytes().to_vec(), StringFormat::Literal),
                );
                let new_id = doc.add_object(Object::Dictionary(d));
                doc.trailer.set("Info", Object::Reference(new_id));
                fixes_applied += 1;
            }
        }
    }

    // 3. Set /Tabs /S on all pages
    let page_ids: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    for pid in &page_ids {
        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(*pid) {
            if d.get(b"Tabs").and_then(Object::as_name).ok() != Some(b"S") {
                d.set("Tabs", Object::Name(b"S".to_vec()));
                fixes_applied += 1;
            }
            if strip_forbidden_actions && d.remove(b"AA").is_some() {
                fixes_applied += 1;
            }
        }
    }

    // 4. Optional risky action cleanup
    if strip_forbidden_actions {
        if let Ok(cat) = doc.catalog_mut() {
            if cat.remove(b"OpenAction").is_some() {
                fixes_applied += 1;
            }
            if cat.remove(b"AA").is_some() {
                fixes_applied += 1;
            }
            let names_ref = cat.get(b"Names").ok().and_then(|o| o.as_reference().ok());
            if let Some(nid) = names_ref {
                if let Ok(Object::Dictionary(nd)) = doc.get_object_mut(nid) {
                    if nd.remove(b"JavaScript").is_some() {
                        fixes_applied += 1;
                    }
                }
            } else if let Ok(Object::Dictionary(nd)) = cat.get_mut(b"Names") {
                if nd.remove(b"JavaScript").is_some() {
                    fixes_applied += 1;
                }
            }
        }
    }

    save_atomic(&mut doc, output_path)?;
    let out_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok((
        fixes_applied,
        ToolkitStats {
            original_size_bytes: orig_size,
            output_size_bytes: out_size,
            duration_ms: start.elapsed().as_millis(),
            pages_processed: page_ids.len(),
        },
    ))
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "attachment.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Extracts all embedded file attachments (`/Names/EmbeddedFiles`) to `output_dir`.
pub fn extract_attachments(
    input_path: &Path,
    open_password: Option<&str>,
    output_dir: &Path,
) -> Result<Vec<(String, u64)>, String> {
    let info = inspect_document(input_path, open_password)?;
    if info.attachments.is_empty() {
        return Err("Dokumen ini tidak memiliki file lampiran tertanam (/EmbeddedFiles).".to_string());
    }
    let doc = load_unlocked(input_path, open_password)?;
    fs::create_dir_all(output_dir)
        .map_err(|e| format!("Gagal membuat folder output '{}': {}", output_dir.display(), e))?;

    let mut extracted = Vec::new();
    let mut used_names = BTreeSet::new();

    for att in &info.attachments {
        let Some(obj_id) = att.object_id else {
            continue;
        };
        let Ok(Object::Stream(s)) = doc.get_object(obj_id) else {
            continue;
        };
        let bytes = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
        let base = sanitize_filename(&att.name);
        let mut fname = base.clone();
        let mut counter = 2usize;
        while !used_names.insert(fname.to_lowercase()) {
            let p = Path::new(&base);
            let stem = p.file_stem().and_then(|v| v.to_str()).unwrap_or("attachment");
            let ext = p.extension().and_then(|v| v.to_str()).unwrap_or("");
            fname = if ext.is_empty() {
                format!("{}_{}", stem, counter)
            } else {
                format!("{}_{}.{}", stem, counter, ext)
            };
            counter += 1;
        }
        let target = output_dir.join(&fname);
        fs::write(&target, &bytes)
            .map_err(|e| format!("Gagal menyimpan lampiran '{}': {}", target.display(), e))?;
        extracted.push((fname, bytes.len() as u64));
    }

    Ok(extracted)
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Exports a standalone, offline HTML report covering document inspection,
/// PDF/A-2b readiness, font inventory, attachments, and accessibility checks.
pub fn export_audit_report_html(
    doc_name: &str,
    info: &DocumentInspection,
    pdfa_items: &[AuditItem],
    a11y_items: &[AuditItem],
    output_path: &Path,
) -> Result<(), String> {
    let mut html = String::with_capacity(4096);
    html.push_str(
        "<!DOCTYPE html><html lang=\"id\"><head><meta charset=\"utf-8\">\
         <title>Laporan Audit PDF — RustPDF</title>\
         <style>\
         body{font-family:system-ui,-apple-system,Segoe UI,sans-serif;max-width:960px;margin:2rem auto;padding:0 1rem;background:#111318;color:#e6e9ef;}\
         h1,h2{color:#fff;margin-top:1.8rem;}\
         .meta{display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:.75rem;background:#191d24;padding:1rem;border-radius:8px;border:1px solid #2b313c;}\
         table{width:100%;border-collapse:collapse;margin-top:.75rem;background:#191d24;border-radius:8px;overflow:hidden;}\
         th,td{padding:.55rem .75rem;border-bottom:1px solid #2b313c;text-align:left;font-size:.92rem;}\
         th{background:#222833;color:#cbd5e1;}\
         .PASS{color:#4ade80;font-weight:700;}\
         .WARN{color:#fbbf24;font-weight:700;}\
         .FAIL{color:#f87171;font-weight:700;}\
         </style></head><body>",
    );
    html.push_str(&format!(
        "<h1>Laporan Audit PDF</h1><p>Dokumen: <strong>{}</strong></p>",
        html_escape(doc_name)
    ));
    html.push_str(&format!(
        "<div class=\"meta\">\
         <div><strong>Versi PDF:</strong> {}</div>\
         <div><strong>Halaman:</strong> {}</div>\
         <div><strong>Objek:</strong> {}</div>\
         <div><strong>Terenkripsi:</strong> {}</div>\
         <div><strong>Tagged PDF:</strong> {}</div>\
         <div><strong>Bahasa:</strong> {}</div>\
         <div><strong>Bookmark:</strong> {}</div>\
         <div><strong>Layer (OCG):</strong> {}</div>\
         <div><strong>Form Field:</strong> {}</div>\
         <div><strong>Lampiran:</strong> {}</div>\
         </div>",
        html_escape(&info.pdf_version),
        info.page_count,
        info.object_count,
        if info.is_encrypted { "Ya" } else { "Tidak" },
        if info.has_mark_info_marked && info.has_struct_tree { "Ya" } else { "Tidak" },
        html_escape(info.language.as_deref().unwrap_or("-")),
        info.bookmark_count,
        info.layer_count,
        info.form_field_count,
        info.attachments.len(),
    ));

    let write_items = |buf: &mut String, title: &str, items: &[AuditItem]| {
        buf.push_str(&format!("<h2>{}</h2><table><tr><th>Status</th><th>Kategori</th><th>Aturan</th><th>Detail</th></tr>", html_escape(title)));
        for it in items {
            let st = it.status.label();
            buf.push_str(&format!(
                "<tr><td class=\"{st}\">{st}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                html_escape(it.category),
                html_escape(&it.rule),
                html_escape(&it.detail),
            ));
        }
        buf.push_str("</table>");
    };

    write_items(&mut html, "Kesiapan PDF/A-2b", pdfa_items);
    write_items(&mut html, "Cek Aksesibilitas (A11y)", a11y_items);

    html.push_str("<h2>Inventaris Font</h2><table><tr><th>Nama Font</th><th>Tipe</th><th>Tertanam</th></tr>");
    if info.fonts.is_empty() {
        html.push_str("<tr><td colspan=\"3\">Tidak ada font terdeteksi.</td></tr>");
    } else {
        for f in &info.fonts {
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td class=\"{}\">{}</td></tr>",
                html_escape(&f.name),
                html_escape(&f.subtype),
                if f.embedded { "PASS" } else { "FAIL" },
                if f.embedded { "Ya" } else { "Tidak" },
            ));
        }
    }
    html.push_str("</table>");

    if !info.attachments.is_empty() {
        html.push_str("<h2>Lampiran Tertanam</h2><table><tr><th>Nama File</th><th>Ukuran (byte)</th></tr>");
        for a in &info.attachments {
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td></tr>",
                html_escape(&a.name),
                a.size_bytes
            ));
        }
        html.push_str("</table>");
    }

    html.push_str("<p style=\"margin-top:2rem;color:#94a3b8;font-size:.82rem;\">Dibuat secara offline oleh RustPDF.</p></body></html>");

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    fs::write(output_path, html)
        .map_err(|e| format!("Gagal menyimpan laporan HTML '{}': {}", output_path.display(), e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stirling_tools;

    #[test]
    fn inspects_and_audits_generated_pdf() {
        let dir = std::env::temp_dir().join(format!("rustpdf_audit_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("sample.pdf");
        stirling_tools::text_or_markdown_to_pdf("# Uji Audit\n\nTeks contoh.", "Judul Awal", &src)
            .unwrap();

        let info = inspect_document(&src, None).unwrap();
        assert_eq!(info.page_count, 1);
        assert!(!info.is_encrypted);
        assert!(!info.fonts.is_empty());

        let pdfa = run_pdfa_check(&info);
        assert!(pdfa.iter().any(|i| i.status == AuditStatus::Pass));

        let a11y_before = run_accessibility_check(&info);
        assert!(a11y_before.iter().any(|i| i.rule.contains("/Lang") && i.status == AuditStatus::Fail));

        let fixed = dir.join("fixed.pdf");
        let (count, _) =
            apply_safe_accessibility_fixes(&src, None, Some("Judul Baru"), "id", true, &fixed)
                .unwrap();
        assert!(count >= 2);

        let info_after = inspect_document(&fixed, None).unwrap();
        assert_eq!(info_after.language.as_deref(), Some("id"));
        assert_eq!(info_after.title.as_deref(), Some("Judul Baru"));
        assert!(info_after.pages_missing_tabs_s.is_empty());

        let report_path = dir.join("report.html");
        export_audit_report_html(
            "sample.pdf",
            &info_after,
            &run_pdfa_check(&info_after),
            &run_accessibility_check(&info_after),
            &report_path,
        )
        .unwrap();
        let html = fs::read_to_string(&report_path).unwrap();
        assert!(html.contains("Laporan Audit PDF"));
        assert!(html.contains("Judul Baru"));

        let _ = fs::remove_dir_all(&dir);
    }
}
