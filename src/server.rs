//! Servidor HTTP do Rust Print Server (axum).
//!
//! Variáveis de ambiente opcionais:
//! - `RUST_PRINT_HOST`            interface de escuta (padrão `0.0.0.0`, acesso só pela rede local)
//! - `RUST_PRINT_MAX_UPLOAD_MB`   limite de upload em MB (padrão 25, entre 1 e 200)
//! - `RUST_PRINT_WEB_DIR`         pasta do frontend (padrão: `web/` ao lado do executável ou do CWD)
//! - `RUST_PRINT_ALLOW_PUBLIC=1`  desativa o filtro que só aceita IPs locais/privados
//!
//! O frontend pode enviar, além de `file`, o campo opcional `last_modified` (ms desde a época, ex.:
//! `File.lastModified`) para registrar a data de alteração original do arquivo no log.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering, Arc};
use std::time::{Duration, Instant};

use anyhow::Context;
use axum::extract::multipart::Field;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Multipart, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, SecondsFormat, TimeZone, Utc};
use serde::Serialize;
use serde_json::json;
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use tower_http::trace::TraceLayer;
use tracing::{info, warn};
use uuid::Uuid;

use crate::{config, devices, hotspot, mesh::MeshManager, net_info, printer, qrcode_gen, storage};

#[derive(Clone)]
pub struct AppState {
    pub mock: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub printer_name: std::sync::Arc<std::sync::RwLock<Option<String>>>,
    pub port: u16,
    pub started_at: std::time::Instant,
    pub mesh: Arc<MeshManager>,
}

#[derive(Clone)]
struct Ctx {
    app: AppState,
    shutdown: CancellationToken,
    max_upload: u64,
}

// Cópias embutidas no executável: usadas se a pasta web/ não for encontrada em disco.
const EMBED_INDEX: &str = include_str!("../web/index.html");
const EMBED_CSS: &str = include_str!("../web/style.css");
const EMBED_JS: &str = include_str!("../web/app.js");
const EMBED_DESKTOP_HTML: &str = include_str!("../web/desktop.html");
const EMBED_DESKTOP_CSS: &str = include_str!("../web/desktop.css");
const EMBED_DESKTOP_JS: &str = include_str!("../web/desktop.js");
const EMBED_LOGO: &[u8] = include_bytes!("../assets/logo.png");
const EMBED_ICON: &[u8] = include_bytes!("../assets/icon.png");

const ALLOWED_EXTENSIONS: [&str; 6] = ["pdf", "txt", "png", "jpg", "jpeg", "bmp"];

// ---------------------------------------------------------------------------
// Configuração / utilidades
// ---------------------------------------------------------------------------

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn bind_host() -> IpAddr {
    std::env::var("RUST_PRINT_HOST")
        .ok()
        .and_then(|h| h.trim().parse::<IpAddr>().ok())
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
}

fn max_upload_bytes() -> u64 {
    let mb = std::env::var("RUST_PRINT_MAX_UPLOAD_MB")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(25)
        .clamp(1, 200);
    mb * 1024 * 1024
}

fn allow_public() -> bool {
    matches!(
        std::env::var("RUST_PRINT_ALLOW_PUBLIC").ok().as_deref(),
        Some("1") | Some("true")
    )
}

fn web_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("RUST_PRINT_WEB_DIR") {
        return PathBuf::from(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let c = dir.join("web");
            if c.is_dir() {
                return c;
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let c = cwd.join("web");
        if c.is_dir() {
            return c;
        }
    }
    PathBuf::from("web")
}

fn assets_dir() -> PathBuf {
    web_dir()
        .parent()
        .map(|p| p.join("assets"))
        .unwrap_or_else(|| PathBuf::from("assets"))
}

/// IP local da interface de rede em uso. `connect` em UDP não envia pacotes: só consulta a
/// tabela de rotas. Tenta alvos privados também, para funcionar em redes sem internet.
pub fn local_ip() -> String {
    for target in ["8.8.8.8:80", "192.168.1.1:80", "192.168.0.1:80", "10.0.0.1:80", "172.16.0.1:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(a) = sock.local_addr() {
                    let ip = a.ip();
                    if !ip.is_unspecified() && !ip.is_loopback() {
                        return ip.to_string();
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn is_local_addr(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_local_addr(IpAddr::V4(v4));
            }
            let s = v6.segments();
            v6.is_loopback() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Só aceita conexões de loopback/rede privada (a menos que RUST_PRINT_ALLOW_PUBLIC=1).
async fn lan_only(ConnectInfo(addr): ConnectInfo<SocketAddr>, req: Request, next: Next) -> Response {
    if allow_public() || is_local_addr(addr.ip()) {
        next.run(req).await
    } else {
        (StatusCode::FORBIDDEN, "Acesso permitido apenas pela rede local.").into_response()
    }
}

pub fn apply_printer_config(app: &AppState) -> Result<(), anyhow::Error> {
    let guard = app.printer_name.read().unwrap_or_else(|e| e.into_inner());
    let name = guard.clone();
    drop(guard);
    printer::set_preferred_printer(name)
}

async fn query_status(ctx: &Ctx) -> Result<printer::PrinterStatus, String> {
    let mock = ctx.app.mock.load(Ordering::SeqCst);
    let app = ctx.app.clone();
    match tokio::task::spawn_blocking(move || {
        apply_printer_config(&app)?;
        printer::get_printer_status(mock)
    })
    .await
    {
        Ok(Ok(s)) => Ok(s),
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Arquivos estáticos (caminhos fixos: sem path traversal possível)
// ---------------------------------------------------------------------------

async fn serve_static(path: PathBuf, content_type: &'static str, fallback: &'static [u8]) -> Response {
    let bytes: Vec<u8> = match tokio::fs::read(&path).await {
        Ok(b) => b,
        Err(_) => fallback.to_vec(),
    };
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        bytes,
    )
        .into_response()
}

async fn index() -> Response {
    serve_static(web_dir().join("index.html"), "text/html; charset=utf-8", EMBED_INDEX.as_bytes()).await
}

async fn style() -> Response {
    serve_static(web_dir().join("style.css"), "text/css; charset=utf-8", EMBED_CSS.as_bytes()).await
}

async fn script() -> Response {
    serve_static(web_dir().join("app.js"), "application/javascript; charset=utf-8", EMBED_JS.as_bytes()).await
}

async fn logo() -> Response {
    serve_static(assets_dir().join("logo.png"), "image/png", EMBED_LOGO).await
}

async fn icon() -> Response {
    serve_static(assets_dir().join("icon.png"), "image/png", EMBED_ICON).await
}

async fn desktop_index() -> Response {
    serve_static(web_dir().join("desktop.html"), "text/html; charset=utf-8", EMBED_DESKTOP_HTML.as_bytes()).await
}

async fn desktop_style() -> Response {
    serve_static(web_dir().join("desktop.css"), "text/css; charset=utf-8", EMBED_DESKTOP_CSS.as_bytes()).await
}

async fn desktop_script() -> Response {
    serve_static(web_dir().join("desktop.js"), "application/javascript; charset=utf-8", EMBED_DESKTOP_JS.as_bytes()).await
}

// ---------------------------------------------------------------------------
// Endpoints de consulta
// ---------------------------------------------------------------------------

async fn api_status(State(ctx): State<Ctx>) -> Json<serde_json::Value> {
    let mock = ctx.app.mock.load(Ordering::SeqCst);
    let printer_json = match query_status(&ctx).await {
        Ok(p) => json!({ "name": p.name, "status": p.status, "mock": p.mock }),
        Err(msg) => {
            warn!("Falha ao consultar a impressora: {msg}");
            let name = ctx
                .app
                .printer_name
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
                .unwrap_or_else(|| "Impressora padrão".to_string());
            json!({ "name": name, "status": "UNKNOWN", "mock": mock, "message": msg })
        }
    };
    let local = local_ip();
    let cfg = config::get_settings();
    let effective = if let Some(fixed) = cfg.fixed_server_ip.filter(|s| !s.trim().is_empty()) {
        fixed
    } else {
        hotspot::get_effective_server_ip(&local)
    };

    Json(json!({
        "success": true,
        "server": {
            "running": true,
            "host": bind_host().to_string(),
            "port": ctx.app.port,
            "ip": effective,
            "local_ip": local,
        },
        "printer": printer_json,
        "uptime_secs": ctx.app.started_at.elapsed().as_secs(),
        "timestamp": now_iso(),
    }))
}

async fn api_fila(State(ctx): State<Ctx>) -> Response {
    let mock = ctx.app.mock.load(Ordering::SeqCst);
    let printer_status = query_status(&ctx)
        .await
        .map(|s| s.status)
        .unwrap_or_else(|_| "UNKNOWN".to_string());

    let app = ctx.app.clone();
    let res = tokio::task::spawn_blocking(move || {
        apply_printer_config(&app)?;
        printer::get_print_queue(mock)
    })
    .await;

    match res {
        Ok(Ok(items)) => {
            let total = items.len();
            Json(json!({
                "success": true,
                "printer_status": printer_status,
                "queue": items,
                "total": total,
            }))
            .into_response()
        }
        Ok(Err(e)) => queue_error(printer_status, e.to_string()),
        Err(e) => queue_error(printer_status, e.to_string()),
    }
}

fn queue_error(printer_status: String, message: String) -> Response {
    warn!("Falha ao consultar a fila: {message}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({
            "success": false,
            "message": message,
            "printer_status": printer_status,
            "queue": [],
            "total": 0,
        })),
    )
        .into_response()
}

async fn api_logs() -> Response {
    match tokio::task::spawn_blocking(storage::read_logs).await {
        Ok(Ok(mut logs)) => {
            logs.reverse(); // mais recentes primeiro
            logs.truncate(500);
            let total = logs.len();
            Json(json!({ "success": true, "logs": logs, "total": total })).into_response()
        }
        Ok(Err(e)) => logs_error(e.to_string()),
        Err(e) => logs_error(e.to_string()),
    }
}

fn logs_error(message: String) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "success": false, "message": message, "logs": [], "total": 0 })),
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// Endpoints de Administração / Desktop
// ---------------------------------------------------------------------------

#[derive(serde::Deserialize)]
struct HotspotReq {
    ssid: Option<String>,
    password: Option<String>,
}

async fn api_hotspot_status() -> Json<hotspot::HotspotStatus> {
    let hs = tokio::task::spawn_blocking(hotspot::get_hotspot_status)
        .await
        .unwrap_or_else(|_| hotspot::get_hotspot_status());
    Json(hs)
}

async fn api_hotspot_start(Json(req): Json<HotspotReq>) -> Response {
    let res = tokio::task::spawn_blocking(move || {
        hotspot::start_hotspot(req.ssid.as_deref(), req.password.as_deref())
    })
    .await;
    match res {
        Ok(Ok(msg)) => Json(json!({ "success": true, "message": msg })).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "message": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn api_hotspot_stop() -> Response {
    let res = tokio::task::spawn_blocking(hotspot::stop_hotspot).await;
    match res {
        Ok(Ok(msg)) => Json(json!({ "success": true, "message": msg })).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "message": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn api_hotspot_restart(Json(req): Json<HotspotReq>) -> Response {
    let res = tokio::task::spawn_blocking(move || {
        hotspot::restart_hotspot(req.ssid.as_deref(), req.password.as_deref())
    })
    .await;
    match res {
        Ok(Ok(msg)) => Json(json!({ "success": true, "message": msg })).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "message": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn api_printers(State(ctx): State<Ctx>) -> Response {
    let app = ctx.app.clone();
    let res = tokio::task::spawn_blocking(printer::list_system_printers).await;
    let selected = app.printer_name.read().unwrap_or_else(|e| e.into_inner()).clone();
    let mock = app.mock.load(Ordering::SeqCst);
    let cluster_printers = ctx.app.mesh.get_cluster_printers();
    let my_node = ctx.app.mesh.node_name();

    match res {
        Ok(Ok(printers)) => Json(json!({
            "success": true,
            "printers": printers,
            "cluster_printers": cluster_printers,
            "current_node": my_node,
            "selected": selected,
            "mock": mock
        }))
        .into_response(),
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "message": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "message": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(serde::Deserialize)]
struct SelectPrinterReq {
    printer: String,
}

async fn api_printers_select(
    State(ctx): State<Ctx>,
    Json(req): Json<SelectPrinterReq>,
) -> Response {
    let name = req.printer.trim().to_string();
    if let Err(e) = printer::set_preferred_printer(Some(name.clone())) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "message": e.to_string() })),
        )
            .into_response();
    }
    *ctx.app.printer_name.write().unwrap_or_else(|e| e.into_inner()) = Some(name.clone());
    let mut cfg = config::get_settings();
    cfg.printer_name = Some(name.clone());
    let _ = config::update_settings(cfg);
    Json(json!({ "success": true, "printer": name })).into_response()
}

async fn api_printers_mode(State(ctx): State<Ctx>) -> Response {
    let prev = ctx.app.mock.load(Ordering::SeqCst);
    let next = !prev;
    ctx.app.mock.store(next, Ordering::SeqCst);
    let mut cfg = config::get_settings();
    cfg.mock_mode = next;
    let _ = config::update_settings(cfg);
    Json(json!({ "success": true, "mock": next })).into_response()
}

async fn api_devices() -> Json<Vec<devices::ConnectedDevice>> {
    let dev = tokio::task::spawn_blocking(devices::get_connected_devices)
        .await
        .unwrap_or_default();
    Json(dev)
}

async fn api_interfaces() -> Json<Vec<net_info::NetworkInterfaceInfo>> {
    let ifaces = tokio::task::spawn_blocking(net_info::list_network_interfaces)
        .await
        .unwrap_or_default();
    Json(ifaces)
}

async fn api_get_settings() -> Json<config::AppSettings> {
    Json(config::get_settings())
}

async fn api_post_settings(Json(req): Json<config::AppSettings>) -> Response {
    match config::update_settings(req) {
        Ok(()) => Json(json!({ "success": true, "message": "Configurações salvas." })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "message": e.to_string() })),
        )
            .into_response(),
    }
}

async fn api_qrcode_server(State(ctx): State<Ctx>) -> Response {
    let ip = local_ip();
    let cfg = config::get_settings();
    let effective = if let Some(fixed) = cfg.fixed_server_ip.filter(|s| !s.trim().is_empty()) {
        fixed
    } else {
        hotspot::get_effective_server_ip(&ip)
    };
    let url = format!("http://{effective}:{}", ctx.app.port);
    match qrcode_gen::generate_svg_qr(&url) {
        Ok(svg) => (
            [
                (header::CONTENT_TYPE, "image/svg+xml; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            svg,
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn api_qrcode_wifi() -> Response {
    let hs = hotspot::get_hotspot_status();
    let cfg = config::get_settings();
    let ssid = if !hs.ssid.is_empty() { hs.ssid } else { cfg.hotspot_ssid };
    let pass = hs.passphrase.unwrap_or(cfg.hotspot_password);
    match qrcode_gen::generate_wifi_svg(&ssid, &pass) {
        Ok(svg) => (
            [
                (header::CONTENT_TYPE, "image/svg+xml; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            svg,
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

// ---------------------------------------------------------------------------
// POST /api/imprimir
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct PrintResponse {
    success: bool,
    message: String,
    filename: Option<String>,
    job_id: Option<String>,
    status: String,
}

struct PrintFail {
    http: StatusCode,
    message: String,
    filename: Option<String>,
}

impl PrintFail {
    fn new(http: StatusCode, message: impl Into<String>, filename: Option<String>) -> Self {
        Self {
            http,
            message: message.into(),
            filename,
        }
    }
}

impl IntoResponse for PrintFail {
    fn into_response(self) -> Response {
        (
            self.http,
            Json(PrintResponse {
                success: false,
                message: self.message,
                filename: self.filename,
                job_id: None,
                status: "ERROR".to_string(),
            }),
        )
            .into_response()
    }
}

/// Remove o arquivo temporário ao ser descartado, a menos que seja "desarmado".
struct TempFile {
    path: PathBuf,
    armed: bool,
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

struct SavedFile {
    temp: TempFile,
    filename: String,
}

/// Nome apenas para exibição/log: remove diretórios, caracteres de controle e limita o tamanho.
/// Nunca é usado como caminho em disco.
fn sanitize_filename(raw: &str) -> String {
    let base = raw.rsplit(|c: char| c == '/' || c == '\\').next().unwrap_or("");
    let cleaned: String = base.chars().filter(|c| !c.is_control()).collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.chars().count() <= 150 {
        return cleaned;
    }
    match extension_of(&cleaned) {
        Some(ext) => {
            let stem: String = cleaned.chars().take(140).collect();
            format!("{stem}.{ext}")
        }
        None => cleaned.chars().take(150).collect(),
    }
}

fn extension_of(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
}

fn validate_magic(ext: &str, head: &[u8]) -> bool {
    match ext {
        "pdf" => head.starts_with(b"%PDF-"),
        "png" => head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
        "jpg" | "jpeg" => head.starts_with(&[0xFF, 0xD8, 0xFF]),
        "bmp" => head.starts_with(b"BM"),
        "txt" => true,
        _ => false,
    }
}

async fn receive_file(ctx: &Ctx, mut field: Field<'_>) -> Result<SavedFile, PrintFail> {
    let raw_name = field.file_name().unwrap_or("").to_string();
    let filename = sanitize_filename(&raw_name);
    let named = |status: StatusCode, msg: String| PrintFail::new(status, msg, Some(filename.clone()));

    if filename.is_empty() {
        return Err(PrintFail::new(StatusCode::BAD_REQUEST, "Arquivo sem nome.", None));
    }
    let ext = match extension_of(&filename) {
        Some(e) if ALLOWED_EXTENSIONS.contains(&e.as_str()) => e,
        Some(e) => {
            return Err(named(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                format!(
                    "Tipo de arquivo não suportado (.{e}). Permitidos: {}.",
                    ALLOWED_EXTENSIONS.join(", ")
                ),
            ))
        }
        None => {
            return Err(named(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "O arquivo não possui extensão.".to_string(),
            ))
        }
    };

    let dir = storage::get_temp_dir();
    tokio::fs::create_dir_all(&dir).await.map_err(|e| {
        named(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Falha ao preparar a pasta temporária: {e}"),
        )
    })?;

    // Nome temporário gerado pelo servidor; o nome do cliente nunca vira caminho.
    let path = dir.join(format!("upload-{}.{}", Uuid::new_v4().simple(), ext));
    let mut temp = TempFile {
        path: path.clone(),
        armed: false,
    };
    let mut f = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .await
        .map_err(|e| {
            named(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Falha ao criar arquivo temporário: {e}"),
            )
        })?;
    temp.armed = true;

    let mut head: Vec<u8> = Vec::with_capacity(16);
    let mut total: u64 = 0;
    loop {
        let chunk = field
            .chunk()
            .await
            .map_err(|e| named(e.status(), "Falha ao receber o arquivo (limite de tamanho excedido ou conexão interrompida).".to_string()))?;
        let Some(chunk) = chunk else { break };
        total += chunk.len() as u64;
        if total > ctx.max_upload {
            return Err(named(
                StatusCode::PAYLOAD_TOO_LARGE,
                format!("Arquivo acima do limite de {} MB.", ctx.max_upload / (1024 * 1024)),
            ));
        }
        if head.len() < 16 {
            let need = 16 - head.len();
            head.extend_from_slice(&chunk[..chunk.len().min(need)]);
        }
        if ext == "txt" && chunk.contains(&0u8) {
            return Err(named(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Arquivo de texto inválido (contém dados binários).".to_string(),
            ));
        }
        f.write_all(&chunk).await.map_err(|e| {
            named(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Falha ao gravar arquivo temporário: {e}"),
            )
        })?;
    }
    let _ = f.flush().await;
    drop(f);

    if total == 0 {
        return Err(named(StatusCode::BAD_REQUEST, "Arquivo vazio.".to_string()));
    }
    if !validate_magic(&ext, &head) {
        return Err(named(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            format!("O conteúdo do arquivo não corresponde à extensão .{ext}."),
        ));
    }

    Ok(SavedFile { temp, filename })
}

async fn log_entry(filename: &str, modified: &str, result: &str, error: Option<String>) {
    let entry = storage::LogEntry {
        filename: filename.to_string(),
        file_modified_at: modified.to_string(),
        printed_at: now_iso(),
        result: result.to_string(),
        error,
    };
    match tokio::task::spawn_blocking(move || storage::append_log(&entry)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => warn!("Falha ao gravar log: {e}"),
        Err(e) => warn!("Falha ao gravar log: {e}"),
    }
}

async fn log_failure(f: &PrintFail) {
    if let Some(name) = &f.filename {
        log_entry(name, &now_iso(), "ERROR", Some(f.message.clone())).await;
    }
}

async fn reject(filename: &str, modified: &str, http: StatusCode, msg: String) -> PrintFail {
    log_entry(filename, modified, "ERROR", Some(msg.clone())).await;
    PrintFail::new(http, msg, Some(filename.to_string()))
}

async fn resolve_modified(path: &Path, last_modified_ms: Option<i64>) -> String {
    if let Some(ms) = last_modified_ms {
        if ms > 0 && ms < Utc::now().timestamp_millis() + 86_400_000 {
            if let Some(dt) = Utc.timestamp_millis_opt(ms).single() {
                return dt.to_rfc3339_opts(SecondsFormat::Secs, true);
            }
        }
    }
    tokio::fs::metadata(path)
        .await
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| DateTime::<Utc>::from(t).to_rfc3339_opts(SecondsFormat::Secs, true))
        .unwrap_or_else(now_iso)
}

async fn remove_with_retries(path: &Path) {
    for attempt in 0..15 {
        match tokio::fs::remove_file(path).await {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => {
                if attempt == 14 {
                    warn!("Não foi possível remover {}: {e}", path.display());
                } else {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
            }
        }
    }
}

/// Só exclui o arquivo depois que o spooler terminou de receber os dados do trabalho.
/// Se isso não for confirmado (timeout/shutdown), o arquivo fica para `clean_orphaned_files`.
async fn release_and_remove(path: PathBuf, job_id: String, mock: bool, token: CancellationToken) {
    let deadline = Instant::now() + Duration::from_secs(600);
    let mut released = false;
    while !token.is_cancelled() && Instant::now() < deadline {
        let id = job_id.clone();
        let ok = tokio::task::spawn_blocking(move || {
            printer::wait_job_released(&id, mock, Duration::from_secs(4))
        })
        .await
        .unwrap_or(false);
        if ok {
            released = true;
            break;
        }
    }
    if released {
        remove_with_retries(&path).await;
    } else {
        warn!(
            "Trabalho {job_id} ainda dependia de {}; arquivo mantido para limpeza posterior.",
            path.display()
        );
    }
}

async fn api_imprimir(
    State(ctx): State<Ctx>,
    mut multipart: Multipart,
) -> Result<Json<PrintResponse>, PrintFail> {
    let mut saved: Option<SavedFile> = None;
    let mut last_modified_ms: Option<i64> = None;
    let mut _target_node: Option<String> = None;
    let mut device_sender: Option<String> = None;

    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) => {
                return Err(PrintFail::new(
                    e.status(),
                    "Requisição multipart inválida ou acima do limite de tamanho.",
                    saved.as_ref().map(|s| s.filename.clone()),
                ))
            }
        };
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" if saved.is_none() => match receive_file(&ctx, field).await {
                Ok(s) => saved = Some(s),
                Err(f) => {
                    log_failure(&f).await;
                    return Err(f);
                }
            },
            "last_modified" | "lastModified" => {
                if let Ok(t) = field.text().await {
                    last_modified_ms = t.trim().parse::<i64>().ok();
                }
            }
            "target_node" => {
                if let Ok(t) = field.text().await {
                    let s = t.trim().to_string();
                    if !s.is_empty() {
                        _target_node = Some(s);
                    }
                }
            }
            "device_sender" => {
                if let Ok(t) = field.text().await {
                    let s = t.trim().to_string();
                    if !s.is_empty() {
                        device_sender = Some(s);
                    }
                }
            }
            _ => {}
        }
    }

    let SavedFile { mut temp, filename } = match saved {
        Some(s) => s,
        None => {
            return Err(PrintFail::new(
                StatusCode::BAD_REQUEST,
                "Campo 'file' não enviado (use multipart/form-data).",
                None,
            ))
        }
    };
    let modified = resolve_modified(&temp.path, last_modified_ms).await;
    let mock = ctx.app.mock.load(Ordering::SeqCst);

    // 1) Status real da impressora (nunca simula sucesso se estiver offline).
    let status = match query_status(&ctx).await {
        Ok(s) => s,
        Err(e) => {
            return Err(reject(
                &filename,
                &modified,
                StatusCode::SERVICE_UNAVAILABLE,
                format!("Falha ao consultar a impressora: {e}"),
            )
            .await)
        }
    };
    if status.status != "ONLINE" {
        let msg = if status.status == "OFFLINE" {
            "Impressora offline.".to_string()
        } else {
            format!("Impressora indisponível (status {}). Verifique a impressora, o spooler/CUPS e a conexão.", status.status)
        };
        return Err(reject(&filename, &modified, StatusCode::SERVICE_UNAVAILABLE, msg).await);
    }

    // 2) Envio ao spooler/CUPS fora do runtime assíncrono.
    let path = temp.path.clone();
    let name_for_print = filename.clone();
    let app = ctx.app.clone();
    let result = tokio::task::spawn_blocking(move || {
        apply_printer_config(&app)?;
        printer::print_file(&path, &name_for_print, mock)
    })
    .await;

    let job_id = match result {
        Ok(Ok(id)) => id,
        Ok(Err(e)) => {
            // O aplicativo de impressão pode ainda estar com o arquivo aberto: exclusão adiada.
            temp.armed = false;
            let p = temp.path.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(90)).await;
                remove_with_retries(&p).await;
            });
            return Err(reject(
                &filename,
                &modified,
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Falha ao enviar para impressão: {e}"),
            )
            .await);
        }
        Err(e) => {
            return Err(reject(
                &filename,
                &modified,
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Falha interna ao imprimir: {e}"),
            )
            .await)
        }
    };

    // 3) Log com identificação de dispositivo e nó de origem
    temp.armed = false;
    let logged_name = if let Some(sender) = device_sender {
        format!("{filename} (De: {sender})")
    } else {
        filename.clone()
    };
    log_entry(&logged_name, &modified, if mock { "MOCK" } else { "SUCCESS" }, None).await;

    // 4) Exclusão do temporário só após o spooler liberar o arquivo.
    tokio::spawn(release_and_remove(
        temp.path.clone(),
        job_id.clone(),
        mock,
        ctx.shutdown.clone(),
    ));

    let message = if mock {
        "Arquivo recebido em modo MOCK (simulação). Nenhuma impressão física foi realizada."
    } else {
        "Arquivo enviado para impressão."
    };
    Ok(Json(PrintResponse {
        success: true,
        message: message.to_string(),
        filename: Some(filename),
        job_id: Some(job_id),
        status: "QUEUED".to_string(),
    }))
}

// ---------------------------------------------------------------------------
// Execução
// ---------------------------------------------------------------------------

pub async fn run_server(
    state: AppState,
    shutdown: CancellationToken,
) -> Result<(), anyhow::Error> {
    tokio::task::spawn_blocking(storage::initialize_storage).await??;
    if let Ok(Ok(n)) = tokio::task::spawn_blocking(storage::clean_orphaned_files).await {
        if n > 0 {
            info!("{n} arquivo(s) temporário(s) órfão(s) removido(s).");
        }
    }

    let port = state.port;
    let max_upload = max_upload_bytes();
    let ctx = Ctx {
        app: state,
        shutdown: shutdown.clone(),
        max_upload,
    };

    let body_limit = (max_upload as usize).saturating_add(256 * 1024);
    let app = Router::new()
        .route("/", get(index))
        .route("/style.css", get(style))
        .route("/app.js", get(script))
        .route("/desktop", get(desktop_index))
        .route("/desktop/style.css", get(desktop_style))
        .route("/desktop/app.js", get(desktop_script))
        .route("/assets/logo.png", get(logo))
        .route("/assets/icon.png", get(icon))
        .route("/api/status", get(api_status))
        .route("/api/fila", get(api_fila))
        .route("/api/logs", get(api_logs))
        .route("/api/imprimir", post(api_imprimir))
        .route("/api/hotspot/status", get(api_hotspot_status))
        .route("/api/hotspot/start", post(api_hotspot_start))
        .route("/api/hotspot/stop", post(api_hotspot_stop))
        .route("/api/hotspot/restart", post(api_hotspot_restart))
        .route("/api/printers", get(api_printers))
        .route("/api/printers/select", post(api_printers_select))
        .route("/api/printers/mode", post(api_printers_mode))
        .route("/api/devices", get(api_devices))
        .route("/api/interfaces", get(api_interfaces))
        .route("/api/settings", get(api_get_settings).post(api_post_settings))
        .route("/api/qrcode/server", get(api_qrcode_server))
        .route("/api/qrcode/wifi", get(api_qrcode_wifi))
        .layer(DefaultBodyLimit::max(body_limit))
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn(lan_only))
        .with_state(ctx);

    // Limpeza periódica de órfãos.
    let sd = shutdown.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = sd.cancelled() => break,
                _ = tokio::time::sleep(Duration::from_secs(1800)) => {
                    match tokio::task::spawn_blocking(storage::clean_orphaned_files).await {
                        Ok(Ok(n)) if n > 0 => info!("{n} arquivo(s) temporário(s) órfão(s) removido(s)."),
                        Ok(Err(e)) => warn!("Falha na limpeza de órfãos: {e}"),
                        _ => {}
                    }
                }
            }
        }
    });

    let addr = SocketAddr::new(bind_host(), port);
    let listener = tokio::net::TcpListener::bind(addr).await.with_context(|| {
        format!("Não foi possível escutar em {addr} (porta em uso ou sem permissão)")
    })?;
    info!("Servidor HTTP escutando em http://{addr}");

    let sd = shutdown.clone();
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move { sd.cancelled().await })
    .await
    .context("Falha no servidor HTTP")?;

    info!("Servidor HTTP encerrado.");
    Ok(())
}
