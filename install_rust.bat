@echo off
title Pasang Rust ke Drive D (Hemat Drive C)
echo ================================================================
echo  Instalasi Rust & Cargo ke Drive D: (Tanpa Mengisi Drive C)
echo ================================================================
echo.

:: 1. Atur lokasi Rust ke Drive D agar Drive C tetap bersih
set "RUSTUP_HOME=D:\.rustup"
set "CARGO_HOME=D:\.cargo"

echo Menetapkan variabel lingkungan:
echo - RUSTUP_HOME = %RUSTUP_HOME%
echo - CARGO_HOME  = %CARGO_HOME%
echo.

setx RUSTUP_HOME "D:\.rustup" >nul
setx CARGO_HOME "D:\.cargo" >nul

:: Buat folder di Drive D
if not exist "D:\.cargo" mkdir "D:\.cargo"
if not exist "D:\.rustup" mkdir "D:\.rustup"

:: 2. Unduh rustup-init resmi
echo Mengunduh installer resmi rustup-init.exe...
curl.exe -sSfL "https://win.rustup.rs/x86_64" -o "D:\.cargo\rustup-init.exe"
if %ERRORLEVEL% NEQ 0 (
    echo [ERROR] Gagal mengunduh rustup-init.exe. Pastikan koneksi internet aktif.
    pause
    exit /b 1
)

:: 3. Jalankan instalasi tanpa interaksi
echo Memasang compiler Rust & Cargo ke Drive D (mohon tunggu sebentar)...
"D:\.cargo\rustup-init.exe" -y --default-toolchain stable

:: 4. Tambahkan D:\.cargo\bin ke PATH user jika belum ada
powershell -NoProfile -Command ^
    "$userPath = [Environment]::GetEnvironmentVariable('Path', 'User');" ^
    "if ($userPath -notlike '*D:\.cargo\bin*') {" ^
    "    [Environment]::SetEnvironmentVariable('Path', $userPath + ';D:\.cargo\bin', 'User');" ^
    "    Write-Host 'D:\.cargo\bin berhasil ditambahkan ke PATH User.';" ^
    "}"

:: Bersihkan file installer sementara
del "D:\.cargo\rustup-init.exe" >nul 2>nul

echo.
echo ================================================================
echo [SUKSES] Rust & Cargo berhasil dipasang di D:\.cargo dan D:\.rustup!
echo Drive C Anda tetap 100%% bersih tanpa termakan data compiler.
echo.
echo PENTING:
echo Tutup dan buka kembali jendela Command Prompt / Terminal Anda
echo agar PATH baru terbaca, lalu jalankan:
echo.
echo   cd E:\Projek\replica-pdf
echo   cargo run --release
echo ================================================================
echo.
pause
