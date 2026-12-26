use crate::editor::resolve_page_dimensions;
use crate::models::{DocumentMetadata, OutlineItem};
use lopdf::Document;
use pdfium_render::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum OpenDocError {
    PasswordRequired,
    InvalidPassword,
    Other(String),
}

pub struct LoadedDocument {
    pub path: PathBuf,
    pub doc: Document,
    pub metadata: DocumentMetadata,
    pub page_ids: Vec<u32>,
    /// Original page dimensions in PDF points: 1-based page -> (width_pt, height_pt)
    pub page_dimensions: HashMap<usize, (f32, f32)>,
    pub outline: Vec<OutlineItem>,
    pub is_encrypted: bool,
    pub open_password: Option<String>,
}

impl LoadedDocument {
    pub fn open_with_password(
        path: &Path,
        password: Option<&str>,
        pdfium: Option<&Pdfium>,
    ) -> Result<Self, OpenDocError> {
        let file_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);

        // First check with PDFium if available (handles all PDF 1.4-2.0 encryption revisions)
        if let Some(pdfium_engine) = pdfium {
            match pdfium_engine.load_pdf_from_file(path, password) {
                Err(PdfiumError::PdfiumLibraryInternalError(
                    PdfiumInternalError::PasswordError,
                )) => {
                    return if password.is_some() {
                        Err(OpenDocError::InvalidPassword)
                    } else {
                        Err(OpenDocError::PasswordRequired)
                    };
                }
                _ => {}
            }
        }

        let mut doc = Document::load(path)
            .map_err(|e| OpenDocError::Other(format!("Gagal memuat dokumen PDF: {}", e)))?;

        let was_encrypted = doc.is_encrypted();
        if was_encrypted {
            match password {
                Some(pw) => {
                    if doc.decrypt(pw).is_err() {
                        // Try empty password fallback if user didn't need one
                        if pdfium.is_none() {
                            return Err(OpenDocError::InvalidPassword);
                        }
                    }
                }
                None => {
                    // Try empty user password (owner-only lock) before prompting
                    if doc.decrypt("").is_err() {
                        return Err(OpenDocError::PasswordRequired);
                    }
                }
            }
        }

        let pages_map = doc.get_pages();
        let mut page_ids: Vec<u32> = pages_map.keys().copied().collect();
        page_ids.sort();

        let mut page_dimensions = HashMap::new();
        for (&p_num, &pid) in &pages_map {
            page_dimensions.insert(p_num as usize, resolve_page_dimensions(&doc, pid));
        }

        let mut meta = DocumentMetadata {
            page_count: page_ids.len(),
            file_size_bytes: file_size,
            ..Default::default()
        };

        // Parse trailer Info dictionary if available
        if let Ok(info_ref) = doc.trailer.get(b"Info") {
            if let Ok(info_id) = info_ref.as_reference() {
                if let Ok(info_obj) = doc.get_object(info_id) {
                    if let Ok(dict) = info_obj.as_dict() {
                        if let Ok(title) = dict.get(b"Title").and_then(|o| o.as_str()) {
                            meta.title = String::from_utf8_lossy(title).to_string();
                        }
                        if let Ok(author) = dict.get(b"Author").and_then(|o| o.as_str()) {
                            meta.author = String::from_utf8_lossy(author).to_string();
                        }
                        if let Ok(subject) = dict.get(b"Subject").and_then(|o| o.as_str()) {
                            meta.subject = String::from_utf8_lossy(subject).to_string();
                        }
                        if let Ok(creator) = dict.get(b"Creator").and_then(|o| o.as_str()) {
                            meta.creator = String::from_utf8_lossy(creator).to_string();
                        }
                        if let Ok(producer) = dict.get(b"Producer").and_then(|o| o.as_str()) {
                            meta.producer = String::from_utf8_lossy(producer).to_string();
                        }
                    }
                }
            }
        }

        let mut outline = Vec::new();
        if let Some(pdfium_engine) = pdfium {
            if let Ok(pdf_doc) = pdfium_engine.load_pdf_from_file(path, password) {
                if meta.page_count == 0 {
                    meta.page_count = pdf_doc.pages().len() as usize;
                    page_ids = (1..=meta.page_count as u32).collect();
                }
                for (idx, p) in pdf_doc.pages().iter().enumerate() {
                    page_dimensions
                        .entry(idx + 1)
                        .or_insert((p.width().value.max(1.0), p.height().value.max(1.0)));
                }
                let md = pdf_doc.metadata();
                if meta.title.is_empty() {
                    if let Some(t) = md.get(PdfDocumentMetadataTagType::Title) {
                        meta.title = t.value().to_string();
                    }
                }
                if meta.author.is_empty() {
                    if let Some(t) = md.get(PdfDocumentMetadataTagType::Author) {
                        meta.author = t.value().to_string();
                    }
                }
                if meta.subject.is_empty() {
                    if let Some(t) = md.get(PdfDocumentMetadataTagType::Subject) {
                        meta.subject = t.value().to_string();
                    }
                }
                if meta.creator.is_empty() {
                    if let Some(t) = md.get(PdfDocumentMetadataTagType::Creator) {
                        meta.creator = t.value().to_string();
                    }
                }
                if meta.producer.is_empty() {
                    if let Some(t) = md.get(PdfDocumentMetadataTagType::Producer) {
                        meta.producer = t.value().to_string();
                    }
                }

                // Extract bookmarks / outline tree
                for bm in pdf_doc.bookmarks().iter() {
                    if let Some(title) = bm.title() {
                        if !title.trim().is_empty() {
                            let page = bm
                                .destination()
                                .and_then(|d| d.page_index().ok())
                                .map(|idx| idx as usize + 1);
                            let mut depth = 0usize;
                            let mut parent = bm.parent();
                            while let Some(p) = parent {
                                depth += 1;
                                if depth > 8 {
                                    break;
                                }
                                parent = p.parent();
                            }
                            outline.push(OutlineItem { title, depth, page });
                        }
                    }
                }
            }
        }

        if meta.title.trim().is_empty() {
            meta.title = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Dokumen PDF".to_string());
        }

        Ok(Self {
            path: path.to_path_buf(),
            doc,
            metadata: meta,
            page_ids,
            page_dimensions,
            outline,
            is_encrypted: was_encrypted,
            open_password: password.map(|s| s.to_string()),
        })
    }

    pub fn get_page_count(&self) -> usize {
        self.page_ids.len()
    }

    pub fn get_page_size_pts(&self, orig_page: usize) -> (f32, f32) {
        self.page_dimensions
            .get(&orig_page)
            .copied()
            .unwrap_or((595.0, 842.0))
    }

    pub fn get_page_text(&self, page: usize) -> String {
        if page < 1 || page > self.page_ids.len() {
            return String::new();
        }
        match self.doc.extract_text(&[page as u32]) {
            Ok(text) => text,
            Err(_) => String::new(),
        }
    }
}
