@echo off
setlocal
echo ========================================================
echo   Gerador do Instalador MSI - Rust Print Server
echo ========================================================

echo 1. Compilando binario de producao (cargo build --release)...
cargo build --release
if %ERRORLEVEL% NEQ 0 (
    echo [ERRO] Falha na compilacao do binario.
    pause
    exit /b %ERRORLEVEL%
)

echo Copiando dependencias nativas (WebView2Loader.dll)...
powershell -NoProfile -Command "Copy-Item 'target\release\build\webview2-com-sys\*\out\x64\WebView2Loader.dll' 'target\release\' -ErrorAction SilentlyContinue"

echo.
echo 2. Verificando cargo-wix e WiX Toolset...
if exist target\wix_tools\candle.exe set "PATH=%CD%\target\wix_tools;%PATH%"
where cargo-wix >nul 2>&1
if %ERRORLEVEL% EQU 0 (
    echo Usando cargo-wix para empacotamento...
    cargo wix --nocapture
    if %ERRORLEVEL% EQU 0 (
        echo.
        echo [SUCESSO] Instalador MSI gerado na pasta target\wix\
        pause
        exit /b 0
    )
)

where candle.exe >nul 2>&1
if %ERRORLEVEL% EQU 0 (
    echo Usando candle e light do WiX Toolset diretamente...
    if not exist target\wix mkdir target\wix
    candle.exe -nologo -ext WixUIExtension -ext WixUtilExtension -out target\wix\main.wixobj wix\main.wxs
    if %ERRORLEVEL% NEQ 0 (
        echo [ERRO] Falha na compilacao com candle.exe.
        pause
        exit /b %ERRORLEVEL%
    )
    light.exe -nologo -sval -ext WixUIExtension -ext WixUtilExtension -out target\wix\RustPrintServer-0.1.0.msi target\wix\main.wixobj
    if %ERRORLEVEL% NEQ 0 (
        echo [ERRO] Falha na linkagem com light.exe.
        pause
        exit /b %ERRORLEVEL%
    )
    echo.
    echo [SUCESSO] Instalador MSI gerado em: target\wix\RustPrintServer-0.1.0.msi
    pause
    exit /b 0
)

echo.
echo [AVISO] Nem 'cargo-wix' nem 'candle.exe' foram encontrados no PATH deste sistema.
echo Para gerar o instalador .msi:
echo   1. Instale o WiX Toolset v3.11 ou superior:
echo      winget install .WiXToolset.WiXToolset ou baixe em https://wixtoolset.org
echo   2. Instale o cargo-wix:
echo      cargo install cargo-wix
echo   3. Execute este script novamente: build_msi.bat
echo.
echo Consulte o arquivo INSTRUCOES_INSTALADOR.md para mais detalhes.
pause
