@echo off
setlocal DisableDelayedExpansion
title OffNet Vault
echo Keep this window minimized while the local service is running.
echo Vault checks the running program and profile before reopening.
if not exist "%~dp0OffNet Vault.exe" goto missing
"%~dp0OffNet Vault.exe" --browser
if errorlevel 4 goto stopped
if errorlevel 3 goto busy
if errorlevel 2 goto mismatch
if errorlevel 1 goto stopped
if errorlevel 0 exit /b 0
:busy
echo Port 8747 is busy. Vault could not confirm the running program and profile.
echo No browser opened. Switch to your Vault window or check which program is using the port.
pause
exit /b 1
:stopped
echo Check whether Vault is already open or its drive is disconnected.
pause
exit /b 1
:mismatch
echo OffNetVault.exe or a reader file is missing, unavailable, or does not match this release.
goto failed
:missing
echo OffNet Vault.exe is missing. Keep the launcher with this release.
:failed
echo Keep your library and settings. Restore matching program files before retrying.
pause
exit /b 1
