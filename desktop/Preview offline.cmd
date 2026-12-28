@echo off
setlocal DisableDelayedExpansion
title Offline Vault - offline preview
echo Preview mode keeps archive downloads and internet requests disabled.
echo After startup, open http://127.0.0.1:8748/ yourself in any browser.
echo Press Ctrl+C here to stop the preview.
if not exist "%~dp0Offline Vault.exe" goto missing
"%~dp0Offline Vault.exe" --browser-preview
if errorlevel 3 goto stopped
if errorlevel 2 goto mismatch
if errorlevel 1 goto stopped
if errorlevel 0 exit /b 0
:stopped
echo Check whether Vault is already open or its drive is disconnected.
pause
exit /b 1
:mismatch
echo OfflineVault.exe or a reader file is missing, unavailable, or does not match this release.
goto failed
:missing
echo Offline Vault.exe is missing. Keep the launcher with this release.
:failed
echo Keep your library and settings. Restore matching program files before retrying.
pause
exit /b 1
