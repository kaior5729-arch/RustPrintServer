# Rust Print Server

Servidor de impressão local em Rust. Celulares e outros computadores da **mesma rede Wi-Fi/Ethernet**
abrem uma página no navegador, escolhem um arquivo e imprimem na impressora do computador onde o
programa roda (spooler do Windows ou CUPS no Linux/Armbian).

- Não precisa de internet nem de instalar nada nos celulares.
- Não cria rede própria e não expõe nada à internet (por padrão só aceita IPs locais/privados).
- Tem modo **MOCK** (simulação) para testar sem impressora.

## Estrutura

```text
RustPrintServer/
├── Cargo.toml
├── README.md
├── src/   main.rs  cli.rs  server.rs  printer.rs  storage.rs
├── web/   index.html  style.css  app.js
└── assets/ logo.png  icon.png
```

Dados em tempo de execução (criados automaticamente):

| Sistema | Pasta |
|---|---|
| Windows | `C:\RustPrintServer\` (`temp\` + `server.log`) |
| Linux/Armbian | `/var/lib/rust-print-server/` (se não houver permissão, usa `~/.local/share/rust-print-server`) |

A pasta pode ser trocada com `--dir <pasta>` ou `RUST_PRINT_SERVER_DIR`.

## Compilar

Requer Rust estável (1.75 ou mais novo): <https://rustup.rs>

```bash
cargo build --release
```

O executável fica em `target/release/rust-print-server` (`.exe` no Windows). A interface web e as
imagens são **embutidas no executável**, então ele funciona mesmo copiado para outra pasta. Se existir
uma pasta `web/` ao lado do executável ou na pasta atual, ela tem prioridade (útil para editar a interface
sem recompilar).

## Executar

```bash
cargo run --release            # ou dê duplo clique no .exe
cargo run --release -- --port 9090 --mock
```

Ao abrir, o programa cria as pastas e o log, detecta o IP, consulta impressora e fila, sobe o servidor,
faz um teste HTTP local e mostra os endereços de acesso. Depois o terminal vira a CLI (`ajuda`).

Opções: `--port N`, `--mock`, `--real`, `--printer "Nome"`, `--dir pasta`, `--no-cli`, `--help`.

Sem `--mock`/`--real`, tenta o modo REAL; se o spooler/CUPS ou a impressora não estiverem disponíveis,
inicia em MOCK automaticamente (aviso no terminal e etiqueta "MOCK" na interface).

## Testar sem impressora

```bash
cargo run --release -- --mock
```

Abra `http://127.0.0.1:8080`, envie um PDF/TXT/PNG/JPG/BMP: o trabalho aparece na fila (QUEUED → PRINTING →
COMPLETED), entra no log e **nada é impresso**. Na CLI: `teste` roda os testes completos.

## Acessar pelo celular

1. Celular e computador na mesma rede (Wi-Fi ou cabo).
2. No terminal procure a linha **Acesso na rede**, por exemplo `http://192.168.1.100:8080`.
3. Digite esse endereço no navegador do celular.

Se não abrir, o firewall está bloqueando a porta. No Windows (PowerShell **como administrador**):

```powershell
netsh advfirewall firewall add rule name="Rust Print Server" dir=in action=allow protocol=TCP localport=8080 profile=private
```

No Linux: `sudo ufw allow 8080/tcp`.

## MOCK ↔ REAL

- Na linha de comando: `--mock` / `--real`.
- Na CLI: `modo mock` ou `modo real` (o modo REAL pede confirmação digitando `SIM`).
- A mudança vale na hora para o servidor (mesmo estado compartilhado) e aparece na interface web.

## Comandos da CLI

`status`, `impressora`, `impressora usar <nome>`, `fila`, `atualizar`, `teste`,
`logs [arquivo X] [data AAAA-MM-DD] [resultado ERROR] [erros] [limite N|todos]`, `logs limpar`,
`temp`, `temp limpar`, `modo [mock|real]`, `servidor iniciar|parar|reiniciar|status|conexoes`,
`porta [N]`, `ajuda`, `sair`.

Nome da impressora para `--printer`: Windows `Get-Printer | Select Name`; Linux `lpstat -e`.

## API HTTP

| Método | Endpoint | Função |
|---|---|---|
| GET | `/` | Interface web |
| GET | `/api/status` | Servidor e impressora (`ONLINE`/`OFFLINE`/`UNKNOWN`) |
| GET | `/api/fila` | Fila (`QUEUED`/`PRINTING`/`COMPLETED`/`ERROR`/`UNKNOWN`) |
| GET | `/api/logs` | Histórico interno (não aparece na interface) |
| POST | `/api/imprimir` | `multipart/form-data`, campo `file` (opcional: `last_modified` em ms) |

Tipos aceitos: PDF, TXT, PNG, JPG/JPEG, BMP. Limite padrão: 25 MB (`RUST_PRINT_MAX_UPLOAD_MB`).

## Observações importantes

- "Enviado para impressão" significa **aceito pelo spooler/CUPS**, não que a folha já saiu.
- O arquivo temporário só é apagado depois que o spooler terminou de recebê-lo (sem atrasos arbitrários);
  os que sobrarem são limpos como órfãos (mais de 30 min).
- No Windows a impressão usa o aplicativo padrão do tipo de arquivo (verbo *PrintTo*): é preciso ter um
  leitor de PDF/visualizador de imagens instalado. TXT é impresso direto.
- O log (`server.log`) guarda só: nome do arquivo, data de alteração, data da impressão e resultado/erro.

## Variáveis de ambiente (opcionais)

`RUST_PRINT_SERVER_DIR`, `RUST_PRINT_PORT`, `RUST_PRINT_HOST` (padrão `0.0.0.0`),
`RUST_PRINT_MAX_UPLOAD_MB`, `RUST_PRINT_WEB_DIR`, `RUST_PRINT_ALLOW_PUBLIC=1` (desativa o filtro de IPs locais).
