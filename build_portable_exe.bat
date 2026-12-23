@echo off
setlocal
cd /d "%~dp0"
echo ======================================================================
echo  MolForge Portable Build Script (PyInstaller)
echo ======================================================================
if not defined BUILD_TMP set "BUILD_TMP=%~dp0_build_tmp\pyinstaller"
if not exist "%BUILD_TMP%" mkdir "%BUILD_TMP%"
set "TEMP=%BUILD_TMP%"
set "TMP=%BUILD_TMP%"
if not defined PY_EXE set "PY_EXE=python"
echo [*] Using %PY_EXE% for PyInstaller build...
"%PY_EXE%" -m PyInstaller --noconfirm --clean --workpath "%BUILD_TMP%\work" --distpath "%~dp0dist" "%~dp0molforge_standalone.spec"
if %ERRORLEVEL% equ 0 (
    echo [OK] Build complete: %~dp0dist\MolForge\MolForge.exe
) else (
    echo [ERROR] PyInstaller build failed with code: %ERRORLEVEL%
)
exit /b %ERRORLEVEL%
