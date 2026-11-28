//! Módulo de impressão do Rust Print Server.
//!
//! - Windows: spooler real via PowerShell (Win32_Printer / Get-PrintJob / PrintTo). Os scripts são
//!   constantes; nome da impressora e arquivo são passados por variáveis de ambiente (sem interpolação).
//! - Linux/Armbian: CUPS via `lpstat` e `lp` (sem shell; argumentos separados).
//! - MOCK: simulação em memória, sem executar nenhum comando de impressão.

use anyhow::{anyhow, bail};
use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct PrinterInfo {
    pub name: String,
    pub is_default: bool,
    pub port: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrinterStatus {
    pub name: String,
    pub status: String,
    pub mock: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueueItem {
    pub id: String,
    pub filename: String,
    pub status: String,
    pub submitted_at: String,
}

struct MockJob {
    id: String,
    filename: String,
    submitted_at: String,
    created: Instant,
}

#[derive(Clone)]
struct JobMeta {
    id: String,
    filename: String,
    submitted_at: String,
}

static PREFERRED_PRINTER: RwLock<Option<String>> = RwLock::new(None);
static PRINT_LOCK: Mutex<()> = Mutex::new(());
static MOCK_JOBS: Mutex<Vec<MockJob>> = Mutex::new(Vec::new());
static MOCK_COUNTER: AtomicU64 = AtomicU64::new(1);
static JOB_REGISTRY: Mutex<Vec<JobMeta>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

// ---------------------------------------------------------------------------
// Configuração
// ---------------------------------------------------------------------------

/// Define a impressora preferida (None = padrão do sistema). Valida o nome.
pub fn set_preferred_printer(name: Option<String>) -> Result<(), anyhow::Error> {
    let cleaned = match name {
        Some(n) => {
            let t = n.trim().to_string();
            if t.is_empty() {
                None
            } else {
                if t.chars().count() > 200 || t.chars().any(|c| c.is_control()) || t.starts_with('-') {
                    bail!("Nome de impressora inválido.");
                }
                Some(t)
            }
        }
        None => None,
    };
    *PREFERRED_PRINTER.write().unwrap_or_else(|e| e.into_inner()) = cleaned;
    Ok(())
}

fn preferred_printer() -> Option<String> {
    PREFERRED_PRINTER
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn register_job(id: &str, filename: &str, submitted_at: &str) {
    let mut r = lock(&JOB_REGISTRY);
    r.retain(|m| m.id != id);
    r.push(JobMeta {
        id: id.to_string(),
        filename: filename.to_string(),
        submitted_at: submitted_at.to_string(),
    });
    if r.len() > 200 {
        r.remove(0);
    }
}

fn lookup_job(id: &str) -> Option<JobMeta> {
    lock(&JOB_REGISTRY).iter().find(|m| m.id == id).cloned()
}

// ---------------------------------------------------------------------------
// API pública
// ---------------------------------------------------------------------------

pub fn list_system_printers() -> Result<Vec<PrinterInfo>, anyhow::Error> {
    platform::list_printers()
}

pub fn get_printer_status(mock: bool) -> Result<PrinterStatus, anyhow::Error> {
    if mock {
        return Ok(PrinterStatus {
            name: "Impressora simulada (MOCK)".to_string(),
            status: "ONLINE".to_string(),
            mock: true,
        });
    }
    let mut s = platform::printer_status(preferred_printer())?;
    // Contrato HTTP: somente ONLINE, OFFLINE ou UNKNOWN (erros de hardware => UNKNOWN).
    if s.status != "ONLINE" && s.status != "OFFLINE" {
        s.status = "UNKNOWN".to_string();
    }
    Ok(s)
}

pub fn get_print_queue(mock: bool) -> Result<Vec<QueueItem>, anyhow::Error> {
    if mock {
        return Ok(mock_queue());
    }
    let mut items = platform::print_queue(preferred_printer())?;
    for it in items.iter_mut() {
        it.status = public_job_status(&it.status).to_string();
        if let Some(m) = lookup_job(&it.id) {
            it.filename = m.filename;
            it.submitted_at = m.submitted_at;
        }
        if it.submitted_at.is_empty() {
            it.submitted_at = now_iso();
        }
    }
    Ok(items)
}

/// Converte estados internos do spooler para o contrato HTTP.
fn public_job_status(raw: &str) -> &'static str {
    match raw {
        "QUEUED" | "SPOOLING" | "PAUSED" => "QUEUED",
        "PRINTING" => "PRINTING",
        "COMPLETED" => "COMPLETED",
        "ERROR" | "OFFLINE" => "ERROR",
        _ => "UNKNOWN",
    }
}

/// Envia o arquivo ao spooler/CUPS e retorna o identificador do trabalho.
/// Retornar Ok significa "aceito pelo spooler", não "impresso fisicamente".
/// Não remove o arquivo: use `wait_job_released` antes de excluí-lo.
pub fn print_file(path: &Path, filename: &str, mock: bool) -> Result<String, anyhow::Error> {
    if !path.is_file() {
        bail!("Arquivo temporário não encontrado para impressão.");
    }
    let submitted_at = now_iso();

    if mock {
        let n = MOCK_COUNTER.fetch_add(1, Ordering::SeqCst);
        let id = format!("MOCK-{n}");
        lock(&MOCK_JOBS).push(MockJob {
            id: id.clone(),
            filename: filename.to_string(),
            submitted_at,
            created: Instant::now(),
        });
        return Ok(id);
    }

    // Serializa envios reais: a detecção do job id (Windows) compara a fila antes/depois.
    let _guard = lock(&PRINT_LOCK);
    let id = platform::print(path, filename, preferred_printer())?;
    register_job(&id, filename, &submitted_at);
    Ok(id)
}

/// Bloqueante. Retorna true quando o trabalho não depende mais do arquivo de origem:
/// o spooler terminou de receber os dados (job não está mais em SPOOLING ou já saiu da fila).
/// No CUPS o `lp` copia o arquivo para o spool antes de retornar.
pub fn wait_job_released(job_id: &str, mock: bool, timeout: Duration) -> bool {
    if mock || cfg!(unix) {
        return true;
    }
    let start = Instant::now();
    loop {
        if let Ok(queue) = platform::print_queue(preferred_printer()) {
            match queue.iter().find(|i| i.id == job_id) {
                None => return true,
                Some(i) if i.status != "SPOOLING" => return true,
                _ => {}
            }
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

// ---------------------------------------------------------------------------
// MOCK
// ---------------------------------------------------------------------------

fn mock_queue() -> Vec<QueueItem> {
    let mut jobs = lock(&MOCK_JOBS);
    jobs.retain(|j| j.created.elapsed() < Duration::from_secs(20));
    jobs.iter()
        .map(|j| QueueItem {
            id: j.id.clone(),
            filename: j.filename.clone(),
            status: if j.created.elapsed() < Duration::from_secs(3) {
                "QUEUED".to_string()
            } else if j.created.elapsed() < Duration::from_secs(12) {
                "PRINTING".to_string()
            } else {
                "COMPLETED".to_string()
            },
            submitted_at: j.submitted_at.clone(),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Execução de comandos com timeout (sem shell)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
struct CmdOutput {
    success: bool,
    stdout: String,
    stderr: String,
}

fn run_command(mut cmd: Command, timeout: Duration) -> Result<CmdOutput, anyhow::Error> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow!("Comando '{program}' não encontrado: recurso de impressão não instalado ou inacessível.")
        } else {
            anyhow!("Falha ao executar '{program}': {e}")
        }
    })?;

    let mut stdout = child.stdout.take().ok_or_else(|| anyhow!("stdout indisponível"))?;
    let mut stderr = child.stderr.take().ok_or_else(|| anyhow!("stderr indisponível"))?;
    let (tx_o, rx_o) = mpsc::channel::<Vec<u8>>();
    let (tx_e, rx_e) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = stdout.read_to_end(&mut b);
        let _ = tx_o.send(b);
    });
    std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = stderr.read_to_end(&mut b);
        let _ = tx_e.send(b);
    });

    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Tempo esgotado ao executar '{program}'.");
        }
        std::thread::sleep(Duration::from_millis(40));
    };

    let out = rx_o.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    let err = rx_e.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    Ok(CmdOutput {
        success: status.success(),
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
    })
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod platform {
    use super::*;
    use serde_json::Value;

    /// Verifica a impressora de verdade: flag "usar offline", estado do spooler, erros detectados
    /// e, para portas TCP/IP, conectividade real com o equipamento.
    const STATUS_SCRIPT: &str = r##"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
try {
    $want = $env:RPS_PRINTER
    $all = @(Get-CimInstance -ClassName Win32_Printer)
    $p = $null
    if ($want) {
        $p = $all | Where-Object { $_.Name -eq $want } | Select-Object -First 1
    } else {
        $p = $all | Where-Object { $_.Default -eq $true } | Select-Object -First 1
    }
    if (-not $p) {
        Write-Output (@{ found = $false } | ConvertTo-Json -Compress)
        exit 0
    }
    $reach = $true
    try {
        if ($p.PortName) {
            $flt = "Name='" + ($p.PortName -replace "'", "''") + "'"
            $port = Get-CimInstance -ClassName Win32_TCPIPPrinterPort -Filter $flt -ErrorAction SilentlyContinue
            if ($port -and $port.HostAddress) {
                $c = New-Object System.Net.Sockets.TcpClient
                try {
                    $iar = $c.BeginConnect([string]$port.HostAddress, [int]$port.PortNumber, $null, $null)
                    $ok = $iar.AsyncWaitHandle.WaitOne(2500, $false)
                    if ($ok) { try { $c.EndConnect($iar) } catch { $ok = $false } }
                    $reach = [bool]$ok
                } finally { $c.Close() }
            }
        }
    } catch { }
    $o = @{
        found = $true
        name = [string]$p.Name
        workOffline = [bool]$p.WorkOffline
        status = [int]$p.PrinterStatus
        extended = [int]$p.ExtendedPrinterStatus
        errorState = [int]$p.DetectedErrorState
        reachable = $reach
    }
    Write-Output ($o | ConvertTo-Json -Compress)
} catch {
    Write-Output (@{ error = $_.Exception.Message } | ConvertTo-Json -Compress)
    exit 1
}
"##;

    const LIST_SCRIPT: &str = r##"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
try {
    $printers = @(Get-CimInstance -ClassName Win32_Printer | ForEach-Object {
        [pscustomobject]@{
            name = [string]$_.Name
            is_default = [bool]$_.Default
            port = [string]$_.PortName
            status = if ($_.WorkOffline) { "OFFLINE" } else { "ONLINE" }
        }
    })
    Write-Output (ConvertTo-Json -InputObject $printers -Compress)
} catch {
    Write-Output (@{ error = $_.Exception.Message } | ConvertTo-Json -Compress)
    exit 1
}
"##;

    const QUEUE_SCRIPT: &str = r##"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
try {
    $want = $env:RPS_PRINTER
    if (-not $want) {
        $d = Get-CimInstance -ClassName Win32_Printer | Where-Object { $_.Default -eq $true } | Select-Object -First 1
        if ($d) { $want = [string]$d.Name }
    }
    if (-not $want) {
        Write-Output '[]'
        exit 0
    }
    $jobs = @(Get-PrintJob -PrinterName $want | ForEach-Object {
        $sub = ''
        if ($_.SubmittedTime) { $sub = $_.SubmittedTime.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ') }
        [pscustomobject]@{
            id = [string]$_.Id
            document = [string]$_.DocumentName
            status = [string]$_.JobStatus
            submitted = $sub
        }
    })
    Write-Output (ConvertTo-Json -InputObject $jobs -Compress)
} catch {
    Write-Output (@{ error = $_.Exception.Message } | ConvertTo-Json -Compress)
    exit 1
}
"##;

    /// Imprime via verbo "PrintTo" do Windows (aplicativo associado ao tipo de arquivo) ou
    /// Out-Printer (txt) e descobre o id do job comparando a fila antes/depois.
    const PRINT_SCRIPT: &str = r##"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
try {
    $file = $env:RPS_FILE
    $want = $env:RPS_PRINTER
    if (-not $file -or -not (Test-Path -LiteralPath $file -PathType Leaf)) { throw 'Arquivo para impressao nao encontrado.' }
    if (-not $want) {
        $d = Get-CimInstance -ClassName Win32_Printer | Where-Object { $_.Default -eq $true } | Select-Object -First 1
        if ($d) { $want = [string]$d.Name }
    }
    if (-not $want) { throw 'Nenhuma impressora padrao configurada.' }
    $before = @(Get-PrintJob -PrinterName $want | ForEach-Object { [string]$_.Id })
    $ext = [System.IO.Path]::GetExtension($file).ToLowerInvariant()
    if ($ext -eq '.txt') {
        Get-Content -LiteralPath $file -Raw -Encoding UTF8 | Out-Printer -Name $want
    } else {
        Start-Process -FilePath $file -Verb PrintTo -ArgumentList ('"' + $want + '"') -WindowStyle Hidden
    }
    $newId = $null
    for ($i = 0; $i -lt 120; $i++) {
        Start-Sleep -Milliseconds 250
        $now = @(Get-PrintJob -PrinterName $want | ForEach-Object { [string]$_.Id })
        $diff = @($now | Where-Object { $before -notcontains $_ })
        if ($diff.Count -gt 0) { $newId = $diff[$diff.Count - 1]; break }
    }
    Write-Output (@{ jobId = $newId } | ConvertTo-Json -Compress)
} catch {
    Write-Output (@{ error = $_.Exception.Message } | ConvertTo-Json -Compress)
    exit 1
}
"##;

    fn powershell_exe() -> String {
        if let Some(root) = std::env::var_os("SystemRoot") {
            let p = std::path::PathBuf::from(root)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe");
            if p.is_file() {
                return p.to_string_lossy().into_owned();
            }
        }
        "powershell.exe".to_string()
    }

    fn run_ps(
        script: &str,
        printer: Option<&str>,
        file: Option<&Path>,
        timeout: Duration,
    ) -> Result<Value, anyhow::Error> {
        let script_path =
            std::env::temp_dir().join(format!("rps-{}.ps1", uuid::Uuid::new_v4().simple()));
        let mut bytes: Vec<u8> = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(script.as_bytes());
        std::fs::write(&script_path, &bytes)?;

        let mut cmd = Command::new(powershell_exe());
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path);
        cmd.env("RPS_PRINTER", printer.unwrap_or(""));
        if let Some(f) = file {
            cmd.env("RPS_FILE", f);
        }
        let res = run_command(cmd, timeout);
        let _ = std::fs::remove_file(&script_path);
        let out = res?;

        let text = out.stdout.trim_start_matches('\u{feff}').trim().to_string();
        if text.is_empty() {
            let e = out.stderr.trim();
            if e.is_empty() {
                bail!("O PowerShell não retornou dados.");
            }
            bail!("Falha no PowerShell: {e}");
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| anyhow!("Resposta inválida do PowerShell: {e}"))?;
        if let Some(msg) = v.get("error").and_then(|e| e.as_str()) {
            bail!("{msg}");
        }
        Ok(v)
    }

    pub fn printer_status(wanted: Option<String>) -> Result<PrinterStatus, anyhow::Error> {
        let v = run_ps(STATUS_SCRIPT, wanted.as_deref(), None, Duration::from_secs(25))?;
        if !v.get("found").and_then(Value::as_bool).unwrap_or(false) {
            return Ok(PrinterStatus {
                name: wanted.unwrap_or_else(|| "Nenhuma impressora padrão".to_string()),
                status: "OFFLINE".to_string(),
                mock: false,
            });
        }
        let name = v["name"].as_str().unwrap_or("").to_string();
        let work_offline = v["workOffline"].as_bool().unwrap_or(false);
        let reachable = v["reachable"].as_bool().unwrap_or(true);
        let status = v["status"].as_i64().unwrap_or(0);
        let ext = v["extended"].as_i64().unwrap_or(0);
        let err = v["errorState"].as_i64().unwrap_or(0);

        // PrinterStatus: 6 = stopped printing, 7 = offline
        // Extended: 7 offline, 8 paused, 9 error, 11 not available, 16 pending deletion
        // DetectedErrorState: 4 no paper, 6 no toner, 7 door open, 8 jammed, 9 offline,
        //                     10 service requested, 11 output bin full
        let s = if work_offline || !reachable || status == 7 || ext == 7 || ext == 11 || err == 9 {
            "OFFLINE"
        } else if matches!(err, 4 | 6 | 7 | 8 | 10 | 11) || status == 6 || matches!(ext, 8 | 9 | 16) {
            "ERROR"
        } else {
            "ONLINE"
        };
        Ok(PrinterStatus {
            name,
            status: s.to_string(),
            mock: false,
        })
    }

    fn map_job_status(raw: &str) -> &'static str {
        let l = raw.to_lowercase();
        if l.contains("error") || l.contains("blocked") || l.contains("paperout") || l.contains("intervention") {
            "ERROR"
        } else if l.contains("spooling") {
            "SPOOLING"
        } else if l.contains("deleting") || l.contains("deleted") {
            "CANCELING"
        } else if l.contains("paused") {
            "PAUSED"
        } else if l.contains("offline") {
            "OFFLINE"
        } else if l.contains("complete") || l.contains("printed") {
            "COMPLETED"
        } else if l.contains("printing") {
            "PRINTING"
        } else {
            "QUEUED"
        }
    }

    pub fn print_queue(wanted: Option<String>) -> Result<Vec<QueueItem>, anyhow::Error> {
        let v = run_ps(QUEUE_SCRIPT, wanted.as_deref(), None, Duration::from_secs(25))?;
        let arr = v
            .as_array()
            .ok_or_else(|| anyhow!("Resposta inesperada ao consultar a fila do spooler."))?;
        Ok(arr
            .iter()
            .map(|j| QueueItem {
                id: j["id"].as_str().unwrap_or("").to_string(),
                filename: j["document"].as_str().unwrap_or("").to_string(),
                status: map_job_status(j["status"].as_str().unwrap_or("")).to_string(),
                submitted_at: j["submitted"].as_str().unwrap_or("").to_string(),
            })
            .filter(|i| !i.id.is_empty())
            .collect())
    }

    pub fn print(
        path: &Path,
        _filename: &str,
        preferred: Option<String>,
    ) -> Result<String, anyhow::Error> {
        let v = run_ps(PRINT_SCRIPT, preferred.as_deref(), Some(path), Duration::from_secs(90))?;
        match v.get("jobId").and_then(|j| j.as_str()) {
            Some(id) if !id.trim().is_empty() => Ok(id.trim().to_string()),
            _ => bail!(
                "O Windows não registrou o trabalho no spooler. Verifique se há um aplicativo padrão \
                 com suporte a impressão (verbo PrintTo) para este tipo de arquivo."
            ),
        }
    }

    pub fn list_printers() -> Result<Vec<PrinterInfo>, anyhow::Error> {
        let v = run_ps(LIST_SCRIPT, None, None, Duration::from_secs(25))?;
        let arr = v
            .as_array()
            .ok_or_else(|| anyhow!("Resposta inesperada ao listar impressoras."))?;
        Ok(arr
            .iter()
            .map(|p| PrinterInfo {
                name: p["name"].as_str().unwrap_or("").to_string(),
                is_default: p["is_default"].as_bool().unwrap_or(false),
                port: p["port"].as_str().unwrap_or("").to_string(),
                status: p["status"].as_str().unwrap_or("ONLINE").to_string(),
            })
            .filter(|p| !p.name.is_empty())
            .collect())
    }
}

// ---------------------------------------------------------------------------
// Linux / Armbian / Unix (CUPS)
// ---------------------------------------------------------------------------

#[cfg(unix)]
mod platform {
    use super::*;
    use chrono::{Local, NaiveDateTime, TimeZone};
    use std::net::{TcpStream, ToSocketAddrs};

    fn cups(program: &str, args: &[&str]) -> Result<CmdOutput, anyhow::Error> {
        let mut cmd = Command::new(program);
        cmd.args(args).env("LC_ALL", "C").env("LANG", "C");
        run_command(cmd, Duration::from_secs(15))
    }

    fn scheduler_check() -> Result<(), anyhow::Error> {
        let out = cups("lpstat", &["-r"])?;
        let text = format!("{}{}", out.stdout, out.stderr).to_lowercase();
        if !out.success || text.contains("not running") || text.contains("not responding") {
            bail!("O CUPS não está em execução ou não está acessível.");
        }
        Ok(())
    }

    fn resolve_printer(preferred: Option<String>) -> Result<String, anyhow::Error> {
        scheduler_check()?;
        if let Some(n) = preferred {
            return Ok(n);
        }
        let out = cups("lpstat", &["-d"])?;
        out.stdout
            .split(':')
            .nth(1)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("Nenhuma impressora padrão configurada no CUPS."))
    }

    fn parse_host_port(uri: &str) -> Option<(String, u16)> {
        let (scheme, rest) = uri.split_once("://")?;
        let default_port: u16 = match scheme {
            "socket" => 9100,
            "ipp" | "ipps" => 631,
            "http" => 80,
            "https" => 443,
            "lpd" => 515,
            _ => return None,
        };
        let authority = rest.split(|c| c == '/' || c == '?').next()?;
        let authority = authority.rsplit('@').next()?;
        if authority.is_empty() {
            return None;
        }
        if let Some(stripped) = authority.strip_prefix('[') {
            let (h, r) = stripped.split_once(']')?;
            let port = r
                .strip_prefix(':')
                .and_then(|p| p.parse().ok())
                .unwrap_or(default_port);
            return Some((h.to_string(), port));
        }
        match authority.rsplit_once(':') {
            Some((h, p)) => match p.parse::<u16>() {
                Ok(port) => Some((h.to_string(), port)),
                Err(_) => Some((authority.to_string(), default_port)),
            },
            None => Some((authority.to_string(), default_port)),
        }
    }

    /// Falha de resolução de nome não conta como offline (ex.: mDNS sem suporte); falha de conexão conta.
    fn tcp_reachable(host: &str, port: u16) -> bool {
        let addrs = match (host, port).to_socket_addrs() {
            Ok(a) => a.collect::<Vec<_>>(),
            Err(_) => return true,
        };
        if addrs.is_empty() {
            return true;
        }
        addrs
            .iter()
            .any(|a| TcpStream::connect_timeout(a, Duration::from_secs(2)).is_ok())
    }

    pub fn printer_status(preferred: Option<String>) -> Result<PrinterStatus, anyhow::Error> {
        let name = resolve_printer(preferred)?;
        let offline = |n: &str| PrinterStatus {
            name: n.to_string(),
            status: "OFFLINE".to_string(),
            mock: false,
        };

        let p = cups("lpstat", &["-l", "-p", &name])?;
        let text = format!("{}\n{}", p.stdout, p.stderr).to_lowercase();
        if !p.success || text.contains("invalid destination") || text.contains("unknown destination") {
            return Ok(offline(&name));
        }
        if text.contains("disabled") || text.contains("offline-report") || text.contains("connecting-to-device") {
            return Ok(offline(&name));
        }

        if let Ok(a) = cups("lpstat", &["-a", &name]) {
            if a.stdout.to_lowercase().contains("not accepting") {
                return Ok(offline(&name));
            }
        }

        if let Ok(v) = cups("lpstat", &["-v", &name]) {
            let marker = format!("device for {name}: ");
            if let Some(uri) = v.stdout.lines().find_map(|l| l.trim().strip_prefix(marker.as_str())) {
                if let Some((host, port)) = parse_host_port(uri.trim()) {
                    if !tcp_reachable(&host, port) {
                        return Ok(offline(&name));
                    }
                }
            }
        }

        const ERROR_REASONS: [&str; 10] = [
            "media-jam",
            "media-empty",
            "media-needed",
            "door-open",
            "cover-open",
            "toner-empty",
            "marker-supply-empty",
            "input-tray-missing",
            "output-tray-missing",
            "-error",
        ];
        let status = if ERROR_REASONS.iter().any(|r| text.contains(r)) {
            "ERROR"
        } else {
            "ONLINE"
        };
        Ok(PrinterStatus {
            name,
            status: status.to_string(),
            mock: false,
        })
    }

    fn parse_active_job(out: &str) -> Option<String> {
        let marker = "now printing ";
        let idx = out.find(marker)?;
        let rest = &out[idx + marker.len()..];
        let tok = rest.split_whitespace().next()?.trim_end_matches('.');
        tok.rsplit('-').next().map(|s| s.to_string())
    }

    fn parse_cups_date(s: &str) -> Option<String> {
        let mut toks: Vec<&str> = s.split_whitespace().collect();
        if let Some(last) = toks.last() {
            if last.starts_with('+') || last.starts_with('-') {
                toks.pop();
            }
        }
        let joined = toks.join(" ");
        for fmt in [
            "%a %b %e %H:%M:%S %Y",
            "%a %b %d %H:%M:%S %Y",
            "%a %d %b %Y %I:%M:%S %p",
            "%a %d %b %Y %H:%M:%S",
        ] {
            if let Ok(n) = NaiveDateTime::parse_from_str(&joined, fmt) {
                if let Some(l) = Local.from_local_datetime(&n).single() {
                    return Some(l.with_timezone(&Utc).to_rfc3339_opts(SecondsFormat::Secs, true));
                }
            }
        }
        None
    }

    pub fn print_queue(preferred: Option<String>) -> Result<Vec<QueueItem>, anyhow::Error> {
        let name = resolve_printer(preferred)?;
        let list = cups("lpstat", &["-W", "not-completed", "-o", &name])?;
        if !list.success && !list.stderr.trim().is_empty() {
            bail!("Falha ao consultar a fila do CUPS: {}", list.stderr.trim());
        }
        let active = cups("lpstat", &["-p", &name])
            .ok()
            .and_then(|o| parse_active_job(&o.stdout));
        let prefix = format!("{name}-");

        let mut items = Vec::new();
        for line in list.stdout.lines() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            if toks.len() < 3 {
                continue;
            }
            let Some(id) = toks[0].strip_prefix(prefix.as_str()) else {
                continue;
            };
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let date_str = toks[3usize.min(toks.len())..].join(" ");
            let submitted_at = parse_cups_date(&date_str).unwrap_or_default();
            let status = if active.as_deref() == Some(id) { "PRINTING" } else { "QUEUED" };
            items.push(QueueItem {
                id: id.to_string(),
                filename: format!("Trabalho CUPS #{id}"),
                status: status.to_string(),
                submitted_at,
            });
        }
        Ok(items)
    }

    pub fn print(path: &Path, filename: &str, preferred: Option<String>) -> Result<String, anyhow::Error> {
        let name = resolve_printer(preferred)?;
        let title: String = filename.chars().filter(|c| !c.is_control()).take(100).collect();
        let title = if title.trim().is_empty() { "documento".to_string() } else { title };
        let path_str = path
            .to_str()
            .ok_or_else(|| anyhow!("Caminho do arquivo temporário inválido."))?;

        let out = cups("lp", &["-d", &name, "-t", &title, path_str])?;
        if !out.success {
            bail!("O CUPS recusou o trabalho: {}", out.stderr.trim());
        }
        // Saída esperada: "request id is NOME-12 (1 file(s))"
        out.stdout
            .split("request id is ")
            .nth(1)
            .and_then(|r| r.split_whitespace().next())
            .and_then(|t| t.rsplit('-').next())
            .map(String::from)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("Não foi possível obter o identificador do trabalho no CUPS."))
    }

    pub fn list_printers() -> Result<Vec<PrinterInfo>, anyhow::Error> {
        let out = cups("lpstat", &["-p"])?;
        let default_name = resolve_printer(None).ok();
        let mut list = Vec::new();
        for line in out.stdout.lines() {
            if let Some(rest) = line.strip_prefix("printer ") {
                if let Some(name) = rest.split_whitespace().next() {
                    let is_default = default_name.as_deref() == Some(name);
                    list.push(PrinterInfo {
                        name: name.to_string(),
                        is_default,
                        port: "CUPS".to_string(),
                        status: if line.contains("disabled") { "OFFLINE".to_string() } else { "ONLINE".to_string() },
                    });
                }
            }
        }
        Ok(list)
    }
}

// ---------------------------------------------------------------------------
// Outras plataformas
// ---------------------------------------------------------------------------

#[cfg(not(any(windows, unix)))]
mod platform {
    use super::*;

    pub fn printer_status(_p: Option<String>) -> Result<PrinterStatus, anyhow::Error> {
        bail!("Plataforma não suportada para impressão real.")
    }
    pub fn print_queue(_p: Option<String>) -> Result<Vec<QueueItem>, anyhow::Error> {
        bail!("Plataforma não suportada para impressão real.")
    }
    pub fn print(_path: &Path, _filename: &str, _p: Option<String>) -> Result<String, anyhow::Error> {
        bail!("Plataforma não suportada para impressão real.")
    }
}
