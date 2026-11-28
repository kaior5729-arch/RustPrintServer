# Guia do Instalador MSI e Operação — Rust Print Server

Este documento descreve como gerar o instalador profissional `.msi` para Windows, como configurar o Ponto de Acesso Wi-Fi (Hotspot) e como utilizar o sistema a partir de smartphones e outros computadores.

---

## 1. Como Gerar o Instalador MSI

O projeto está totalmente configurado com o **WiX Toolset** e o **`cargo-wix`**.

### Pré-requisitos
1. **Compilador Rust estável:** <https://rustup.rs>
2. **WiX Toolset (v3.11 ou v4/v5):**
   - Via winget:
     ```powershell
     winget install --id WiXToolset.WiXToolset
     ```
   - Ou baixe o instalador oficial em: <https://github.com/wixtoolset/wix3/releases>
   - Adicione o diretório `bin` do WiX ao `PATH` do sistema (geralmente `C:\Program Files (x86)\WiX Toolset v3.11\bin`).
3. **`cargo-wix` (opcional, facilita a automação):**
   ```bash
   cargo install cargo-wix
   ```

### Gerando o Instalador

#### Método Automático (Script Batch):
Dê um duplo clique no arquivo:
```cmd
build_msi.bat
```

#### Método Manual via `cargo-wix`:
```bash
cargo build --release
cargo wix
```
O arquivo `.msi` será gerado em:
```text
target\wix\rust-print-server-0.1.0.msi
```

#### Método Manual Direto via WiX Toolset (`candle` e `light`):
```cmd
cargo build --release
if not exist target\wix mkdir target\wix
candle.exe -nologo -ext WixUIExtension -ext WixUtilExtension -out target\wix\main.wixobj wix\main.wxs
light.exe -nologo -ext WixUIExtension -ext WixUtilExtension -out target\wix\RustPrintServer-0.1.0.msi target\wix\main.wixobj
```

---

## 2. O que o Instalador Faz

1. **Instala o executável principal** em `C:\Program Files\Rust Print Server\rust-print-server.exe`.
2. **Instala os arquivos do frontend web e assets** (interface desktop e interface para celulares).
3. **Cria atalhos profissionais com o ícone do projeto:**
   - No **Menu Iniciar** (com atalho para desinstalar).
   - Na **Área de Trabalho** (Desktop).
4. **Cria a estrutura de diretórios** em `C:\RustPrintServer\`:
   - `temp\` (arquivos temporários de upload com limpeza segura após impressão).
   - `config\` (arquivo `settings.json` com configurações persistentes).
   - `logs\` e `server.log` (histórico operacional).
5. **Preserva dados do usuário:** desinstalações e atualizações não apagam as configurações nem os logs por padrão.
6. **Oferece opção para iniciar o aplicativo** imediatamente ao finalizar a instalação.

---

## 3. Configuração do Ponto de Acesso Wi-Fi (Hotspot)

O aplicativo integra-se com a API nativa **Windows Runtime (WinRT)** `Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager`.

### Funcionamento:
- Ao abrir o aplicativo, ele diagnostica os adaptadores de rede do computador.
- Se houver adaptador Wi-Fi compatível com Hotspot (como Intel Wi-Fi Direct ou padrão 802.11), o estado é exibido no painel.
- Você pode definir o **Nome da Rede (SSID)** e a **Senha** na aba **Rede Wi-Fi** ou em **Configurações**.
- Ao clicar em **Iniciar Hotspot**, o Windows ativa a rede local e atribui a interface `192.168.137.1`.
- Caso o Windows exija privilégios elevados para alterar o estado do adaptador, o aplicativo solicita a confirmação do UAC de forma segura e transparente.
- Caso o computador não tenha Wi-Fi ou o driver não suporte modo AP, o aplicativo permanece 100% funcional na rede Wi-Fi ou Ethernet existente, exibindo o IP da rede local.

---

## 4. Como Acessar pelo Celular (Sem Instalar Nada)

1. **Conexão à Rede:**
   - O usuário conecta o smartphone à rede Wi-Fi disponibilizada pelo computador (ou à mesma rede local).
   - O administrador pode exibir o **QR Code da Rede Wi-Fi** no aplicativo para que os celulares conectem sem digitar a senha.
2. **Abertura do Painel:**
   - O celular aponta a câmera para o **QR Code de Acesso ao Sistema** exibido na tela principal do computador.
   - O navegador do celular abre diretamente o endereço (exemplo: `http://192.168.137.1:8080`).
3. **Impressão:**
   - O usuário toca em **Escolher arquivo** e seleciona um PDF, imagem (PNG, JPG, BMP) ou documento de texto (TXT).
   - Toca no botão **Imprimir**.
   - O trabalho entra na fila, é enviado ao spooler do computador e impresso na impressora física selecionada (ou processado em modo MOCK se configurado para testes).
