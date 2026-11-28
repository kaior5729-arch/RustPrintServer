//! Rust Print Server: servidor HTTP local de impressão (Windows spooler / CUPS) com modo MOCK,
//! Hotspot Wi-Fi assistido, interface gráfica profissional e bandeja do sistema.

mod cli;
mod config;
mod devices;
mod gui;
mod hotspot;
mod mesh;
mod net_info;
mod printer;
mod qrcode_gen;
mod server;
mod storage;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};

use cli::{CliExit, Controller, QueryErr};
use server::AppState;

const DEFAULT_PORT: u16 = 8080;
const PROBE_TIMEOUT: Duration = Duration::from_secs(8);

const HELP: &str = "\
Rust Print Server - Servidor de Impressão Local e Ponto de Acesso Wi-Fi

USO:
  rust-print-server [opções]

OPÇÕES:
  -p, --port <N>        Porta HTTP (padrão 8080; ou variável RUST_PRINT_PORT)
      --mock            Inicia em modo MOCK (simulação, sem impressão física)
      --real            Inicia em modo REAL (spooler do Windows / CUPS)
  -i, --printer <nome>  Impressora a usar (padrão: a do sistema)
      --dir <pasta>     Pasta de dados (padrão: C:\\RustPrintServer ou /var/lib/rust-print-server)
      --no-gui          Não abre a interface gráfica (apenas terminal/CLI)
      --no-cli          Não abre a CLI interativa (útil para inicialização em segundo plano)
  -h, --help            Mostra esta ajuda
  -V, --version         Mostra a versão

Sem --mock/--real: tenta o modo REAL e, se o sistema de impressão não estiver disponível,
inicia em MOCK automaticamente (o modo é sempre exibido na tela e na interface).";

struct Config {
    port: u16,
    mock: Option<bool>,
    printer: Option<String>,
    dir: Option<PathBuf>,
    gui: bool,
    interactive: bool,
}

fn parse_port(s: &str) -> Result<u16> {
    match s.trim().parse::<u16>() {
        Ok(p) if p > 0 => Ok(p),
        _ => bail!("Porta inválida: '{}' (use um valor de 1 a 65535).", s),
    }
}

fn parse_args() -> Result<Option<Config>> {
    let mut cfg = Config {
        port: DEFAULT_PORT,
        mock: None,
        printer: None,
        dir: None,
        gui: true,
        interactive: true,
    };
    if let Ok(p) = std::env::var("RUST_PRINT_PORT") {
        cfg.port = parse_port(&p).context("Variável RUST_PRINT_PORT inválida")?;
    }
    if std::env::var("RUST_PRINT_NO_GUI").is_ok() {
        cfg.gui = false;
    }
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("rust-print-server {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "-p" | "--port" => {
                let v = args.next().ok_or_else(|| anyhow!("--port exige um número."))?;
                cfg.port = parse_port(&v)?;
            }
            "--mock" => cfg.mock = Some(true),
            "--real" => cfg.mock = Some(false),
            "-i" | "--printer" => {
                cfg.printer = Some(args.next().ok_or_else(|| anyhow!("--printer exige um nome."))?);
            }
            "--dir" => {
                cfg.dir = Some(PathBuf::from(
                    args.next().ok_or_else(|| anyhow!("--dir exige uma pasta."))?,
                ));
            }
            "--no-gui" => cfg.gui = false,
            "--no-cli" => cfg.interactive = false,
            other => bail!("Argumento desconhecido: {other}. Use --help."),
        }
    }
    Ok(Some(cfg))
}

fn os_name() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "linux" => "Linux",
        "macos" => "macOS",
        other => other,
    }
}

#[cfg(windows)]
fn pause_before_exit() {
    eprintln!("\nPressione Enter para fechar...");
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
}

#[cfg(not(windows))]
fn pause_before_exit() {}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Falha ao inicializar o runtime Tokio: {e:#}");
            std::process::exit(1);
        }
    };

    let cfg = match parse_args() {
        Ok(Some(c)) => c,
        Ok(None) => return,
        Err(e) => {
            eprintln!("\nERRO: {e:#}");
            pause_before_exit();
            std::process::exit(1);
        }
    };

    let (ctl, state, run_gui) = match rt.block_on(init_application(&cfg)) {
        Ok(res) => res,
        Err(e) => {
            eprintln!("\nERRO DE INICIALIZAÇÃO: {e:#}");
            pause_before_exit();
            std::process::exit(1);
        }
    };

    if run_gui {
        // Passo 10: Abre a interface gráfica nativa na thread principal
        println!("Abrindo interface gráfica do computador...");
        if let Err(e) = gui::run_desktop_gui(state) {
            eprintln!("Aviso: Falha ao executar interface gráfica: {e:#}");
            println!("Executando em modo terminal/CLI.");
            rt.block_on(run_cli_fallback(&ctl, cfg.interactive));
        }
    } else if cfg.interactive {
        rt.block_on(run_cli_fallback(&ctl, true));
    } else {
        println!("\nServidor em execução. Pressione Ctrl+C para encerrar.");
        rt.block_on(async {
            let _ = tokio::signal::ctrl_c().await;
            println!("\nEncerrando (Ctrl+C)...");
        });
    }

    rt.block_on(async {
        if ctl.is_running().await {
            let _ = ctl.stop().await;
            println!("Servidor encerrado.");
        }
    });
}

async fn run_cli_fallback(ctl: &Controller, interactive: bool) {
    if interactive {
        tokio::select! {
            exit = cli::run(ctl) => match exit {
                CliExit::Quit => {}
                CliExit::Eof => {
                    println!("Entrada do terminal encerrada; o servidor continua. Pressione Ctrl+C para sair.");
                    let _ = tokio::signal::ctrl_c().await;
                }
            },
            _ = tokio::signal::ctrl_c() => {
                println!("\nEncerrando (Ctrl+C)...");
            }
        }
    } else {
        let _ = tokio::signal::ctrl_c().await;
    }
}

async fn init_application(cfg: &Config) -> Result<(Arc<Controller>, AppState, bool)> {
    println!("==================================================");
    println!("  RUST PRINT SERVER v{}", env!("CARGO_PKG_VERSION"));
    println!("==================================================");

    // 1) Sistema operacional
    println!("Sistema operacional : {} ({})", os_name(), std::env::consts::ARCH);

    // 2) Inicializar diretórios e configurações persistentes
    if let Some(dir) = &cfg.dir {
        storage::set_base_dir(dir).context("Pasta informada em --dir é inválida")?;
    }
    storage::initialize_storage().map_err(|e| {
        anyhow!(
            "Não foi possível preparar o diretório de dados: {e:#}\n\
             Dica: execute com permissão de escrita ou escolha outra pasta com --dir <pasta>."
        )
    })?;

    let saved_settings = config::init_settings().unwrap_or_default();
    let current_cfg = saved_settings.read().unwrap_or_else(|e| e.into_inner()).clone();

    let base = storage::get_base_dir();
    println!("Pasta de dados      : {}", base.display());
    println!("Pasta temporária    : {}", storage::get_temp_dir().display());
    println!("Arquivo de log      : {}", base.join("server.log").display());
    println!("Configurações       : {}", config::settings_path().display());

    // 3) Rede local e interfaces
    let ip = server::local_ip();
    let host = server::bind_host();
    let effective_port = if cfg.port != DEFAULT_PORT { cfg.port } else { current_cfg.port };
    println!("Escuta (host)       : {host}");
    println!("IP da rede local    : {ip}");

    // 4) Verificar porta
    let port_err = cli::check_port_available(effective_port).err();
    match &port_err {
        None => println!("Porta {:<5}         : livre", effective_port),
        Some(e) => println!("Porta {:<5}         : PROBLEMA - {e:#}", effective_port),
    }

    // 5) Impressora e estado compartilhado
    let initial_printer = cfg.printer.clone().or(current_cfg.printer_name);
    printer::set_preferred_printer(initial_printer.clone())?;

    let initial_mock = cfg.mock.unwrap_or(current_cfg.mock_mode);
    let mesh = Arc::new(mesh::MeshManager::new(None));
    let mesh_for_broadcast = mesh.clone();
    let mesh_for_listen = mesh.clone();
    mesh_for_listen.start_listener();
    mesh_for_broadcast.start_broadcaster(effective_port, || {
        printer::list_system_printers()
            .map(|list| list.into_iter().map(|p| p.name).collect())
            .unwrap_or_default()
    });

    let state = AppState {
        mock: Arc::new(AtomicBool::new(initial_mock)),
        printer_name: Arc::new(RwLock::new(initial_printer)),
        port: effective_port,
        started_at: Instant::now(),
        mesh,
    };

    // 6) Consultar impressora e fila (não trava a inicialização)
    let (mut st_res, mut q_res) = tokio::join!(
        cli::query_printer(&state, PROBE_TIMEOUT),
        cli::query_queue(&state, PROBE_TIMEOUT)
    );
    let fallback_reason: Option<String> = match (&st_res, cfg.mock) {
        (Err(QueryErr::Failed(msg)), None) if !initial_mock => Some(msg.clone()),
        _ => None,
    };
    if let Some(msg) = fallback_reason {
        println!("Impressora          : indisponível ({msg})");
        println!("                      Iniciando em modo MOCK para diagnóstico e testes.");
        state.mock.store(true, std::sync::atomic::Ordering::SeqCst);
        let again = tokio::join!(
            cli::query_printer(&state, PROBE_TIMEOUT),
            cli::query_queue(&state, PROBE_TIMEOUT)
        );
        st_res = again.0;
        q_res = again.1;
    }
    let mock = state.mock.load(std::sync::atomic::Ordering::SeqCst);
    println!(
        "Modo de impressão   : {}",
        if mock { "MOCK (simulação: nenhuma impressão física)" } else { "REAL" }
    );
    match &st_res {
        Ok(p) => println!("Impressora          : {} [{}]", p.name, p.status),
        Err(e) => println!("Impressora          : UNKNOWN ({e})"),
    }
    match &q_res {
        Ok(q) => println!("Fila de impressão   : {} trabalho(s)", q.len()),
        Err(e) => println!("Fila de impressão   : indisponível ({e})"),
    }

    // 7) Inicializar servidor HTTP
    let ctl = Arc::new(Controller::new(state.clone()));
    if port_err.is_none() {
        match ctl.start().await {
            Ok(()) => println!("Servidor HTTP       : INICIADO"),
            Err(e) => println!("Servidor HTTP       : FALHA - {e:#}"),
        }
    } else {
        println!("Servidor HTTP       : não iniciado (porta indisponível)");
    }

    // 8) Verificar e gerenciar Hotspot Wi-Fi
    let hs_status = tokio::task::spawn_blocking(hotspot::get_hotspot_status).await.unwrap_or_else(|_| hotspot::get_hotspot_status());
    println!(
        "Ponto de Acesso     : {} (Adaptador: {})",
        if hs_status.active { "ATIVO" } else { "Inativo" },
        if hs_status.has_wifi_adapter { &hs_status.adapter_name } else { "Nenhum adaptador Wi-Fi" }
    );

    if current_cfg.auto_start_hotspot && !hs_status.active && hs_status.supported {
        println!("Ativando Hotspot Wi-Fi automaticamente conforme configuração...");
        let ssid = current_cfg.hotspot_ssid.clone();
        let pass = current_cfg.hotspot_password.clone();
        tokio::spawn(async move {
            let _ = tokio::task::spawn_blocking(move || {
                hotspot::start_hotspot(Some(&ssid), Some(&pass))
            }).await;
        });
    }

    // 9) Exibir endereços de acesso e QR Code
    let effective_ip = hotspot::get_effective_server_ip(&ip);
    let access_url = format!("http://{effective_ip}:{effective_port}");
    println!("\n==================================================");
    println!("  ENDEREÇO DE ACESSO: {access_url}");
    println!("==================================================");

    if let Ok(ascii_qr) = qrcode_gen::generate_ascii_qr(&access_url) {
        println!("\nQR Code para celulares e computadores:");
        println!("{ascii_qr}\n");
    }

    Ok((ctl, state, cfg.gui))
}
