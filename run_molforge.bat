@echo off
setlocal
cd /d "%~dp0MolForge"
call run_molforge.bat %*
exit /b %ERRORLEVEL%
