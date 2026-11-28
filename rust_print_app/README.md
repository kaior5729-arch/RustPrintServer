# Rust Print App — Aplicativo Mobile Flutter / Dart

Aplicativo cliente para celulares Android e iOS conectarem ao **Rust Print Server**.

## 📱 Funcionalidades
- Conexão automática ao Wi-Fi e servidor de impressão (`http://192.168.137.1:8080`).
- Monitoramento em tempo real do estado da impressora (`ONLINE` / `OFFLINE` / `UNKNOWN`).
- Seleção de arquivos (PDF e imagens JPG/PNG).
- Envio instantâneo com multipart HTTP (`/api/imprimir`).
- Acompanhamento da fila de trabalhos em tempo real.
- Ícone oficial do aplicativo já configurado (`assets/icon.png` e `ic_launcher`).

---

## 🚀 Como Compilar o APK para Enviar pelo WhatsApp

### Opção 1: Compilar pelo Terminal (se tiver o Flutter instalado no PC)
Abra o terminal nesta pasta (`rust_print_app`) e execute:
```bash
flutter pub get
flutter build apk --release
```
O arquivo APK pronto para envio estará localizado em:
`build\app\outputs\flutter-apk\app-release.apk`

---

### Opção 2: Compilar Grátis na Nuvem (sem instalar nada no computador)
1. Crie um repositório no GitHub ou suba a pasta `rust_print_app`.
2. Você pode rodar o build no **Codemagic**, **GitHub Actions** ou no **FlutLab.io**.
3. Baixe o `.apk` gerado e compartilhe diretamente no WhatsApp!
