@echo off
setlocal
cd /d "%~dp0"
set "LOG=%~dp0installer.log"
set "PATH=%PATH%;%USERPROFILE%\.cargo\bin"
set "TRIPLE=x86_64-pc-windows-msvc"
set "BIN=apps\desktop\src-tauri\binaries"
echo Installer di Cairn - %DATE% %TIME% > "%LOG%"
echo Chiudi Cairn prima di continuare (anche dall'icona vicino all'orologio).
pause

echo Compilo il motore...
cargo build --release -p cairn-daemon -p cairn-cli -p cairn-shim >> "%LOG%" 2>&1 || goto :errore
if not exist "%BIN%" mkdir "%BIN%"
for %%N in (cairnd cairn cairn-shim) do copy /y "target\release\%%N.exe" "%BIN%\%%N-%TRIPLE%.exe" >> "%LOG%" 2>&1 || goto :errore

pushd apps\desktop
echo Preparo l'interfaccia...
call npm ci >> "%LOG%" 2>&1 || goto :errore
echo Creo l'installer (la prima volta scarica gli strumenti necessari)...
call npm run tauri build -- --config src-tauri/installer.conf.json >> "%LOG%" 2>&1 || goto :errore
popd

echo ESITO: OK >> "%LOG%"
echo.
echo Fatto. L'installer e' nella cartella che si sta aprendo.
explorer "%~dp0target\release\bundle\nsis"
pause
exit /b 0

:errore
echo ESITO: ERRORE >> "%~dp0installer.log"
echo.
echo Qualcosa non ha funzionato. Torna nella chat: leggo io installer.log.
pause
exit /b 1
