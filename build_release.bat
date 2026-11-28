@echo off
setlocal
echo ========================================================
echo   Compilando Rust Print Server em modo RELEASE...
echo ========================================================

cargo build --release
if %ERRORLEVEL% NEQ 0 (
    echo.
    echo [ERRO] Falha na compilacao do executavel.
    pause
    exit /b %ERRORLEVEL%
)

echo Copiando WebView2Loader.dll para target\release...
powershell -NoProfile -Command "Copy-Item 'target\release\build\webview2-com-sys\*\out\x64\WebView2Loader.dll' 'target\release\' -ErrorAction SilentlyContinue"

echo.
echo [SUCESSO] Executavel gerado em:
echo   target\release\rust-print-server.exe
echo.
pause
