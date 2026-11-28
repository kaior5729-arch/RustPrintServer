//! Armazenamento do Rust Print Server: diretório base, pasta temporária e log JSON Lines.
//!
//! Diretório padrão:
//! - Windows: `C:\RustPrintServer\`
//! - Linux/Armbian: `/var/lib/rust-print-server/` (fallback para `~/.local/share/rust-print-server`
//!   se não houver permissão e nenhum diretório tiver sido configurado explicitamente)
//!
//! O diretório pode ser configurado por `set_base_dir()` ou pela variável `RUST_PRINT_SERVER_DIR`.

use anyhow::{bail, Context};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, SystemTime};

const ENV_DIR: &str = "RUST_PRINT_SERVER_DIR";
const LOG_FILE: &str = "server.log";
const TEMP_DIR: &str = "temp";
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
const MAX_ERROR_CHARS: usize = 1000;
/// Arquivos temporários mais antigos que isso são considerados órfãos.
pub const ORPHAN_MAX_AGE: Duration = Duration::from_secs(30 * 60);

static BASE_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);
static LOG_LOCK: Mutex<()> = Mutex::new(());

/// Entrada do log. Nunca contém o conteúdo dos documentos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub filename: String,
    pub file_modified_at: String,
    pub printed_at: String,
    pub result: String,
    pub error: Option<String>,
}

#[cfg(windows)]
fn default_base_dir() -> PathBuf {
    PathBuf::from(r"C:\RustPrintServer")
}

#[cfg(not(windows))]
fn default_base_dir() -> PathBuf {
    PathBuf::from("/var/lib/rust-print-server")
}

#[cfg(windows)]
fn fallback_dirs() -> Vec<PathBuf> {
    let mut list = Vec::new();
    if let Some(h) = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("USERPROFILE")) {
        list.push(PathBuf::from(h).join("RustPrintServer"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        list.push(cwd.join(".data"));
    }
    list
}

#[cfg(unix)]
fn fallback_dirs() -> Vec<PathBuf> {
    let mut list = Vec::new();
    if let Some(h) = std::env::var_os("HOME") {
        list.push(PathBuf::from(h).join(".local/share/rust-print-server"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        list.push(cwd.join(".data"));
    }
    list
}

#[cfg(not(any(windows, unix)))]
fn fallback_dirs() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(unix)]
fn restrict_permissions(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o750));
}

#[cfg(not(unix))]
fn restrict_permissions(_p: &Path) {}

/// Valida um diretório base: absoluto, sem `..`/`.`, não-raiz e, se existir, diretório.
pub fn validate_base_dir(p: &Path) -> Result<PathBuf, anyhow::Error> {
    if p.as_os_str().is_empty() {
        bail!("Diretório base vazio.");
    }
    if !p.is_absolute() {
        bail!("O diretório base deve ser um caminho absoluto: {}", p.display());
    }
    let mut has_normal = false;
    for c in p.components() {
        match c {
            Component::ParentDir | Component::CurDir => {
                bail!("O diretório base não pode conter '.' ou '..': {}", p.display())
            }
            Component::Normal(_) => has_normal = true,
            _ => {}
        }
    }
    if !has_normal {
        bail!("O diretório base não pode ser a raiz do sistema.");
    }
    if p.exists() && !p.is_dir() {
        bail!("O caminho existe e não é um diretório: {}", p.display());
    }
    Ok(p.to_path_buf())
}

/// Define (e valida) o diretório base. Chame antes de `initialize_storage()`.
pub fn set_base_dir(path: impl AsRef<Path>) -> Result<(), anyhow::Error> {
    let valid = validate_base_dir(path.as_ref())?;
    *BASE_DIR.write().unwrap_or_else(|e| e.into_inner()) = Some(valid);
    Ok(())
}

/// Diretório base efetivo.
pub fn get_base_dir() -> PathBuf {
    {
        let guard = BASE_DIR.read().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = guard.as_ref() {
            return p.clone();
        }
    }
    if let Some(raw) = std::env::var_os(ENV_DIR) {
        if let Ok(p) = validate_base_dir(Path::new(&raw)) {
            return p;
        }
    }
    default_base_dir()
}

fn log_path() -> PathBuf {
    get_base_dir().join(LOG_FILE)
}

/// Pasta temporária de uploads.
pub fn get_temp_dir() -> PathBuf {
    get_base_dir().join(TEMP_DIR)
}

fn explicit_dir_configured() -> bool {
    BASE_DIR
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
        || std::env::var_os(ENV_DIR).is_some()
}

fn create_layout(base: &Path) -> Result<(), anyhow::Error> {
    fs::create_dir_all(base)
        .with_context(|| format!("Não foi possível criar o diretório {}", base.display()))?;
    let temp = base.join(TEMP_DIR);
    fs::create_dir_all(&temp)
        .with_context(|| format!("Não foi possível criar o diretório {}", temp.display()))?;
    restrict_permissions(base);
    restrict_permissions(&temp);
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(base.join(LOG_FILE))
        .with_context(|| format!("Sem permissão de escrita em {}", base.display()))?;
    Ok(())
}

/// Cria a estrutura de diretórios e o arquivo de log. Idempotente.
pub fn initialize_storage() -> Result<(), anyhow::Error> {
    let explicit = explicit_dir_configured();

    if BASE_DIR.read().unwrap_or_else(|e| e.into_inner()).is_none() {
        if let Some(raw) = std::env::var_os(ENV_DIR) {
            validate_base_dir(Path::new(&raw))
                .with_context(|| format!("Variável {ENV_DIR} inválida"))?;
        }
    }

    let base = get_base_dir();
    match create_layout(&base) {
        Ok(()) => Ok(()),
        Err(e) => {
            if !explicit {
                for fb in fallback_dirs() {
                    if let Ok(valid_fb) = validate_base_dir(&fb) {
                        if create_layout(&valid_fb).is_ok() {
                            tracing::warn!(
                                "Sem acesso a {}; usando diretório alternativo {}",
                                base.display(),
                                valid_fb.display()
                            );
                            *BASE_DIR.write().unwrap_or_else(|p| p.into_inner()) = Some(valid_fb);
                            return Ok(());
                        }
                    }
                }
            }
            Err(e)
        }
    }
}

/// Acrescenta uma linha JSON ao `server.log` (JSON Lines).
pub fn append_log(entry: &LogEntry) -> Result<(), anyhow::Error> {
    let mut e = entry.clone();
    if let Some(err) = e.error.as_mut() {
        if err.chars().count() > MAX_ERROR_CHARS {
            *err = err.chars().take(MAX_ERROR_CHARS).collect();
        }
    }
    let mut line = serde_json::to_string(&e)?;
    line.push('\n');

    let _guard = LOG_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let path = log_path();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = fs::rename(&path, path.with_extension("log.1"));
        }
    }
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("Não foi possível abrir {}", path.display()))?;
    f.write_all(line.as_bytes())?;
    f.flush()?;
    Ok(())
}

/// Lê todas as entradas válidas do log (mais antigas primeiro). Linhas inválidas são ignoradas.
pub fn read_logs() -> Result<Vec<LogEntry>, anyhow::Error> {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let path = log_path();
    let file = match fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("Não foi possível ler {}", path.display())),
    };
    let mut out = Vec::new();
    for line in BufReader::new(file).lines() {
        let Ok(line) = line else { continue };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<LogEntry>(line) {
            out.push(entry);
        }
    }
    Ok(out)
}

/// Limpa o log (e o arquivo rotacionado).
pub fn clear_logs() -> Result<(), anyhow::Error> {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let path = log_path();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&path)
        .with_context(|| format!("Não foi possível limpar {}", path.display()))?;
    let _ = fs::remove_file(path.with_extension("log.1"));
    Ok(())
}

/// Remove arquivos antigos (órfãos) da pasta temporária. Retorna quantos foram removidos.
/// Arquivos recentes são preservados para não afetar trabalhos ainda em andamento.
pub fn clean_orphaned_files() -> Result<usize, anyhow::Error> {
    let dir = get_temp_dir();
    let rd = match fs::read_dir(&dir) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e.into()),
    };
    let now = SystemTime::now();
    let mut removed = 0usize;
    for entry in rd.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if !ft.is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(modified) = meta.modified() else { continue };
        let age = now.duration_since(modified).unwrap_or_default();
        if age >= ORPHAN_MAX_AGE && fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}
