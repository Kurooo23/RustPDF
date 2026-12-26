//! Character-level text selection (Adobe Acrobat style).
//!
//! A page's text is stored as an ordered list of "units" in content order.
//! For PDFium-extracted text every unit is a single character; for OCR text
//! every unit is a single word. Selection is a contiguous range of units
//! between two caret positions, so dragging selects exactly the characters
//! between the press point and the pointer instead of whole lines.

use crate::models::{PageTextSegmentModel, SearchHighlightRect};
use pdfium_render::prelude::PdfPageText;

/// Extracts one text unit per character (content order) from a PDFium text page.
/// Generated spaces / line breaks keep an empty box so copied text stays readable.
pub fn extract_char_units(
    text_page: &PdfPageText,
    page_w: f32,
    page_h: f32,
) -> Vec<PageTextSegmentModel> {
    let page_w = page_w.max(1.0);
    let page_h = page_h.max(1.0);
    let mut units = Vec::new();
    for ch in text_page.chars().iter() {
        let Some(c) = ch.unicode_char() else {
            continue;
        };
        if c == '\0' {
            continue;
        }
        let generated_ws = c.is_whitespace() && ch.is_generated().unwrap_or(false);
        let norm_rect = if generated_ws || c == '\r' || c == '\n' {
            None
        } else {
            ch.loose_bounds()
                .or_else(|_| ch.tight_bounds())
                .ok()
                .and_then(|b| {
                    let l = b.left().value.min(b.right().value);
                    let r = b.left().value.max(b.right().value);
                    let bot = b.bottom().value.min(b.top().value);
                    let t = b.bottom().value.max(b.top().value);
                    if !(l.is_finite() && r.is_finite() && t.is_finite() && bot.is_finite()) {
                        return None;
                    }
                    Some(SearchHighlightRect {
                        norm_left: (l / page_w).clamp(0.0, 1.0),
                        norm_top: (1.0 - (t / page_h)).clamp(0.0, 1.0),
                        norm_right: (r / page_w).clamp(0.0, 1.0),
                        norm_bottom: (1.0 - (bot / page_h)).clamp(0.0, 1.0),
                    })
                })
        };
        units.push(PageTextSegmentModel {
            norm_rect: norm_rect.unwrap_or(SearchHighlightRect {
                norm_left: 0.0,
                norm_top: 0.0,
                norm_right: 0.0,
                norm_bottom: 0.0,
            }),
            text: c.to_string(),
        });
    }
    units
}

/// Returns true when the unit has a visible bounding box (generated spaces and
/// line breaks from PDFium have zero-size boxes).
pub fn has_area(r: &SearchHighlightRect) -> bool {
    r.norm_right > r.norm_left
        && r.norm_bottom > r.norm_top
        && r.norm_left.is_finite()
        && r.norm_top.is_finite()
        && r.norm_right.is_finite()
        && r.norm_bottom.is_finite()
}

/// Two boxes are on the same text line when they overlap vertically by at
/// least half of the smaller box height.
fn same_line(a: &SearchHighlightRect, b: &SearchHighlightRect) -> bool {
    let overlap = a.norm_bottom.min(b.norm_bottom) - a.norm_top.max(b.norm_top);
    let min_h = (a.norm_bottom - a.norm_top).min(b.norm_bottom - b.norm_top);
    min_h > 0.0 && overlap >= min_h * 0.5
}

/// Index of the visible unit closest to the normalized point.
pub fn nearest_unit(units: &[PageTextSegmentModel], nx: f32, ny: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, u) in units.iter().enumerate() {
        let r = &u.norm_rect;
        if !has_area(r) {
            continue;
        }
        let dx = (r.norm_left - nx).max(nx - r.norm_right).max(0.0);
        let dy = (r.norm_top - ny).max(ny - r.norm_bottom).max(0.0);
        // Vertical distance dominates so the pointer snaps to the nearest line first.
        let score = dy * 6.0 + dx;
        if best.map_or(true, |(_, s)| score < s) {
            best = Some((i, score));
            if score == 0.0 {
                break;
            }
        }
    }
    best.map(|(i, _)| i)
}

/// Caret position (0..=units.len()) for a normalized point. A caret sits
/// between units: pointing at the right half of a character places the caret
/// after it.
pub fn caret_at(units: &[PageTextSegmentModel], nx: f32, ny: f32) -> Option<usize> {
    let idx = nearest_unit(units, nx, ny)?;
    let r = &units[idx].norm_rect;
    let center_x = (r.norm_left + r.norm_right) * 0.5;
    Some(if nx > center_x { idx + 1 } else { idx })
}

/// Builds highlight rectangles (one per line fragment) and the selected text
/// for the caret range between `a` and `b`.
pub fn selection_for_range(
    units: &[PageTextSegmentModel],
    a: usize,
    b: usize,
) -> (Vec<SearchHighlightRect>, String) {
    let lo = a.min(b).min(units.len());
    let hi = a.max(b).min(units.len());
    let mut rects: Vec<SearchHighlightRect> = Vec::new();
    let mut text = String::new();
    let mut last_visible: Option<SearchHighlightRect> = None;

    for u in &units[lo..hi] {
        let r = &u.norm_rect;
        if has_area(r) {
            if let Some(prev) = &last_visible {
                let center_y = (r.norm_top + r.norm_bottom) * 0.5;
                let new_line = center_y > prev.norm_bottom || center_y < prev.norm_top;
                if new_line && !text.is_empty() && !text.ends_with('\n') && !text.ends_with('\r')
                {
                    while text.ends_with(' ') || text.ends_with('\t') {
                        text.pop();
                    }
                    text.push('\n');
                }
            }

            let merged = match rects.last_mut() {
                Some(line)
                    if same_line(line, r)
                        && r.norm_left >= line.norm_left - 0.002
                        && r.norm_left - line.norm_right < 0.08 =>
                {
                    line.norm_left = line.norm_left.min(r.norm_left);
                    line.norm_right = line.norm_right.max(r.norm_right);
                    line.norm_top = line.norm_top.min(r.norm_top);
                    line.norm_bottom = line.norm_bottom.max(r.norm_bottom);
                    true
                }
                _ => false,
            };
            if !merged {
                rects.push(r.clone());
            }
            last_visible = Some(r.clone());
        }
        text.push_str(&u.text);
    }

    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text
        .lines()
        .map(|l| l.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    (rects, text)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\''
}

fn is_word_unit(u: &PageTextSegmentModel) -> bool {
    let t = u.text.trim();
    !t.is_empty() && t.chars().all(is_word_char)
}

/// Caret range of the word under the point (double-click).
pub fn word_range_at(units: &[PageTextSegmentModel], nx: f32, ny: f32) -> Option<(usize, usize)> {
    let idx = nearest_unit(units, nx, ny)?;
    if !is_word_unit(&units[idx]) {
        return Some((idx, idx + 1));
    }
    let mut lo = idx;
    while lo > 0 && is_word_unit(&units[lo - 1]) && units[lo - 1].text.chars().count() == 1 {
        lo -= 1;
    }
    let mut hi = idx + 1;
    while hi < units.len() && is_word_unit(&units[hi]) && units[hi].text.chars().count() == 1 {
        hi += 1;
    }
    // OCR units are whole words: never merge neighbouring words.
    if units[idx].text.trim().chars().count() > 1 {
        return Some((idx, idx + 1));
    }
    Some((lo, hi))
}

/// Caret range of the whole text line under the point (triple-click).
pub fn line_range_at(units: &[PageTextSegmentModel], nx: f32, ny: f32) -> Option<(usize, usize)> {
    let idx = nearest_unit(units, nx, ny)?;
    let anchor = units[idx].norm_rect.clone();
    let mut lo = idx;
    while lo > 0 {
        let r = &units[lo - 1].norm_rect;
        if has_area(r) && !same_line(r, &anchor) {
            break;
        }
        lo -= 1;
    }
    let mut hi = idx + 1;
    while hi < units.len() {
        let r = &units[hi].norm_rect;
        if has_area(r) && !same_line(r, &anchor) {
            break;
        }
        hi += 1;
    }
    // Drop leading/trailing invisible units (generated line breaks).
    while lo < idx && !has_area(&units[lo].norm_rect) {
        lo += 1;
    }
    while hi > idx + 1 && !has_area(&units[hi - 1].norm_rect) {
        hi -= 1;
    }
    Some((lo, hi))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(text: &str, l: f32, t: f32, r: f32, b: f32) -> PageTextSegmentModel {
        PageTextSegmentModel {
            norm_rect: SearchHighlightRect {
                norm_left: l,
                norm_top: t,
                norm_right: r,
                norm_bottom: b,
            },
            text: text.to_string(),
        }
    }

    fn empty(text: &str) -> PageTextSegmentModel {
        unit(text, 0.0, 0.0, 0.0, 0.0)
    }

    /// Two lines: "Hello world" / "Second"
    fn sample() -> Vec<PageTextSegmentModel> {
        let mut v = Vec::new();
        let line1 = "Hello world";
        for (i, c) in line1.chars().enumerate() {
            let l = 0.1 + i as f32 * 0.02;
            if c == ' ' {
                v.push(empty(" "));
            } else {
                v.push(unit(&c.to_string(), l, 0.10, l + 0.018, 0.12));
            }
        }
        v.push(empty("\r"));
        v.push(empty("\n"));
        for (i, c) in "Second".chars().enumerate() {
            let l = 0.1 + i as f32 * 0.02;
            v.push(unit(&c.to_string(), l, 0.14, l + 0.018, 0.16));
        }
        v
    }

    #[test]
    fn drag_inside_line_selects_only_some_characters() {
        let units = sample();
        // From before 'H' to the middle of the second 'l' (index 3, right half).
        let a = caret_at(&units, 0.101, 0.11).unwrap();
        let b = caret_at(&units, 0.1 + 3.0 * 0.02 + 0.015, 0.11).unwrap();
        let (rects, text) = selection_for_range(&units, a, b);
        assert_eq!(text, "Hell");
        assert_eq!(rects.len(), 1);
        assert!(rects[0].norm_right < 0.2, "selection must not span the whole line");
    }

    #[test]
    fn drag_across_lines_produces_one_rect_per_line_and_newline() {
        let units = sample();
        let a = caret_at(&units, 0.1 + 6.0 * 0.02 + 0.001, 0.11).unwrap(); // before 'w'
        let b = caret_at(&units, 0.1 + 2.0 * 0.02 + 0.015, 0.15).unwrap(); // after 'c'
        let (rects, text) = selection_for_range(&units, a, b);
        assert_eq!(text, "world\nSec");
        assert_eq!(rects.len(), 2);
    }

    #[test]
    fn double_click_selects_word_and_triple_click_selects_line() {
        let units = sample();
        let (lo, hi) = word_range_at(&units, 0.1 + 7.0 * 0.02 + 0.005, 0.11).unwrap();
        assert_eq!(selection_for_range(&units, lo, hi).1, "world");
        let (lo, hi) = line_range_at(&units, 0.105, 0.11).unwrap();
        assert_eq!(selection_for_range(&units, lo, hi).1, "Hello world");
    }

    #[test]
    #[ignore = "requires dist/pdfium.dll and the local sample PDF"]
    fn real_pdf_partial_line_selection() {
        use pdfium_render::prelude::*;
        let pdf = std::path::Path::new(r"E:\downloads\[2025] B PANDUAN KEPENULISAN TUGAS AKHIR ITK.pdf");
        let bindings = Pdfium::bind_to_library(r"E:\Projek\replica-pdf\dist\pdfium.dll").unwrap();
        let pdfium = Pdfium::new(bindings);
        let doc = pdfium.load_pdf_from_file(pdf, None).unwrap();
        for page_idx in 0..4u16 {
            let page = doc.pages().get(page_idx.into()).unwrap();
            let (w, h) = (page.width().value, page.height().value);
            let text = page.text().unwrap();
            let units = extract_char_units(&text, w, h);
            let visible: Vec<usize> = (0..units.len()).filter(|&i| has_area(&units[i].norm_rect)).collect();
            if visible.len() < 40 {
                continue;
            }
            // Find a line with at least 15 visible chars.
            let start = visible[0];
            let first = &units[start].norm_rect;
            let line: Vec<usize> = visible
                .iter()
                .copied()
                .take_while(|&i| same_line(&units[i].norm_rect, first))
                .collect();
            println!("page {} units={} first line len={}", page_idx + 1, units.len(), line.len());
            if line.len() < 8 {
                continue;
            }
            let a_r = &units[line[0]].norm_rect;
            let b_r = &units[line[4]].norm_rect;
            let a = caret_at(&units, a_r.norm_left + 0.0005, (a_r.norm_top + a_r.norm_bottom) / 2.0).unwrap();
            let b = caret_at(&units, b_r.norm_right - 0.0005, (b_r.norm_top + b_r.norm_bottom) / 2.0).unwrap();
            let (rects, sel) = selection_for_range(&units, a, b);
            let (_, full) = line_range_at(&units, a_r.norm_left + 0.0005, (a_r.norm_top + a_r.norm_bottom) / 2.0)
                .map(|(lo, hi)| selection_for_range(&units, lo, hi))
                .unwrap();
            println!("selected={:?} rects={} full line={:?}", sel, rects.len(), full);
            assert!(!rects.is_empty());
            assert_eq!(sel.chars().filter(|c| !c.is_whitespace()).count(), 5);
            assert!(sel.len() < full.len());
            return;
        }
        panic!("no suitable text line found");
    }
}
