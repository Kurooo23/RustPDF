@echo off
title Menjalankan RustPDF
echo ====================================================
echo  Membangun dan Menjalankan RustPDF (Adobe Clone)
echo ====================================================
cd /d "%~dp0"

:: Cek apakah cargo ada di D:\.cargo\bin
if exist "D:\.cargo\bin\cargo.exe" (
    set "PATH=D:\.cargo\bin;%PATH%"
    set "CARGO_HOME=D:\.cargo"
    set "RUSTUP_HOME=D:\.rustup"
)

where cargo >nul 2>nul
if %ERRORLEVEL% NEQ 0 (
    echo [INFO] Rust / Cargo belum terpasang.
    echo Menjalankan instalasi Rust otomatis ke Drive D...
    echo.
    call "%~dp0install_rust.bat"
    if exist "D:\.cargo\bin\cargo.exe" (
        set "PATH=D:\.cargo\bin;%PATH%"
    ) else (
        pause
        exit /b 1
    )
)

echo.
echo Menjalankan aplikasi dengan Cargo...
cargo run --release

pause
