# Pacote Oficial de Release — Rust Print Server v0.1.0

Esta pasta contém a distribuição oficial completa pronta para execução e distribuição.

---

## 💻 1. Executável Windows (Desktop)
- **`rust-print-server.exe`**: Executável oficial de produção compilado com otimizações (`opt-level = "s"`, `lto = true`, `strip = true`).
  - Recursos PE nativos embutidos com o ícone oficial (`icon.ico`).
  - Interface gráfica Edge WebView2 nativa integrada (`WebView2Loader.dll`).
  - Servidor HTTP assíncrono com suporte a Hotspot Wi-Fi e descoberta Mesh P2P.
- **`WebView2Loader.dll`**: DLL da Microsoft necessária ao lado do `.exe` para carregar a WebView2.
- **`web/`** e **`assets/`**: Arquivos de frontend e logotipos para renderização offline.

---

## 📦 2. Instalador MSI (`.msi`)
- **`build_msi.bat`**: Script para compilar o arquivo `.msi` via WiX Toolset.
- **`wix/main.wxs`**: Definição completa do instalador com ícones na área de trabalho e atalho no menu iniciar.
- **`INSTRUCOES_INSTALADOR.md`**: Guia passo a passo de como compilar e instalar o arquivo `.msi`.

---

## 📱 3. Aplicativo Mobile (Dart / Flutter)
- **`RustPrintApp_Flutter.zip`**: Código fonte oficial do app mobile pronto para compilar o `.apk` ou rodar no Android/iOS.
  - Ícone oficial integrado.
  - Tutorial de primeiro uso amigável.
  - Radar para descoberta automática do servidor na rede Wi-Fi.
  - Integração com o GitHub Actions para compilação automática na nuvem.
