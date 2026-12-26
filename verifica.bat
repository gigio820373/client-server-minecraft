@echo off
setlocal
cd /d "%~dp0"
set "LOG=%~dp0verifica.log"
set "PATH=%PATH%;%USERPROFILE%\.cargo\bin"
echo Verifica di Cairn - %DATE% %TIME% > "%LOG%"

call :passo "Strumenti: cargo" cargo --version || goto :errore
call :passo "Strumenti: node" node --version || goto :errore
pushd apps\desktop
call :passo "Dipendenze dell'interfaccia" npm ci || goto :errore
call :passo "Interfaccia" npm run build || goto :errore
popd
call :passo "Compilazione" cargo build --workspace || goto :errore
call :passo "Test" cargo test --workspace --no-fail-fast || goto :errore
pushd apps\desktop
call :passo "App desktop" npm run tauri build -- --debug --no-bundle || goto :errore
popd

echo ESITO: OK >> "%LOG%"
echo.
echo Tutto a posto. Torna nella chat e scrivi "fatto".
pause
exit /b 0

:errore
echo ESITO: ERRORE >> "%LOG%"
echo.
echo Qualcosa non ha funzionato. Torna nella chat e scrivi "fatto": leggo io il registro.
pause
exit /b 1

:passo
echo.
echo === %~1 ... (puo' richiedere diversi minuti)
echo. >> "%LOG%"
echo === %~1 >> "%LOG%"
shift
set "CMD="
:argomenti
if "%~1"=="" goto :esegui
set "CMD=%CMD% %1"
shift
goto :argomenti
:esegui
call %CMD% >> "%LOG%" 2>&1
if errorlevel 1 (
  echo     FALLITO
  exit /b 1
)
echo     ok
exit /b 0
