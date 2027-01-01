<div align="center">
  <img src="assets/app_icon.png" alt="RustPDF Logo" width="96" height="96" />

  <h1>RustPDF</h1>
  <p><strong>Pembaca, Editor, dan Toolkit PDF Native yang Ringan, Cepat, dan 100% Offline</strong></p>
  <p>
    Aplikasi desktop PDF serba ada dengan 24 alat pengolahan dokumen — ditulis murni dengan <strong>Rust</strong>, tanpa Electron, tanpa JVM, tanpa Docker, tanpa LibreOffice/Ghostscript, dan tanpa layanan cloud.
  </p>

  <p>
    <a href="https://github.com/Kurooo23/RustPDF/releases/latest">
      <img src="https://img.shields.io/github/v/release/Kurooo23/RustPDF?label=version&color=red" alt="Latest Version" />
    </a>
    <a href="https://github.com/Kurooo23/RustPDF/commits/main">
      <img src="https://img.shields.io/github/last-commit/Kurooo23/RustPDF?label=last%20commit&color=informational" alt="Last Commit" />
    </a>
    <img src="https://img.shields.io/badge/language-Rust_2021-orange" alt="Rust 2021" />
    <img src="https://img.shields.io/badge/platform-Windows_%7C_macOS_%7C_Linux-blue" alt="Windows | macOS | Linux" />
    <img src="https://img.shields.io/badge/offline-100%25-brightgreen" alt="100% Offline" />
    <img src="https://img.shields.io/badge/license-MIT-lightgrey" alt="License MIT" />
  </p>

  <p>
    <a href="https://github.com/Kurooo23/RustPDF/releases/latest">
      <img src="https://img.shields.io/badge/Download-Windows_%7C_macOS_%7C_Linux-e11e26?style=for-the-badge" alt="Download RustPDF" />
    </a>
    <a href="installer/output/RustPDF-Setup-0.2.0.exe">
      <img src="https://img.shields.io/badge/Local_Backup_Setup-v0.2.0_(~6.8_MB)-0078D4?style=for-the-badge&logo=windows" alt="Download RustPDF Setup Windows (v0.2.0 backup)" />
    </a>
  </p>
</div>

---

## Mengapa RustPDF?

Banyak aplikasi PDF modern membutuhkan ratusan megabyte ruang disk, memakan ratusan MB RAM hanya saat idle, atau mengharuskan upload dokumen pribadi ke server pihak ketiga.

**RustPDF** dibangun sebagai aplikasi desktop native berbasis GPU (`eframe`/`egui`) yang menggabungkan:
- **Rendering PDF fidelitas tinggi** melalui `pdfium.dll` lokal
- **Manipulasi struktur PDF & enkripsi murni Rust** melalui `lopdf`
- **Pencetakan & OCR bawaan OS** (Windows: `PrintDlgW`/GDI & `Windows.Media.Ocr`; macOS: PDFKit & Vision OCR) secara lokal tanpa API eksternal

| Aspek | RustPDF |
|---|---|
| **Ukuran Binary Release (`rustpdf.exe`)** | ~5.7 MB (single executable, LTO + strip) |
| **Ukuran Paket Portable (+ `pdfium.dll`)** | ~13.2 MB |
| **Ukuran Installer Windows (`v0.2.0`)** | ~6.8 MB (`RustPDF-Setup-0.2.0.exe`) |
| **Proses Latar Belakang (Background Service)** | 0 (tidak ada updater/telemetry/daemon) |
| **Ketergantungan Cloud / Internet** | Tidak ada (100% lokal & offline) |
| **Ketergantungan Eksternal (JVM/Docker/Ghostscript)** | Tidak ada |

---

## Daftar Fitur Lengkap

### 1. Pembaca & Navigasi Dokumen (PDF Viewer)
- **Antarmuka Native Berbasis GPU**: Ringan dan responsif dengan tema gelap (Dark Mode).
- **Mode Tampilan Fleksibel**: Mendukung *Single Page*, *Continuous Scroll*, *Page Organizer Grid*, dan *Tool Suite*.
- **Zoom & Navigasi Halus**: `Ctrl + Scroll`, `Ctrl + +/-/0`, *Fit Width*, *Fit Page*, dan loncat ke halaman tertentu (`Ctrl+G`).
- **Sidebar Thumbnail & Bookmarks**: Pratinjau halaman mini (dengan aksi cepat putar/hapus) serta daftar isi (*outline/bookmarks*) interaktif.
- **Mode Baca Gelap (*Dark Reading Mode*)**: Membalik luminansi halaman agar nyaman dibaca di lingkungan redup.
- **Seleksi Teks Presisi Karakter**: Drag untuk memilih per karakter, klik ganda untuk kata, atau per baris, lalu salin (`Ctrl+C`).
- **Pencarian Teks Penuh**: Cari teks di seluruh halaman dokumen dengan navigasi hasil (`Ctrl+F`, `F3`, `Shift+F3`) dan sorotan visual.
- **Tautan Interaktif (Hyperlinks)**: Mendukung klik tautan eksternal (URL) dan tautan internal antar halaman.
- **OCR Offline untuk PDF Hasil Scan (Windows & macOS)**: Mengenali teks dari halaman berbasis gambar secara lokal menggunakan `Windows.Media.Ocr` (Windows, via `ocr_engine.ps1` yang disematkan) dan Apple Vision (macOS, via JXA).
- **Cetak Native (`Ctrl+P`, Windows & macOS)**: Membuka dialog cetak standar OS (`PrintDlgW` + GDI di Windows, `PDFKit`/`AppKit` di macOS).
- **Command Palette (`Ctrl+K`)**: Cari dan jalankan perintah viewer maupun seluruh 24 alat Tool Suite secara instan dari keyboard.
- **Drag-and-Drop & Riwayat File**: Seret file PDF langsung ke jendela aplikasi, buka dari argumen CLI, dan akses cepat hingga 12 file terakhir.
- **Properti Dokumen**: Menampilkan metadata (*Title*, *Author*, *Subject*, *Creator*, *Producer*), jumlah halaman, dan ukuran file.

### 2. Editor & Anotasi In-Place
Semua perubahan disimpan langsung ke dalam struktur PDF saat menekan `Ctrl+S` (Save) atau `Ctrl+Shift+S` (Save As) dengan penulisan atomik dan peringatan perubahan belum disimpan (*unsaved changes guard*):
- **Highlight**: Stabilo bebas (*freehand*) maupun blok highlight otomatis dari seleksi teks.
- **Pen / Pensil**: Coretan tangan bebas atau tanda tangan sederhana.
- **Text Note**: Tambah catatan teks pada posisi halaman tertentu.
- **Eraser**: Hapus anotasi yang belum disimpan.
- **Redaksi Permanen (*Redact*)**: Menandai area sensitif; saat disimpan, kotak hitam dibakar ke halaman dan stream teks di bawahnya dihancurkan sehingga tidak dapat disalin atau diekstrak lagi.
- **Undo / Redo**: Riwayat pembatalan perubahan (`Ctrl+Z`, `Ctrl+Y` / `Ctrl+Shift+Z`).
- **Organisasi Halaman In-Place**: Putar halaman, ubah urutan, atau hapus halaman langsung di dalam dokumen yang sedang terbuka.
- **Proteksi & Watermark dari Editor**: Enkripsi dokumen dengan kata sandi serta tambah watermark teks langsung dengan tetap menjaga referensi `/Resources` dan font dokumen.

### 3. Tool Suite (24 Alat Pengolahan PDF)

Dilengkapi kotak pencarian alat dan filter kategori langsung di dalam aplikasi:

#### Halaman & Layout (9 Alat)
| Alat | Fungsi |
|---|---|
| **Gabung PDF (Merge)** | Satukan banyak file PDF menjadi satu dokumen sesuai urutan pilihan. |
| **Split & Ekstrak Halaman** | Ambil halaman tertentu dengan ekspresi fleksibel (`1-3, 5, 8-end`, `odd`, `even`, `reverse`). |
| **Pecah Tiap N Halaman** | Pecah satu PDF panjang menjadi banyak file terpisah setiap N halaman ke folder output. |
| **Hapus & Balik Halaman** | Hapus halaman tertentu, deteksi & buang halaman kosong otomatis, balik urutan halaman (N ke 1), atau sisipkan halaman kosong (A4/Letter/Legal/A5/A3). |
| **Nomor Halaman & Header** | Tambah nomor halaman (`{n} / {total}` di 6 posisi) serta teks Header & Footer. |
| **Crop Margin Halaman** | Potong margin putih (atas, bawah, kiri, kanan) dalam milimeter untuk semua atau sebagian halaman. |
| **Standarisasi Ukuran Kertas** | Seragamkan ukuran halaman ke A4, Letter, Legal, A5, atau A3 dengan rasio aspek terjaga. |
| **Multi-Halaman (2-in-1 / 4-in-1)** | Susun 2 atau 4 halaman dalam satu lembar A4 untuk hemat kertas saat cetak handout/slide. |
| **Overlay / Kop Surat PDF** | Tempelkan halaman 1 dari PDF template (kop surat, bingkai, stempel vektor) ke seluruh halaman target. |

#### Konversi & Ekstrak (6 Alat)
| Alat | Fungsi |
|---|---|
| **Gambar ke PDF** | Gabungkan satu atau banyak gambar (JPG/PNG) menjadi satu file PDF. |
| **PDF ke Hitam Putih** | Konversi seluruh halaman berwarna menjadi *Grayscale* untuk hemat tinta cetak. |
| **PDF ke Markdown / HTML** | Ekstrak teks PDF per halaman ke file Markdown (`.md`) atau HTML (`.html`) mandiri. |
| **Markdown / Teks ke PDF** | Ubah catatan Markdown (`# heading`, bullet list) atau teks biasa langsung menjadi PDF A4. |
| **Ekstrak Gambar dari PDF** | Ambil aset gambar tertanam (JPEG/PNG) dari dalam struktur PDF ke folder pilihan. |
| **Bandingkan 2 PDF (Diff)** | Bandingkan dua revisi dokumen PDF per halaman untuk melihat baris yang ditambah/dihapus. |

#### Keamanan & Privasi (4 Alat)
| Alat | Fungsi |
|---|---|
| **Sanitize PDF (Privasi)** | Hapus JavaScript tertanam, `OpenAction`, tautan eksternal, lampiran tersembunyi, dan metadata. |
| **Unlock & Flatten PDF** | Hapus proteksi kata sandi pada PDF milik Anda, atau ratakan (*flatten*) form & anotasi agar statis. |
| **Editor Metadata PDF** | Ubah `Title`, `Author`, `Subject`, `Keywords` atau bersihkan seluruh metadata `/Info` dan XMP. |
| **Auto-Redact Kata Kunci** | Cari otomatis kata kunci sensitif (mis. NIK, email, rahasia) di semua halaman lalu lakukan redaksi permanen. |

#### Optimasi, Perbaikan & Audit (4 Alat)
| Alat | Fungsi |
|---|---|
| **Kompres PDF (3 Level)** | **Level 1 Lossless** (teks tetap tajam), **Level 2 Seimbang** (JPEG 75%), **Level 3 Maksimal** (JPEG 52% untuk scan besar). |
| **Perbaiki PDF Rusak** | Bersihkan objek tidak terpakai/rusak dan bangun ulang tabel XRef ke PDF 1.7 (dengan fallback rekonstruksi via PDFium). |
| **Inspeksi Font, Lampiran & PDF/A** | Cek versi PDF, inventaris font (tertanam/tidak), layer (OCG), field formulir, daftar & ekstrak file lampiran tertanam, checklist kesiapan arsip PDF/A-2b, dan ekspor laporan HTML. |
| **Cek Aksesibilitas (A11y)** | Audit aturan aksesibilitas (izin teks, Title, bahasa `/Lang`, Tagged PDF, bookmark, halaman gambar-saja, tab order `/Tabs /S`, tooltip form), ekspor laporan HTML, dan perbaikan aman otomatis. |

#### Pipeline Otomatis (1 Alat)
| Alat | Fungsi |
|---|---|
| **Pipeline Otomatis (Batch)** | Rangkai beberapa langkah berurutan dan jalankan ke 1 atau banyak file PDF sekaligus. |

Langkah yang dapat dirangkai dalam Pipeline: *Sanitize*, *Hapus Halaman Kosong*, *Balik Urutan*, *Putar Semua Halaman*, *Standarisasi Ukuran*, *Nomor Halaman*, *Watermark*, *Header/Footer*, *Kompres*, *Grayscale*, *Flatten*, dan *Enkripsi Password*.

Preset bawaan yang tersedia:
- **Kirim Aman / Publikasi**: Sanitize -> Hapus Halaman Kosong -> Kompres Lossless
- **Siap Cetak & Arsip A4**: Hapus Halaman Kosong -> Standarisasi A4 -> Nomor Halaman -> Kompres Lossless
- **Watermark & Proteksi**: Sanitize -> Tambah Watermark -> Kompres Lossless -> *(opsional)* Enkripsi Password

---

## Pintasan Keyboard

| Pintasan | Aksi |
|---|---|
| `Ctrl + O` | Buka dokumen PDF |
| `Ctrl + S` | Simpan perubahan (*Save*) |
| `Ctrl + Shift + S` | Simpan sebagai (*Save As*) |
| `Ctrl + P` | Cetak dokumen (dialog print Windows) |
| `Ctrl + F` | Buka/tutup panel pencarian teks |
| `F3` / `Shift + F3` | Hasil pencarian berikutnya / sebelumnya |
| `Ctrl + K` | Buka Command Palette (cari perintah & alat cepat) |
| `Ctrl + G` | Loncat ke nomor halaman tertentu |
| `Ctrl + Z` | Undo |
| `Ctrl + Y` / `Ctrl + Shift + Z` | Redo |
| `Ctrl + C` | Salin teks yang dipilih |
| `Ctrl + +` / `Ctrl + =` | Perbesar (*Zoom In*) |
| `Ctrl + -` | Perkecil (*Zoom Out*) |
| `Ctrl + 0` | Reset zoom ke 100% |
| `Ctrl + Scroll` | Zoom halus menggunakan scroll mouse |
| `PageUp` / `PageDown` | Halaman sebelumnya / berikutnya |
| `Home` / `End` | Loncat ke halaman pertama / terakhir |
| `Esc` | Tutup pencarian / batalkan mode aktif |

---

## Instalasi & Cara Menggunakan

### Download Cepat (Semua OS)
Semua paket rilis tersedia di halaman **[GitHub Releases](https://github.com/Kurooo23/RustPDF/releases/latest)**:

| Sistem Operasi | File Unduhan | Cara Pasang |
|---|---|---|
| **Windows x64** | `RustPDF-Setup-<versi>-windows-x64.exe` *(rilis terbaru di GitHub Releases; salinan lokal [`RustPDF-Setup-0.2.0.exe`](installer/output/RustPDF-Setup-0.2.0.exe) masih v0.2.0)* | Klik dua kali, ikuti wizard instalasi |
| **Windows x64 (Portable)** | `RustPDF-<versi>-windows-x64-portable.zip` | Ekstrak lalu jalankan `rustpdf.exe` |
| **macOS (Apple Silicon / M1–M4)** | `RustPDF-<versi>-macos-arm64.dmg` (atau `.tar.gz`) | Buka `.dmg`, seret `RustPDF.app` ke folder *Applications* |
| **macOS (Intel x64)** | `RustPDF-<versi>-macos-x64.dmg` (atau `.tar.gz`) | Buka `.dmg`, seret `RustPDF.app` ke folder *Applications* |
| **Linux (Ubuntu / Debian / Mint)** | `rustpdf_<versi>_amd64.deb` | Klik dua kali atau jalankan `sudo apt install ./rustpdf_<versi>_amd64.deb` |
| **Linux (Distro Lain / Portable)** | `RustPDF-<versi>-linux-x64.tar.gz` | Ekstrak lalu jalankan `./install.sh` |

### Prasyarat Runtime
- **`pdfium.dll` / `libpdfium.dylib` / `libpdfium.so`**: Sudah disertakan otomatis di dalam setiap installer dan paket portable. Jika build manual dari source, letakkan library PDFium di folder yang sama dengan executable agar fitur rendering fidelitas tinggi, bookmark, seleksi teks, pencarian, cetak, OCR, grayscale, N-up, kompresi raster, dan fallback perbaikan PDF berfungsi penuh.

### Catatan Keamanan Pertama Kali Buka
- **Windows SmartScreen**: Karena installer belum menggunakan sertifikat *code-signing* komersial, jika muncul peringatan *"Windows protected your PC"*, klik **More info** -> **Run anyway**.
- **macOS Gatekeeper**: Jika muncul peringatan aplikasi dari developer belum terverifikasi, klik kanan `RustPDF.app` -> **Open** (atau izinkan lewat *System Settings -> Privacy & Security -> Open Anyway*).

### Verifikasi Integritas File (Opsional)
Pada Windows PowerShell untuk installer `v0.2.0`:
```powershell
Get-FileHash .\RustPDF-Setup-0.2.0.exe -Algorithm SHA256
# Expected: B4BFDA6AB695F9DE67DAB625CD7AE1D16B9872E6A5709CE27D4802C78E30C558
```
Setiap rilis di GitHub Releases juga menyertakan file `SHA256SUMS.txt`.

### Menjalankan via Command Line
```powershell
rustpdf.exe "C:\path\ke\dokumen.pdf"
```
(Di macOS/Linux: `rustpdf /path/ke/dokumen.pdf`)

---

## Build dari Source

### 1. Pasang Rust Toolchain
Unduh dan pasang Rust dari [https://rustup.rs](https://rustup.rs) (Windows 64-bit).

> Khusus di Windows jika ingin menyimpan toolchain di drive `D:` agar drive `C:` tetap lega, tersedia skrip bantu [`install_rust.bat`](install_rust.bat) dan [`build_and_run.bat`](build_and_run.bat).

### 2. Clone & Jalankan Mode Pengembangan
```bash
git clone https://github.com/Kurooo23/RustPDF.git
cd RustPDF
cargo run
```

### 3. Build Release (Optimal & Ringan)
Profil `release` di `Cargo.toml` sudah mengaktifkan `opt-level = 3`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, dan `strip = true`:
```bash
cargo build --release
```
Hasil kompilasi tersedia di:
```text
target/release/rustpdf.exe
```
Pastikan `pdfium.dll` disalin ke folder yang sama dengan `rustpdf.exe` saat menjalankan atau mendistribusikan aplikasi.

### 4. Menjalankan Pengujian Otomatis
```bash
cargo test
```

### 5. Membangun Installer Windows (Opsional)
1. Salin `target/release/rustpdf.exe` dan `pdfium.dll` ke folder `dist/`.
2. Buka [`installer/RustPDF.iss`](installer/RustPDF.iss) menggunakan **Inno Setup 6**.
3. Sesuaikan `#define MyAppVersion` agar cocok dengan `Cargo.toml`, lalu klik **Compile**.
4. File installer akan dihasilkan di `installer/output/`.

---

## Struktur Proyek

```text
RustPDF/
├── Cargo.toml                  # Metadata proyek, dependensi, & profil build release
├── build.rs                    # Menyematkan ikon aplikasi ke binary Windows (winres)
├── ocr_engine.ps1              # Skrip OCR offline via Windows.Media.Ocr (disematkan saat compile)
├── pdfium.dll                  # Runtime engine rendering PDFium (Windows x64)
├── build_and_run.bat           # Skrip bantu build & jalankan cepat (Windows)
├── install_rust.bat            # Skrip bantu instalasi Rust ke drive D: (Windows)
├── make_icon.py                # Skrip pembuat assets/app_icon.png & .ico (Pillow)
├── assets/
│   ├── app_icon.png            # Ikon aplikasi (PNG)
│   └── app_icon.ico            # Ikon aplikasi multi-ukuran (Windows ICO)
├── src/
│   ├── main.rs                 # Entry point, window config, ikon, & argumen CLI PDF
│   ├── app.rs                  # UI utama (Viewer, Sidebar, Toolbar, Modal, Shortcut, OCR)
│   ├── models.rs               # Struct konfigurasi, anotasi, metadata, outline, & state modal
│   ├── pdf_engine.rs           # Loader dokumen PDF (lopdf + PDFium), metadata, & outline
│   ├── audit.rs                # Inspeksi struktur/font/lampiran, audit PDF/A-2b & aksesibilitas, laporan HTML
│   ├── editor.rs               # Simpan in-place (anotasi, redaksi permanen, rotasi, urutan)
│   ├── selection.rs            # Logika seleksi teks presisi karakter, kata, & baris
│   ├── security.rs             # Enkripsi PDF Standard Security Handler (RC4-128, ISO 32000-1)
│   ├── printing.rs             # Cetak native Windows melalui dialog PrintDlgW + GDI
│   ├── toolkit.rs              # Utilitas inti (merge, rotate, extract, watermark, images, dsb.)
│   ├── stirling_tools.rs       # Engine 24 alat pengolahan PDF (murni Rust + PDFium)
│   ├── stirling_ui.rs          # Antarmuka katalog, pencarian, dan form Tool Suite
│   └── pipeline.rs             # Engine workflow batch berantai & preset otomatis
├── installer/
│   ├── RustPDF.iss             # Skrip installer Windows (Inno Setup 6, v0.2.3)
│   └── output/
│       └── RustPDF-Setup-0.2.0.exe # Installer Windows siap pakai (~6.8 MB)
├── dist/
│   ├── rustpdf.exe             # Binary release siap pakai (Windows x64)
│   ├── pdfium.dll              # Library PDFium pendamping
│   ├── ocr_engine.ps1          # Salinan skrip OCR
│   └── register_as_default.bat # Registrasi Open With / Default Apps Windows
└── replica/
    ├── recon.md                # Analisis & pemetaan fitur referensi
    ├── architecture.md         # Rancangan arsitektur teknis
    ├── features.csv            # Matriks paritas fitur
    ├── parity.md               # Laporan perbandingan fitur & perbaikan
    └── build-log.md            # Catatan riwayat pengembangan
```

---

## Teknologi yang Digunakan

| Crate / Komponen | Versi | Peran |
|---|---|---|
| `eframe` / `egui` | `0.27` | Antarmuka GUI desktop native berbasis GPU (immediate-mode) |
| `lopdf` | `0.33` | Parsing, manipulasi struktur, pembuatan, dan penulisan PDF |
| `pdfium-render` | `0.9` | Binding ke engine rendering PDFium (`pdfium.dll`) |
| `image` | `0.25` | Encoding/decoding gambar PNG & JPEG |
| `md-5` | `0.10` | Derivasi kunci enkripsi PDF (Standard Security Handler) |
| `rfd` | `0.14` | Dialog file & folder native OS |
| `directories` | `5.0` | Lokasi konfigurasi persisten aplikasi (`config.json`) |
| `serde` / `serde_json` | `1.0` | Serialisasi konfigurasi, riwayat file, & pipeline |
| `flate2` | `1.0` | Kompresi stream PDF |
| `rayon` | `1.10` | Pemrosesan paralel |
| `chrono` / `uuid` | `0.4` / `1.8` | Timestamp dan penamaan direktori kerja sementara yang unik |
| `windows-sys` | `0.48` | Integrasi cetak native Windows (`PrintDlgW` + GDI) |
| `winres` | `0.1` | Menyematkan ikon aplikasi ke executable Windows |

Lokasi file konfigurasi persisten (Windows):
```text
%APPDATA%\RustPDF\RustPDF\config\config.json
```

---

## Catatan & Batasan Saat Ini

- **Enkripsi RC4-128**: Fitur *Protect PDF* menggunakan *Standard Security Handler* V=2 / R=3 **RC4 128-bit** (ISO 32000-1 §7.6.3, kompatibel dengan pembaca PDF modern seperti Chrome, Edge, Foxit, dan PDFium) lengkap dengan izin *Print*, *Modify*, *Copy*, dan *Annotate*. Belum menggunakan AES-256.
- **Fitur Spesifik OS**: Pencetakan native dan OCR lokal didukung di Windows (`PrintDlgW`/GDI & `Windows.Media.Ocr`) serta macOS (PDFKit & Apple Vision). Skrip `register_as_default.bat` khusus untuk Windows; di Linux fitur cetak langsung & OCR belum tersedia.
- **Ketergantungan `pdfium.dll`**: Tanpa `pdfium.dll` di sebelah executable, operasi berbasis `lopdf` tetap berjalan, tetapi rendering halaman dan beberapa fitur konversi/optimasi tidak tersedia.
- **Catatan Upload GitHub**: Sebelum mempublikasikan repository, pastikan folder `target/` tidak ikut ter-commit (gunakan `.gitignore`). File `installer/output/RustPDF-Setup-0.2.0.exe` (~6.8 MB) sudah disiapkan agar dapat langsung diunduh dari GitHub (atau bisa dipindahkan ke **GitHub Releases** jika ingin ukuran git repository tetap kecil).

---

## Kontribusi

Kontribusi, laporan bug, dan saran fitur sangat terbuka:
1. Fork repository ini.
2. Buat branch fitur baru (`git checkout -b fitur/nama-fitur`).
3. Commit perubahan Anda dengan pesan yang jelas.
4. Pastikan `cargo test` berjalan lancar, lalu ajukan Pull Request.

---

## Lisensi

Proyek ini dirilis di bawah lisensi **MIT**.

Komponen pihak ketiga `pdfium.dll` merupakan bagian dari proyek [PDFium](https://pdfium.googlesource.com/pdfium/) dan tunduk pada lisensinya masing-masing.
