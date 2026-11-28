//! Módulo de configurações persistentes do Rust Print Server.
//!
//! As configurações são armazenadas em JSON em `C:\RustPrintServer\config\settings.json`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::storage;

const SETTINGS_FILE: &str = "settings.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub port: u16,
    pub bind_host: String,
    pub auto_start_server: bool,
    pub auto_start_hotspot: bool,
    pub hotspot_ssid: String,
    pub hotspot_password: String,
    pub printer_name: Option<String>,
    pub mock_mode: bool,
    pub max_upload_mb: u64,
    pub theme: String, // "system" | "light" | "dark"
    pub minimize_to_tray: bool,
    pub close_to_tray: bool,
    pub client_auth_enabled: bool,
    pub client_auth_token: Option<String>,
    pub fixed_server_ip: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            port: 8080,
            bind_host: "0.0.0.0".to_string(),
            auto_start_server: true,
            auto_start_hotspot: false,
            hotspot_ssid: "RustPrintServer".to_string(),
            hotspot_password: "Impressora123".to_string(),
            printer_name: None,
            mock_mode: false,
            max_upload_mb: 25,
            theme: "system".to_string(),
            minimize_to_tray: true,
            close_to_tray: false,
            client_auth_enabled: false,
            client_auth_token: None,
            fixed_server_ip: None,
        }
    }
}

static CURRENT_SETTINGS: RwLock<Option<Arc<RwLock<AppSettings>>>> = RwLock::new(None);

pub fn settings_dir() -> PathBuf {
    storage::get_base_dir().join("config")
}

pub fn settings_path() -> PathBuf {
    settings_dir().join(SETTINGS_FILE)
}

pub fn init_settings() -> Result<Arc<RwLock<AppSettings>>> {
    let path = settings_path();
    let dir = settings_dir();
    let _ = fs::create_dir_all(&dir);

    let settings = if path.is_file() {
        match fs::read_to_string(&path) {
            Ok(content) => match serde_json::from_str::<AppSettings>(&content) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!("Erro ao ler {}: {e}. Usando padrões.", path.display());
                    AppSettings::default()
                }
            },
            Err(e) => {
                tracing::warn!("Erro ao abrir {}: {e}. Usando padrões.", path.display());
                AppSettings::default()
            }
        }
    } else {
        let def = AppSettings::default();
        let _ = save_to_disk(&def);
        def
    };

    let arc = Arc::new(RwLock::new(settings));
    *CURRENT_SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = Some(arc.clone());
    Ok(arc)
}

pub fn get_settings() -> AppSettings {
    let guard = CURRENT_SETTINGS.read().unwrap_or_else(|e| e.into_inner());
    if let Some(ref arc) = *guard {
        arc.read().unwrap_or_else(|e| e.into_inner()).clone()
    } else {
        AppSettings::default()
    }
}

pub fn update_settings(new_settings: AppSettings) -> Result<()> {
    save_to_disk(&new_settings)?;
    let guard = CURRENT_SETTINGS.read().unwrap_or_else(|e| e.into_inner());
    if let Some(ref arc) = *guard {
        *arc.write().unwrap_or_else(|e| e.into_inner()) = new_settings;
    }
    Ok(())
}

fn save_to_disk(settings: &AppSettings) -> Result<()> {
    let dir = settings_dir();
    fs::create_dir_all(&dir)
        .with_context(|| format!("Falha ao criar diretório {}", dir.display()))?;
    let path = settings_path();
    let json = serde_json::to_string_pretty(settings)
        .context("Falha ao serializar configurações")?;

    let mut f = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&path)
        .with_context(|| format!("Falha ao abrir {}", path.display()))?;
    f.write_all(json.as_bytes())?;
    f.flush()?;
    Ok(())
}
