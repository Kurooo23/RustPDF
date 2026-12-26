//! Offline Visual Automation Pipeline Engine (inspired by Stirling-PDF Pipelines).
//!
//! Chains multiple PDF operations in sequence over a single file or a batch of
//! files, storing intermediate stages safely in a temp workspace and cleaning up
//! automatically.

use crate::security::Permissions;
use crate::stirling_tools::{
    self, CompressLevel, PageNumberConfig, SanitizeOptions, StandardPageSize,
};
use crate::toolkit::PdfToolkit;
use pdfium_render::prelude::Pdfium;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PipelineStep {
    Sanitize(SanitizeOptions),
    RemoveBlankPages,
    ReversePages,
    RotateAll(i32),
    StandardizeSize(StandardPageSize),
    AddPageNumbers(PageNumberConfig),
    AddWatermark(String),
    AddHeaderFooter { header: String, footer: String },
    Compress(CompressLevel),
    ConvertGrayscale,
    Flatten,
    Protect {
        user_password: String,
        owner_password: String,
    },
}

impl PipelineStep {
    pub fn label(&self) -> String {
        match self {
            Self::Sanitize(_) => "Sanitize PDF (Hapus JS, Action, Metadata)".to_string(),
            Self::RemoveBlankPages => "Hapus Halaman Kosong".to_string(),
            Self::ReversePages => "Balik Urutan Halaman".to_string(),
            Self::RotateAll(deg) => format!("Putar Semua Halaman ({}°)", deg),
            Self::StandardizeSize(sz) => format!("Standarisasi Ukuran ({})", sz.label()),
            Self::AddPageNumbers(cfg) => format!("Tambah Nomor Halaman ({})", cfg.format),
            Self::AddWatermark(txt) => format!("Tambah Watermark (\"{}\")", txt),
            Self::AddHeaderFooter { .. } => "Tambah Header / Footer".to_string(),
            Self::Compress(lvl) => format!("Kompres PDF ({})", lvl.label()),
            Self::ConvertGrayscale => "Konversi ke Grayscale (Hitam Putih)".to_string(),
            Self::Flatten => "Flatten Anotasi & Form".to_string(),
            Self::Protect { .. } => "Enkripsi Kata Sandi (RC4-128)".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineConfig {
    pub name: String,
    pub steps: Vec<PipelineStep>,
}

impl PipelineConfig {
    pub fn preset_safe_share() -> Self {
        Self {
            name: "Kirim Aman / Publikasi".to_string(),
            steps: vec![
                PipelineStep::Sanitize(SanitizeOptions::default()),
                PipelineStep::RemoveBlankPages,
                PipelineStep::Compress(CompressLevel::Lossless),
            ],
        }
    }

    pub fn preset_print_archive() -> Self {
        Self {
            name: "Siap Cetak & Arsip A4".to_string(),
            steps: vec![
                PipelineStep::RemoveBlankPages,
                PipelineStep::StandardizeSize(StandardPageSize::A4),
                PipelineStep::AddPageNumbers(PageNumberConfig::default()),
                PipelineStep::Compress(CompressLevel::Lossless),
            ],
        }
    }

    pub fn preset_watermark_secure(watermark: &str, password: &str) -> Self {
        let mut steps = vec![
            PipelineStep::Sanitize(SanitizeOptions::default()),
            PipelineStep::AddWatermark(watermark.to_string()),
            PipelineStep::Compress(CompressLevel::Lossless),
        ];
        if !password.is_empty() {
            steps.push(PipelineStep::Protect {
                user_password: password.to_string(),
                owner_password: String::new(),
            });
        }
        Self {
            name: "Watermark & Proteksi".to_string(),
            steps,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PipelineRunReport {
    pub files_processed: usize,
    pub files_failed: usize,
    pub total_orig_bytes: u64,
    pub total_out_bytes: u64,
    pub duration_ms: u128,
    pub logs: Vec<String>,
}

/// Runs all `steps` sequentially on a single input PDF, writing the final result to `output_path`.
pub fn run_single(
    input_path: &Path,
    open_password: Option<&str>,
    steps: &[PipelineStep],
    pdfium: Option<&Pdfium>,
    output_path: &Path,
) -> Result<(u64, u64, Vec<String>), String> {
    if steps.is_empty() {
        return Err("Pipeline kosong — tambahkan minimal satu langkah.".to_string());
    }
    let orig_bytes = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let work_dir = std::env::temp_dir().join(format!(
        "rustpdf_pipe_{}_{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    fs::create_dir_all(&work_dir).map_err(|e| format!("Gagal membuat folder kerja: {}", e))?;

    let mut cur_in = input_path.to_path_buf();
    let mut cur_pw = open_password;
    let mut logs = Vec::new();

    let run_res: Result<(), String> = (|| {
        for (i, step) in steps.iter().enumerate() {
            let is_last = i + 1 == steps.len();
            let step_out = if is_last {
                output_path.to_path_buf()
            } else {
                work_dir.join(format!("step_{:02}.pdf", i + 1))
            };

            match step {
                PipelineStep::Sanitize(opts) => {
                    let (_, rep) = stirling_tools::sanitize_pdf(&cur_in, cur_pw, *opts, &step_out)?;
                    logs.push(format!("✓ {} ({} item dibersihkan)", step.label(), rep.total_removed()));
                }
                PipelineStep::RemoveBlankPages => {
                    let (_, rem) = stirling_tools::remove_blank_pages(&cur_in, cur_pw, &step_out)?;
                    logs.push(format!("✓ {} ({} halaman kosong dihapus)", step.label(), rem.len()));
                }
                PipelineStep::ReversePages => {
                    stirling_tools::reverse_pages(&cur_in, cur_pw, &step_out)?;
                    logs.push(format!("✓ {}", step.label()));
                }
                PipelineStep::RotateAll(deg) => {
                    PdfToolkit::rotate_pages(&cur_in, &[], *deg, &step_out)?;
                    logs.push(format!("✓ {}", step.label()));
                }
                PipelineStep::StandardizeSize(sz) => {
                    stirling_tools::standardize_page_size(&cur_in, cur_pw, *sz, &step_out)?;
                    logs.push(format!("✓ {}", step.label()));
                }
                PipelineStep::AddPageNumbers(cfg) => {
                    stirling_tools::add_page_numbers(&cur_in, cur_pw, cfg, &step_out)?;
                    logs.push(format!("✓ {}", step.label()));
                }
                PipelineStep::AddWatermark(txt) => {
                    PdfToolkit::add_text_watermark(&cur_in, txt, &step_out)?;
                    logs.push(format!("✓ {}", step.label()));
                }
                PipelineStep::AddHeaderFooter { header, footer } => {
                    stirling_tools::add_header_footer(&cur_in, cur_pw, header, footer, 10.0, &step_out)?;
                    logs.push(format!("✓ {}", step.label()));
                }
                PipelineStep::Compress(lvl) => {
                    stirling_tools::compress_advanced(&cur_in, cur_pw, *lvl, pdfium, &step_out)?;
                    logs.push(format!("✓ {}", step.label()));
                }
                PipelineStep::ConvertGrayscale => {
                    let p = pdfium.ok_or("Engine PDFium diperlukan untuk konversi Grayscale")?;
                    stirling_tools::convert_to_grayscale(&cur_in, cur_pw, p, &step_out)?;
                    logs.push(format!("✓ {}", step.label()));
                }
                PipelineStep::Flatten => {
                    stirling_tools::flatten_pdf(&cur_in, cur_pw, pdfium, &step_out)?;
                    logs.push(format!("✓ {}", step.label()));
                }
                PipelineStep::Protect {
                    user_password,
                    owner_password,
                } => {
                    PdfToolkit::protect_pdf(
                        &cur_in,
                        cur_pw,
                        user_password,
                        owner_password,
                        Permissions::default(),
                        &step_out,
                    )?;
                    logs.push(format!("✓ {}", step.label()));
                }
            }
            cur_in = step_out;
            cur_pw = None; // Intermediate stages are unlocked until Protect
        }
        Ok(())
    })();

    let _ = fs::remove_dir_all(&work_dir);
    run_res?;
    let out_bytes = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    Ok((orig_bytes, out_bytes, logs))
}

/// Runs a pipeline over a batch of PDF files, saving outputs into `output_dir`.
pub fn run_batch(
    inputs: &[PathBuf],
    steps: &[PipelineStep],
    pdfium: Option<&Pdfium>,
    output_dir: &Path,
) -> Result<PipelineRunReport, String> {
    let start = Instant::now();
    if inputs.is_empty() {
        return Err("Pilih minimal satu berkas PDF untuk diproses.".to_string());
    }
    fs::create_dir_all(output_dir).map_err(|e| format!("Gagal membuat folder output: {}", e))?;

    let mut report = PipelineRunReport {
        files_processed: 0,
        files_failed: 0,
        total_orig_bytes: 0,
        total_out_bytes: 0,
        duration_ms: 0,
        logs: Vec::new(),
    };

    for input in inputs {
        let stem = input
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "document".to_string());
        let out_file = output_dir.join(format!("{}_processed.pdf", stem));
        match run_single(input, None, steps, pdfium, &out_file) {
            Ok((orig, out, step_logs)) => {
                report.files_processed += 1;
                report.total_orig_bytes += orig;
                report.total_out_bytes += out;
                report.logs.push(format!(
                    "✔ {} -> {} ({} KB -> {} KB)",
                    input.file_name().unwrap_or_default().to_string_lossy(),
                    out_file.file_name().unwrap_or_default().to_string_lossy(),
                    orig / 1024,
                    out / 1024
                ));
                report.logs.extend(step_logs.into_iter().map(|l| format!("   {}", l)));
            }
            Err(e) => {
                report.files_failed += 1;
                report.logs.push(format!(
                    "✖ {}: {}",
                    input.file_name().unwrap_or_default().to_string_lossy(),
                    e
                ));
            }
        }
    }
    report.duration_ms = start.elapsed().as_millis();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_chains_multiple_steps_cleanly() {
        let dir = std::env::temp_dir().join(format!("rustpdf_pipe_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("doc.pdf");
        stirling_tools::text_or_markdown_to_pdf("# Uji Pipeline\n\nKonten rahasia.", "Uji", &src)
            .unwrap();

        let out = dir.join("out.pdf");
        let cfg = PipelineConfig::preset_print_archive();
        let (orig, final_sz, logs) = run_single(&src, None, &cfg.steps, None, &out).unwrap();
        assert!(orig > 0 && final_sz > 0);
        assert_eq!(logs.len(), cfg.steps.len());
        assert!(out.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
