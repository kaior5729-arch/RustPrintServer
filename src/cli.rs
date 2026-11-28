//! Central de controle (CLI interativa) e controle do ciclo de vida do servidor HTTP.
//!
//! O `Controller` é dono da tarefa assíncrona do servidor (`server::run_server`): iniciar, parar e
//! reiniciar operam de verdade sobre essa tarefa e sobre o mesmo `AppState` usado pelas rotas HTTP.

use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{anyhow, bail};
use chrono::{DateTime, Local, NaiveDate};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::printer::{self, PrinterStatus, QueueItem};
use crate::server::{self, AppState};
use crate::storage;

type Input = tokio::io::Lines<BufReader<tokio::io::Stdin>>;

/// Motivo da saída da CLI.
pub enum CliExit {
    /// O usuário digitou `sair`.
    Quit,
    /// A entrada do terminal foi fechada (sem console interativo).
    Eof,
}

/// Erro de consulta ao sistema de impressão.
pub enum QueryErr {
    Timeout,
    Failed(String),
}

impl std::fmt::Display for QueryErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QueryErr::Timeout => write!(f, "tempo esgotado ao consultar o sistema de impressão"),
            QueryErr::Failed(m) => write!(f, "{m}"),
        }
    }
}

// ---------------------------------------------------------------------------
// Ciclo de vida do servidor
// ---------------------------------------------------------------------------

struct Running {
    token: CancellationToken,
    handle: JoinHandle<Result<(), anyhow::Error>>,
    since: Instant,
}

pub struct Controller {
    state: std::sync::Mutex<AppState>,
    running: Mutex<Option<Running>>,
}

impl Controller {
    pub fn new(state: AppState) -> Self {
        Self {
            state: std::sync::Mutex::new(state),
            running: Mutex::new(None),
        }
    }

    /// Cópia do estado compartilhado (os `Arc` internos continuam sendo os mesmos do servidor).
    pub fn state(&self) -> AppState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_port(&self, port: u16) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).port = port;
    }

    pub async fn is_running(&self) -> bool {
        let g = self.running.lock().await;
        matches!(&*g, Some(r) if !r.handle.is_finished())
    }

    pub async fn uptime(&self) -> Option<Duration> {
        let g = self.running.lock().await;
        match &*g {
            Some(r) if !r.handle.is_finished() => Some(r.since.elapsed()),
            _ => None,
        }
    }

    /// Inicia o servidor e só retorna Ok depois que ele respondeu a uma requisição HTTP real.
    pub async fn start(&self) -> Result<(), anyhow::Error> {
        let mut guard = self.running.lock().await;
        if let Some(r) = guard.as_ref() {
            if !r.handle.is_finished() {
                bail!("O servidor já está em execução.");
            }
        }
        *guard = None;

        let state = self.state();
        check_port_available(state.port)?;

        let token = CancellationToken::new();
        let handle = tokio::spawn(server::run_server(state.clone(), token.clone()));
        let since = Instant::now();
        let probe = probe_addr(state.port);
        let deadline = Instant::now() + Duration::from_secs(15);

        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if handle.is_finished() {
                return match handle.await {
                    Ok(Ok(())) => Err(anyhow!("O servidor encerrou logo após iniciar.")),
                    Ok(Err(e)) => Err(e),
                    Err(e) => Err(anyhow!("Falha interna ao iniciar o servidor: {e}")),
                };
            }
            if let Ok((200, body)) = http_get(probe, "/api/status").await {
                if body.contains("\"server\"") {
                    break;
                }
            }
            if Instant::now() > deadline {
                token.cancel();
                handle.abort();
                bail!("O servidor não respondeu em 15 segundos.");
            }
        }

        *guard = Some(Running { token, handle, since });
        Ok(())
    }

    /// Para o servidor (encerramento gracioso; aborta após 10 s se houver conexões presas).
    pub async fn stop(&self) -> Result<(), anyhow::Error> {
        let mut guard = self.running.lock().await;
        let Some(r) = guard.take() else {
            bail!("O servidor não está em execução.");
        };
        r.token.cancel();
        let mut handle = r.handle;
        match tokio::time::timeout(Duration::from_secs(10), &mut handle).await {
            Ok(Ok(Ok(()))) => Ok(()),
            Ok(Ok(Err(e))) => Err(e),
            Ok(Err(e)) => Err(anyhow!("A tarefa do servidor terminou de forma anormal: {e}")),
            Err(_) => {
                handle.abort();
                Ok(())
            }
        }
    }

    pub async fn restart(&self) -> Result<(), anyhow::Error> {
        let _ = self.stop().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        self.start().await
    }
}

/// Verifica se a porta pode ser usada, com mensagens claras para os erros mais comuns.
pub fn check_port_available(port: u16) -> Result<(), anyhow::Error> {
    let addr = SocketAddr::new(server::bind_host(), port);
    match std::net::TcpListener::bind(addr) {
        Ok(l) => {
            drop(l);
            Ok(())
        }
        Err(e) => match e.kind() {
            std::io::ErrorKind::AddrInUse => bail!(
                "A porta {port} já está em uso por outro programa. Use --port ou o comando 'porta N' para escolher outra."
            ),
            std::io::ErrorKind::PermissionDenied => bail!(
                "Sem permissão para usar a porta {port} (portas abaixo de 1024 exigem privilégios elevados)."
            ),
            _ => bail!("Não foi possível reservar {addr}: {e}"),
        },
    }
}

/// Endereço usado pelos testes locais (loopback quando o servidor escuta em todas as interfaces).
pub fn probe_addr(port: u16) -> SocketAddr {
    let host = server::bind_host();
    let ip = if host.is_unspecified() {
        match host {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::LOCALHOST),
        }
    } else {
        host
    };
    SocketAddr::new(ip, port)
}

pub fn print_access(port: u16) {
    let host = server::bind_host();
    println!("Acesso local   : http://127.0.0.1:{port}");
    if host.is_unspecified() {
        println!("Acesso na rede : http://{}:{port}", server::local_ip());
    } else {
        println!("Escutando só em: http://{host}:{port}");
    }
}

// ---------------------------------------------------------------------------
// Consultas ao sistema de impressão (nunca bloqueiam o runtime)
// ---------------------------------------------------------------------------

async fn blocking_query<T, F>(timeout: Duration, f: F) -> Result<T, QueryErr>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, anyhow::Error> + Send + 'static,
{
    match tokio::time::timeout(timeout, tokio::task::spawn_blocking(f)).await {
        Ok(Ok(Ok(v))) => Ok(v),
        Ok(Ok(Err(e))) => Err(QueryErr::Failed(format!("{e:#}"))),
        Ok(Err(e)) => Err(QueryErr::Failed(e.to_string())),
        Err(_) => Err(QueryErr::Timeout),
    }
}

pub async fn query_printer(st: &AppState, timeout: Duration) -> Result<PrinterStatus, QueryErr> {
    let mock = st.mock.load(Ordering::SeqCst);
    let st = st.clone();
    blocking_query(timeout, move || {
        server::apply_printer_config(&st)?;
        printer::get_printer_status(mock)
    })
    .await
}

pub async fn query_queue(st: &AppState, timeout: Duration) -> Result<Vec<QueueItem>, QueryErr> {
    let mock = st.mock.load(Ordering::SeqCst);
    let st = st.clone();
    blocking_query(timeout, move || {
        server::apply_printer_config(&st)?;
        printer::get_print_queue(mock)
    })
    .await
}

// ---------------------------------------------------------------------------
// Cliente HTTP mínimo (sem dependências extras) e autoteste
// ---------------------------------------------------------------------------

pub async fn http_get(addr: SocketAddr, path: &str) -> Result<(u16, String), anyhow::Error> {
    let mut stream = tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(addr))
        .await
        .map_err(|_| anyhow!("tempo esgotado ao conectar em {addr}"))?
        .map_err(|e| anyhow!("não foi possível conectar em {addr}: {e}"))?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAccept: */*\r\n\r\n");
    stream.write_all(req.as_bytes()).await?;

    let mut buf = Vec::new();
    tokio::time::timeout(Duration::from_secs(45), stream.read_to_end(&mut buf))
        .await
        .map_err(|_| anyhow!("tempo esgotado aguardando a resposta de {path}"))??;

    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&*text, ""));
    let code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or_else(|| anyhow!("resposta HTTP inválida"))?;
    Ok((code, body.to_string()))
}

pub struct TestResult {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

fn res(name: &str, r: Result<String, String>) -> TestResult {
    match r {
        Ok(d) => TestResult { name: name.to_string(), ok: true, detail: d },
        Err(d) => TestResult { name: name.to_string(), ok: false, detail: d },
    }
}

async fn api_json(addr: SocketAddr, path: &str) -> Result<serde_json::Value, String> {
    let (code, body) = http_get(addr, path).await.map_err(|e| format!("{e:#}"))?;
    if code != 200 {
        return Err(format!("HTTP {code}"));
    }
    let v: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("JSON inválido: {e}"))?;
    if v["success"].as_bool() != Some(true) {
        return Err(format!(
            "success=false ({})",
            v["message"].as_str().unwrap_or("sem mensagem")
        ));
    }
    Ok(v)
}

async fn static_ok(addr: SocketAddr, path: &str) -> Result<String, String> {
    match http_get(addr, path).await {
        Ok((200, body)) if !body.is_empty() => Ok(format!("{} bytes", body.len())),
        Ok((200, _)) => Err("resposta vazia".to_string()),
        Ok((c, _)) => Err(format!("HTTP {c}")),
        Err(e) => Err(format!("{e:#}")),
    }
}

/// Teste leve: não imprime nada. Com `full`, também consulta fila e logs.
pub async fn self_test(port: u16, full: bool) -> Vec<TestResult> {
    let addr = probe_addr(port);
    let mut out: Vec<TestResult> = Vec::new();

    let open = match tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(addr)).await {
        Ok(Ok(_)) => Ok(format!("{addr} aceitando conexões")),
        Ok(Err(e)) => Err(format!("{addr}: {e}")),
        Err(_) => Err(format!("{addr}: tempo esgotado")),
    };
    let port_ok = open.is_ok();
    out.push(res(&format!("Porta {port}"), open));
    if !port_ok {
        return out;
    }

    out.push(res(
        "API /api/status",
        api_json(addr, "/api/status").await.and_then(|v| {
            if v["server"]["running"].as_bool() != Some(true) {
                return Err("campo server.running ausente ou falso".to_string());
            }
            Ok(format!(
                "impressora={} modo={}",
                v["printer"]["status"].as_str().unwrap_or("?"),
                if v["printer"]["mock"].as_bool().unwrap_or(false) { "MOCK" } else { "REAL" }
            ))
        }),
    ));

    let index = match http_get(addr, "/").await {
        Ok((200, body)) if body.to_lowercase().contains("rust print server") => {
            Ok(format!("interface servida ({} bytes)", body.len()))
        }
        Ok((200, _)) => Err("HTTP 200, mas o conteúdo não parece a interface".to_string()),
        Ok((c, _)) => Err(format!("HTTP {c}")),
        Err(e) => Err(format!("{e:#}")),
    };
    out.push(res("Interface web /", index));
    out.push(res("Arquivo /style.css", static_ok(addr, "/style.css").await));
    out.push(res("Arquivo /app.js", static_ok(addr, "/app.js").await));

    if full {
        out.push(res(
            "API /api/fila",
            api_json(addr, "/api/fila").await.map(|v| {
                format!("{} trabalho(s)", v["total"].as_u64().unwrap_or(0))
            }),
        ));
        out.push(res(
            "API /api/logs",
            api_json(addr, "/api/logs").await.map(|v| {
                format!("{} registro(s)", v["total"].as_u64().unwrap_or(0))
            }),
        ));
    }
    out
}

/// Executa e imprime o autoteste. Retorna true se tudo passou.
pub async fn print_self_test(port: u16, full: bool) -> bool {
    let results = self_test(port, full).await;
    let mut all_ok = true;
    for r in &results {
        all_ok &= r.ok;
        println!("  [{}] {} - {}", if r.ok { " OK  " } else { "FALHA" }, r.name, r.detail);
    }
    if !all_ok {
        println!("  Dica: confira se o servidor está em execução ('status') e se a porta não está bloqueada.");
    }
    all_ok
}

// ---------------------------------------------------------------------------
// Utilidades de formatação
// ---------------------------------------------------------------------------

fn fmt_ts(iso: &str) -> String {
    if iso.is_empty() {
        return "-".to_string();
    }
    match DateTime::parse_from_rfc3339(iso) {
        Ok(dt) => dt.with_timezone(&Local).format("%d/%m/%Y %H:%M:%S").to_string(),
        Err(_) => iso.to_string(),
    }
}

fn local_date(iso: &str) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|dt| dt.with_timezone(&Local).date_naive())
}

fn fmt_duration(d: Duration) -> String {
    let s = d.as_secs();
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}h {m:02}min {sec:02}s")
    } else if m > 0 {
        format!("{m}min {sec:02}s")
    } else {
        format!("{sec}s")
    }
}

fn mode_label(mock: bool) -> &'static str {
    if mock {
        "MOCK (simulação: nenhuma impressão física)"
    } else {
        "REAL (spooler do Windows / CUPS)"
    }
}

fn configured_printer(st: &AppState) -> String {
    let name = st
        .printer_name
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    name.unwrap_or_else(|| "(padrão do sistema)".to_string())
}

async fn ask(input: &mut Input, prompt: &str) -> Option<String> {
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    input.next_line().await.ok().flatten()
}

async fn confirm(input: &mut Input, prompt: &str) -> bool {
    match ask(input, prompt).await {
        Some(a) => matches!(a.trim().to_lowercase().as_str(), "sim" | "s" | "yes" | "y"),
        None => false,
    }
}

// ---------------------------------------------------------------------------
// Comandos
// ---------------------------------------------------------------------------

fn print_help() {
    println!(
        "\
Comandos disponíveis:

  status                     Servidor, impressora, modo, IP, porta e endereço de acesso
  impressora                 Status da impressora + fila atual
  impressora usar <nome>     Define a impressora a usar (padrão: a do sistema)
  impressora padrao          Volta a usar a impressora padrão do sistema
  fila                       Lista os trabalhos da fila (destaca os com erro)
  atualizar                  Consulta novamente impressora e fila

  teste                      Testa porta, requisição HTTP, API e interface web

  logs [opções]              Consulta o histórico (server.log)
        arquivo <texto>        filtra pelo nome do arquivo
        data <AAAA-MM-DD>      filtra pela data da impressão (horário local)
        resultado <valor>      filtra por SUCCESS, ERROR ou MOCK
        erros                  mostra apenas erros
        limite <N> | todos     quantidade de registros (padrão 20)
  logs limpar                Apaga o histórico (pede confirmação)

  temp                       Lista os arquivos temporários
  temp limpar                Remove arquivos órfãos (preserva os recentes/em uso)

  modo                       Mostra o modo atual
  modo mock                  Alterna para simulação
  modo real                  Alterna para impressão real (pede confirmação)

  servidor iniciar|parar|reiniciar|status|conexoes
  iniciar | parar | reiniciar | conexoes   (atalhos)
  porta [N]                  Mostra ou altera a porta (com o servidor parado)

  ajuda                      Mostra esta lista
  sair                       Encerra o programa
"
    );
}

async fn cmd_status(ctl: &Controller) {
    let st = ctl.state();
    let mock = st.mock.load(Ordering::SeqCst);
    let running = ctl.is_running().await;
    let ip = server::local_ip();

    println!("\n=== STATUS ===");
    println!("Servidor         : {}", if running { "EM EXECUÇÃO" } else { "PARADO" });
    if let Some(up) = ctl.uptime().await {
        println!("Tempo de atividade: {}", fmt_duration(up));
    }
    println!("IP local         : {ip}");
    println!("Porta            : {}", st.port);
    println!("Endereço         : http://{ip}:{}", st.port);
    println!("Modo             : {}", mode_label(mock));
    println!("Impressora config: {}", configured_printer(&st));
    match query_printer(&st, Duration::from_secs(40)).await {
        Ok(p) => {
            println!("Impressora       : {}", p.name);
            println!("Status impressora: {}", p.status);
        }
        Err(e) => println!("Status impressora: UNKNOWN ({e})"),
    }
    println!("Dados/log        : {}", storage::get_base_dir().display());
}

async fn cmd_printer(ctl: &Controller, args: &[&str]) {
    let st = ctl.state();
    match args.first().map(|s| s.to_lowercase()).as_deref() {
        Some("usar") => {
            let name = args[1..].join(" ");
            if name.trim().is_empty() {
                println!("Uso: impressora usar <nome da impressora>");
                return;
            }
            match printer::set_preferred_printer(Some(name.clone())) {
                Ok(()) => {
                    *st.printer_name.write().unwrap_or_else(|e| e.into_inner()) = Some(name.clone());
                    println!("Impressora definida: {name}");
                    print_printer_status(&st).await;
                }
                Err(e) => println!("Nome inválido: {e:#}"),
            }
        }
        Some("padrao") | Some("padrão") => {
            *st.printer_name.write().unwrap_or_else(|e| e.into_inner()) = None;
            let _ = printer::set_preferred_printer(None);
            println!("Usando a impressora padrão do sistema.");
            print_printer_status(&st).await;
        }
        Some("fila") => cmd_queue(ctl).await,
        _ => {
            println!("\n=== IMPRESSORA ===");
            println!("Configurada : {}", configured_printer(&st));
            println!("Modo        : {}", mode_label(st.mock.load(Ordering::SeqCst)));
            print_printer_status(&st).await;
            cmd_queue(ctl).await;
        }
    }
}

async fn print_printer_status(st: &AppState) {
    match query_printer(st, Duration::from_secs(40)).await {
        Ok(p) => {
            println!("Nome        : {}", p.name);
            println!("Status      : {}{}", p.status, if p.mock { " (simulada)" } else { "" });
        }
        Err(e) => println!("Status      : UNKNOWN - {e}"),
    }
}

async fn cmd_queue(ctl: &Controller) {
    let st = ctl.state();
    match query_queue(&st, Duration::from_secs(40)).await {
        Err(e) => println!("Não foi possível ler a fila: {e}"),
        Ok(items) => {
            if items.is_empty() {
                println!("Fila de impressão vazia.");
                return;
            }
            println!("Fila de impressão ({} trabalho(s)):", items.len());
            println!("  {:<10} {:<10} {:<20} {}", "ID", "STATUS", "ENVIADO", "ARQUIVO");
            for it in &items {
                println!(
                    "  {:<10} {:<10} {:<20} {}",
                    it.id,
                    it.status,
                    fmt_ts(&it.submitted_at),
                    it.filename
                );
            }
            let errs: Vec<&QueueItem> = items.iter().filter(|i| i.status == "ERROR").collect();
            if !errs.is_empty() {
                println!("\nATENÇÃO: {} trabalho(s) com erro:", errs.len());
                for e in errs {
                    println!("  #{} - {}", e.id, e.filename);
                }
            }
        }
    }
}

async fn cmd_test(ctl: &Controller) {
    let st = ctl.state();
    println!("\n=== TESTES ===");
    if !ctl.is_running().await {
        println!("O servidor está parado; os testes de rede vão falhar. Use 'iniciar'.");
    }
    if print_self_test(st.port, true).await {
        println!("Todos os testes passaram.");
    } else {
        println!("Há testes com falha (veja acima).");
    }
}

async fn cmd_logs(args: &[&str], input: &mut Input) {
    let mut name_f: Option<String> = None;
    let mut date_f: Option<NaiveDate> = None;
    let mut res_f: Option<String> = None;
    let mut only_err = false;
    let mut limit: usize = 20;
    let mut clear = false;

    let usage = "Uso: logs [arquivo <texto>] [data AAAA-MM-DD] [resultado SUCCESS|ERROR|MOCK] [erros] [limite N|todos] | logs limpar";
    let mut i = 0;
    while i < args.len() {
        let key = args[i].to_lowercase();
        match key.as_str() {
            "limpar" | "clear" => clear = true,
            "erros" | "erro" | "errors" => only_err = true,
            "todos" | "all" => limit = usize::MAX,
            "arquivo" | "nome" | "file" => {
                i += 1;
                match args.get(i) {
                    Some(v) => name_f = Some(v.to_lowercase()),
                    None => {
                        println!("{usage}");
                        return;
                    }
                }
            }
            "data" | "date" => {
                i += 1;
                let parsed = args.get(i).and_then(|v| {
                    NaiveDate::parse_from_str(v, "%Y-%m-%d")
                        .or_else(|_| NaiveDate::parse_from_str(v, "%d/%m/%Y"))
                        .ok()
                });
                match parsed {
                    Some(d) => date_f = Some(d),
                    None => {
                        println!("Data inválida. Use AAAA-MM-DD ou DD/MM/AAAA.");
                        return;
                    }
                }
            }
            "resultado" | "result" => {
                i += 1;
                match args.get(i) {
                    Some(v) => res_f = Some(v.to_uppercase()),
                    None => {
                        println!("{usage}");
                        return;
                    }
                }
            }
            "limite" | "limit" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) if n > 0 => limit = n,
                    _ => {
                        println!("Informe um número maior que zero após 'limite'.");
                        return;
                    }
                }
            }
            other => {
                println!("Opção desconhecida: '{other}'.\n{usage}");
                return;
            }
        }
        i += 1;
    }

    if clear {
        if confirm(
            input,
            "Apagar TODO o histórico de impressão (server.log)? Digite SIM para confirmar: ",
        )
        .await
        {
            match tokio::task::spawn_blocking(storage::clear_logs).await {
                Ok(Ok(())) => println!("Log limpo."),
                Ok(Err(e)) => println!("Erro ao limpar o log: {e:#}"),
                Err(e) => println!("Erro ao limpar o log: {e}"),
            }
        } else {
            println!("Operação cancelada.");
        }
        return;
    }

    let logs = match tokio::task::spawn_blocking(storage::read_logs).await {
        Ok(Ok(l)) => l,
        Ok(Err(e)) => {
            println!("Erro ao ler o log: {e:#}");
            return;
        }
        Err(e) => {
            println!("Erro ao ler o log: {e}");
            return;
        }
    };

    let matched: Vec<&storage::LogEntry> = logs
        .iter()
        .filter(|e| {
            name_f
                .as_ref()
                .map_or(true, |n| e.filename.to_lowercase().contains(n.as_str()))
                && date_f.map_or(true, |d| local_date(&e.printed_at) == Some(d))
                && res_f
                    .as_ref()
                    .map_or(true, |r| e.result.eq_ignore_ascii_case(r))
                && (!only_err
                    || e.result.eq_ignore_ascii_case("ERROR")
                    || e.error.is_some())
        })
        .collect();

    if matched.is_empty() {
        println!("Nenhum registro encontrado ({} no total).", logs.len());
        return;
    }
    let skip = matched.len().saturating_sub(limit);
    println!(
        "\nRegistros: exibindo {} de {} encontrado(s) ({} no log)",
        matched.len() - skip,
        matched.len(),
        logs.len()
    );
    println!("{:<19} | {:<9} | {:<19} | ARQUIVO", "IMPRESSÃO", "RESULTADO", "ALTERADO EM");
    for e in matched.into_iter().skip(skip) {
        println!(
            "{:<19} | {:<9} | {:<19} | {}",
            fmt_ts(&e.printed_at),
            e.result,
            fmt_ts(&e.file_modified_at),
            e.filename
        );
        if let Some(err) = &e.error {
            println!("    erro: {err}");
        }
    }
}

async fn cmd_temp(args: &[&str]) {
    let max_age = storage::ORPHAN_MAX_AGE;
    if matches!(
        args.first().map(|s| s.to_lowercase()).as_deref(),
        Some("limpar") | Some("clean")
    ) {
        match tokio::task::spawn_blocking(storage::clean_orphaned_files).await {
            Ok(Ok(n)) => {
                println!("{n} arquivo(s) órfão(s) removido(s).");
                println!(
                    "(Só são removidos arquivos com mais de {} min; trabalhos recentes/em uso são preservados.)",
                    max_age.as_secs() / 60
                );
            }
            Ok(Err(e)) => println!("Erro na limpeza: {e:#}"),
            Err(e) => println!("Erro na limpeza: {e}"),
        }
        return;
    }

    let dir = storage::get_temp_dir();
    let rd = match std::fs::read_dir(&dir) {
        Ok(r) => r,
        Err(e) => {
            println!("Não foi possível ler {}: {e}", dir.display());
            return;
        }
    };
    println!("\nPasta temporária: {}", dir.display());
    let now = SystemTime::now();
    let mut count = 0usize;
    let mut orphans = 0usize;
    let mut total: u64 = 0;
    for entry in rd.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let age = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .unwrap_or_default();
        let orphan = age >= max_age;
        count += 1;
        total += meta.len();
        if orphan {
            orphans += 1;
        }
        println!(
            "  {}  {:>10} bytes  idade {}{}",
            entry.file_name().to_string_lossy(),
            meta.len(),
            fmt_duration(age),
            if orphan { "  (órfão)" } else { "" }
        );
    }
    println!("{count} arquivo(s), {total} bytes no total, {orphans} órfão(s).");
}

async fn cmd_mode(ctl: &Controller, args: &[&str], input: &mut Input) {
    let st = ctl.state();
    match args.first().map(|s| s.to_lowercase()).as_deref() {
        None => println!("Modo atual: {}", mode_label(st.mock.load(Ordering::SeqCst))),
        Some("mock") => {
            st.mock.store(true, Ordering::SeqCst);
            println!("Modo MOCK ativado: nenhuma impressão física será feita.");
        }
        Some("real") => {
            if !st.mock.load(Ordering::SeqCst) {
                println!("O modo REAL já está ativo.");
                return;
            }
            println!("ATENÇÃO: no modo REAL os arquivos enviados serão impressos fisicamente.");
            if confirm(input, "Digite SIM para habilitar o modo REAL: ").await {
                st.mock.store(false, Ordering::SeqCst);
                println!("Modo REAL ativado.");
                print_printer_status(&st).await;
            } else {
                println!("Operação cancelada; o modo MOCK continua ativo.");
            }
        }
        Some(_) => println!("Uso: modo [mock|real]"),
    }
}

async fn start_cmd(ctl: &Controller) {
    match ctl.start().await {
        Ok(()) => {
            println!("Servidor iniciado.");
            print_access(ctl.state().port);
        }
        Err(e) => println!("Falha ao iniciar o servidor: {e:#}"),
    }
}

async fn stop_cmd(ctl: &Controller) {
    match ctl.stop().await {
        Ok(()) => println!("Servidor parado."),
        Err(e) => println!("{e:#}"),
    }
}

async fn restart_cmd(ctl: &Controller) {
    match ctl.restart().await {
        Ok(()) => {
            println!("Servidor reiniciado.");
            print_access(ctl.state().port);
        }
        Err(e) => println!("Falha ao reiniciar o servidor: {e:#}"),
    }
}

fn parse_connections(text: &str, port: u16) -> Vec<String> {
    let suffix = format!(":{port}");
    let mut out = Vec::new();
    for line in text.lines() {
        let up = line.to_uppercase();
        if !(up.contains("ESTABLISHED") || up.contains("ESTAB")) {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if let Some(i) = toks.iter().position(|t| t.ends_with(suffix.as_str())) {
            if let Some(remote) = toks.get(i + 1) {
                if remote.contains(':') {
                    out.push(remote.to_string());
                }
            }
        }
    }
    out
}

async fn connections_cmd(ctl: &Controller) {
    let port = ctl.state().port;
    let r = tokio::task::spawn_blocking(move || -> Result<Vec<String>, String> {
        let cmds: Vec<(&str, Vec<&str>)> = vec![("netstat", vec!["-an"]), ("ss", vec!["-tn"])];
        for (prog, args) in cmds {
            if let Ok(o) = std::process::Command::new(prog).args(&args).output() {
                if o.status.success() {
                    return Ok(parse_connections(&String::from_utf8_lossy(&o.stdout), port));
                }
            }
        }
        Err("netstat/ss indisponíveis neste sistema".to_string())
    })
    .await;
    match r {
        Ok(Ok(list)) => {
            println!("Conexões ativas na porta {port}: {}", list.len());
            for c in list {
                println!("  {c}");
            }
        }
        Ok(Err(e)) => println!("Não foi possível consultar as conexões: {e}"),
        Err(e) => println!("Não foi possível consultar as conexões: {e}"),
    }
}

async fn cmd_server(ctl: &Controller, args: &[&str]) {
    match args.first().map(|s| s.to_lowercase()).as_deref() {
        Some("iniciar") | Some("start") => start_cmd(ctl).await,
        Some("parar") | Some("stop") => stop_cmd(ctl).await,
        Some("reiniciar") | Some("restart") => restart_cmd(ctl).await,
        Some("conexoes") | Some("conexões") | Some("connections") => connections_cmd(ctl).await,
        Some("status") | None => {
            let st = ctl.state();
            let running = ctl.is_running().await;
            println!("Servidor: {}", if running { "EM EXECUÇÃO" } else { "PARADO" });
            if let Some(up) = ctl.uptime().await {
                println!("Tempo de atividade: {}", fmt_duration(up));
            }
            print_access(st.port);
        }
        Some(_) => println!("Uso: servidor iniciar|parar|reiniciar|status|conexoes"),
    }
}

async fn cmd_port(ctl: &Controller, args: &[&str]) {
    match args.first() {
        None => println!("Porta configurada: {}", ctl.state().port),
        Some(v) => {
            if ctl.is_running().await {
                println!("Pare o servidor antes de alterar a porta ('parar').");
                return;
            }
            match v.parse::<u16>() {
                Ok(p) if p > 0 => match check_port_available(p) {
                    Ok(()) => {
                        ctl.set_port(p);
                        println!("Porta alterada para {p}. Use 'iniciar' para subir o servidor.");
                    }
                    Err(e) => println!("{e:#}"),
                },
                _ => println!("Porta inválida (use 1 a 65535)."),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Laço principal
// ---------------------------------------------------------------------------

pub async fn run(ctl: &Controller) -> CliExit {
    let mut input: Input = BufReader::new(tokio::io::stdin()).lines();
    println!("\nDigite 'ajuda' para ver os comandos ou 'sair' para encerrar.");

    loop {
        let st = ctl.state();
        let tag = if st.mock.load(Ordering::SeqCst) { "MOCK" } else { "REAL" };
        let state_txt = if ctl.is_running().await { "ativo" } else { "parado" };
        print!("\nrps [{tag}|{state_txt}]> ");
        let _ = std::io::stdout().flush();

        let line = match input.next_line().await {
            Ok(Some(l)) => l,
            _ => return CliExit::Eof,
        };
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        let cmd = parts[0].to_lowercase();
        let args = &parts[1..];

        match cmd.as_str() {
            "ajuda" | "help" | "?" | "menu" => print_help(),
            "status" | "s" => cmd_status(ctl).await,
            "impressora" | "printer" => cmd_printer(ctl, args).await,
            "fila" | "queue" => cmd_queue(ctl).await,
            "atualizar" | "refresh" => {
                println!("\n=== ATUALIZAÇÃO ===");
                print_printer_status(&st).await;
                cmd_queue(ctl).await;
            }
            "teste" | "testes" | "test" => cmd_test(ctl).await,
            "logs" | "log" => cmd_logs(args, &mut input).await,
            "temp" | "temporarios" | "temporários" => cmd_temp(args).await,
            "modo" | "mode" => cmd_mode(ctl, args, &mut input).await,
            "servidor" | "server" => cmd_server(ctl, args).await,
            "iniciar" | "start" => start_cmd(ctl).await,
            "parar" | "stop" => stop_cmd(ctl).await,
            "reiniciar" | "restart" => restart_cmd(ctl).await,
            "conexoes" | "conexões" => connections_cmd(ctl).await,
            "porta" | "port" => cmd_port(ctl, args).await,
            "sair" | "exit" | "quit" | "q" => return CliExit::Quit,
            other => println!("Comando desconhecido: '{other}'. Digite 'ajuda'."),
        }
    }
}
