//! Native offline printing on Windows via GDI (`comdlg32.dll` / `gdi32.dll`).
//! Opens the standard Windows Print dialog (`PrintDlgW`) and renders each
//! selected page through PDFium at printer DPI directly to the printer DC.

use pdfium_render::prelude::*;
use std::path::Path;

#[cfg(windows)]
pub fn print_pdf_document(
    pdfium: &Pdfium,
    pdf_path: &Path,
    password: Option<&str>,
    doc_title: &str,
) -> Result<usize, String> {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Graphics::Gdi::{
        DeleteDC, GetDeviceCaps, SetStretchBltMode, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS, HALFTONE, HORZRES, SRCCOPY, VERTRES,
    };
    use windows_sys::Win32::Storage::Xps::{
        AbortDoc, EndDoc, EndPage, StartDocW, StartPage, DOCINFOW,
    };
    use windows_sys::Win32::UI::Controls::Dialogs::{
        PrintDlgW, PD_ALLPAGES, PD_NOSELECTION, PD_PAGENUMS, PD_RETURNDC,
        PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW,
    };

    let doc = pdfium
        .load_pdf_from_file(pdf_path, password)
        .map_err(|e| format!("Gagal memuat dokumen untuk dicetak: {:?}", e))?;

    let total_pages = doc.pages().len() as u16;
    if total_pages == 0 {
        return Err("Dokumen tidak memiliki halaman".to_string());
    }

    unsafe {
        let mut pd: PRINTDLGW = zeroed();
        pd.lStructSize = size_of::<PRINTDLGW>() as u32;
        pd.Flags = PD_RETURNDC | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE | PD_ALLPAGES;
        pd.nFromPage = 1;
        pd.nToPage = total_pages;
        pd.nMinPage = 1;
        pd.nMaxPage = total_pages;
        pd.nCopies = 1;

        if PrintDlgW(&mut pd) == 0 {
            return Err("Pencetakan dibatalkan".to_string());
        }

        let hdc = pd.hDC;
        if hdc == 0 {
            return Err("Gagal memperoleh konteks perangkat printer (HDC)".to_string());
        }

        let (from_page, to_page) = if (pd.Flags & PD_PAGENUMS) != 0 {
            let f = pd.nFromPage.max(1).min(total_pages);
            let t = pd.nToPage.max(f).min(total_pages);
            (f, t)
        } else {
            (1, total_pages)
        };

        let mut wide_title: Vec<u16> = doc_title.encode_utf16().collect();
        wide_title.push(0);

        let mut doc_info: DOCINFOW = zeroed();
        doc_info.cbSize = size_of::<DOCINFOW>() as i32;
        doc_info.lpszDocName = wide_title.as_ptr();

        if StartDocW(hdc, &doc_info) <= 0 {
            DeleteDC(hdc);
            return Err("Gagal memulai antrean cetak Windows (StartDocW)".to_string());
        }

        let printer_w = GetDeviceCaps(hdc, HORZRES).max(1);
        let printer_h = GetDeviceCaps(hdc, VERTRES).max(1);
        SetStretchBltMode(hdc, HALFTONE);

        let mut printed_count = 0usize;

        for page_num in from_page..=to_page {
            let page = match doc.pages().get((page_num - 1).into()) {
                Ok(p) => p,
                Err(_) => continue,
            };

            let pw = page.width().value.max(1.0);
            let ph = page.height().value.max(1.0);
            let page_aspect = pw / ph;
            let printer_aspect = printer_w as f32 / printer_h as f32;

            let (dest_w, dest_h) = if page_aspect > printer_aspect {
                let w = printer_w;
                let h = ((w as f32) / page_aspect).round() as i32;
                (w, h.max(1))
            } else {
                let h = printer_h;
                let w = ((h as f32) * page_aspect).round() as i32;
                (w.max(1), h)
            };

            let offset_x = (printer_w - dest_w) / 2;
            let offset_y = (printer_h - dest_h) / 2;

            // Render at up to 2400px on the long edge for crisp text without huge RAM spikes
            let render_w = dest_w.clamp(1200, 2400);
            let config = PdfRenderConfig::new()
                .set_target_width(render_w)
                .render_form_data(true)
                .render_annotations(true);

            let bitmap = match page.render_with_config(&config) {
                Ok(b) => b,
                Err(_) => {
                    AbortDoc(hdc);
                    DeleteDC(hdc);
                    return Err(format!("Gagal me-render halaman {} untuk cetak", page_num));
                }
            };

            let img = match bitmap.as_image() {
                Ok(i) => i.into_rgba8(),
                Err(_) => {
                    AbortDoc(hdc);
                    DeleteDC(hdc);
                    return Err(format!("Gagal mengonversi halaman {}", page_num));
                }
            };

            let (bw, bh) = (img.width() as i32, img.height() as i32);
            // Convert RGBA to BGRA for Windows GDI 32-bit DIB
            let mut bgra = img.into_raw();
            for px in bgra.chunks_exact_mut(4) {
                px.swap(0, 2);
            }

            if StartPage(hdc) <= 0 {
                AbortDoc(hdc);
                DeleteDC(hdc);
                return Err(format!("StartPage gagal pada halaman {}", page_num));
            }

            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = bw;
            bmi.bmiHeader.biHeight = -bh; // top-down DIB
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB as u32;

            StretchDIBits(
                hdc,
                offset_x,
                offset_y,
                dest_w,
                dest_h,
                0,
                0,
                bw,
                bh,
                bgra.as_ptr() as *const c_void,
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );

            EndPage(hdc);
            printed_count += 1;
        }

        EndDoc(hdc);
        DeleteDC(hdc);
        Ok(printed_count)
    }
}

#[cfg(target_os = "macos")]
const MACOS_PRINT_JXA: &str = r#"
ObjC.import("PDFKit");
ObjC.import("AppKit");
function run(argv) {
  var app = $.NSApplication.sharedApplication;
  app.setActivationPolicy($.NSApplicationActivationPolicyAccessory);
  app.activateIgnoringOtherApps(true);
  var doc = $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(argv[0]));
  if (!doc || doc.isNil()) return "ERR:Gagal memuat dokumen untuk dicetak";
  var stdinData = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
  var pw = ObjC.unwrap($.NSString.alloc.initWithDataEncoding(stdinData, $.NSUTF8StringEncoding));
  if (doc.isLocked && (!pw || !doc.unlockWithPassword(pw))) {
    return "ERR:Kata sandi PDF tidak valid untuk mencetak";
  }
  var pages = Number(doc.pageCount);
  if (pages <= 0) return "ERR:Dokumen tidak memiliki halaman";
  var pi = $.NSPrintInfo.sharedPrintInfo;
  var op = doc.printOperationForPrintInfoScalingModeAutoRotate(pi, 1, true);
  if (!op || op.isNil()) return "ERR:Gagal membuat operasi cetak macOS";
  if (argv.length > 1 && argv[1]) op.jobTitle = $(argv[1]);
  op.showsPrintPanel = true;
  op.showsProgressPanel = true;
  return op.runOperation ? ("OK:" + pages) : "CANCEL";
}
"#;

#[cfg(target_os = "macos")]
fn parse_macos_print_output(stdout: &str) -> Result<usize, String> {
    let trimmed = stdout.trim();
    if let Some(n) = trimmed.strip_prefix("OK:") {
        n.parse::<usize>()
            .map_err(|_| format!("Output cetak macOS tidak valid: {}", trimmed))
    } else if trimmed == "CANCEL" {
        Err("Pencetakan dibatalkan".to_string())
    } else if let Some(msg) = trimmed.strip_prefix("ERR:") {
        Err(msg.to_string())
    } else {
        Err(format!("Gagal mencetak di macOS: {}", trimmed))
    }
}

#[cfg(target_os = "macos")]
pub fn print_pdf_document(
    _pdfium: &Pdfium,
    pdf_path: &Path,
    password: Option<&str>,
    doc_title: &str,
) -> Result<usize, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("osascript")
        .args([
            "-l",
            "JavaScript",
            "-e",
            MACOS_PRINT_JXA,
            &pdf_path.to_string_lossy(),
            doc_title,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Gagal membuka dialog cetak macOS: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        if let Some(pw) = password {
            let _ = stdin.write_all(pw.as_bytes());
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("Gagal menunggu proses cetak macOS: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "Gagal menjalankan dialog cetak macOS".to_string()
        } else {
            format!("Gagal mencetak di macOS: {}", stderr)
        });
    }

    parse_macos_print_output(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn print_pdf_document(
    _pdfium: &Pdfium,
    _pdf_path: &Path,
    _password: Option<&str>,
    _doc_title: &str,
) -> Result<usize, String> {
    Err("Pencetakan langsung hanya didukung di Windows dan macOS".to_string())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn parse_macos_print_output_handles_ok_cancel_and_error() {
        assert_eq!(parse_macos_print_output("OK:5\n"), Ok(5));
        assert_eq!(
            parse_macos_print_output("CANCEL\n"),
            Err("Pencetakan dibatalkan".to_string())
        );
        assert_eq!(
            parse_macos_print_output("ERR:Dokumen tidak memiliki halaman"),
            Err("Dokumen tidak memiliki halaman".to_string())
        );
    }
}
