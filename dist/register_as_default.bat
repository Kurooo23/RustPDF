@echo off
title Daftarkan RustPDF Sebagai Default PDF Reader
echo =======================================================
echo  Mendaftarkan RustPDF ke Windows System Registry
echo =======================================================
echo.

set "APP_DIR=%~dp0"
set "EXE_PATH=%APP_DIR%rustpdf.exe"

if not exist "%EXE_PATH%" (
    echo [ERROR] File rustpdf.exe tidak ditemukan di folder ini!
    pause
    exit /b 1
)

:: Escape backslashes for reg
set "ESC_PATH=%EXE_PATH:\=\\%"

echo Menambahkan registrasi ke Current User...

reg add "HKCU\Software\Classes\RustPDF.Document" /ve /d "PDF Document" /f >nul
reg add "HKCU\Software\Classes\RustPDF.Document" /v "FriendlyTypeName" /d "Dokumen PDF (RustPDF)" /f >nul
reg add "HKCU\Software\Classes\RustPDF.Document\DefaultIcon" /ve /d "\"%ESC_PATH%\",0" /f >nul
reg add "HKCU\Software\Classes\RustPDF.Document\shell\open\command" /ve /d "\"%ESC_PATH%\" \"%%1\"" /f >nul

reg add "HKCU\Software\Classes\.pdf\OpenWithProgids" /v "RustPDF.Document" /t REG_SZ /d "" /f >nul

reg add "HKCU\Software\Classes\Applications\rustpdf.exe" /v "FriendlyAppName" /d "RustPDF" /f >nul
reg add "HKCU\Software\Classes\Applications\rustpdf.exe\DefaultIcon" /ve /d "\"%ESC_PATH%\",0" /f >nul
reg add "HKCU\Software\Classes\Applications\rustpdf.exe\SupportedTypes" /v ".pdf" /t REG_SZ /d "" /f >nul
reg add "HKCU\Software\Classes\Applications\rustpdf.exe\shell\open\command" /ve /d "\"%ESC_PATH%\" \"%%1\"" /f >nul

reg add "HKCU\Software\RustPDF\Capabilities" /v "ApplicationDescription" /d "Ultra-Lightweight PDF Suite" /f >nul
reg add "HKCU\Software\RustPDF\Capabilities" /v "ApplicationName" /d "RustPDF" /f >nul
reg add "HKCU\Software\RustPDF\Capabilities\FileAssociations" /v ".pdf" /d "RustPDF.Document" /f >nul
reg add "HKCU\Software\RegisteredApplications" /v "RustPDF" /d "Software\RustPDF\Capabilities" /f >nul

echo.
echo [SUKSES] RustPDF telah berhasil didaftarkan ke Windows!
echo.
echo Membuka Pengaturan Default Apps Windows...
start ms-settings:defaultapps
pause
