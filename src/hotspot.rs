//! Gerenciador de Hotspot Wi-Fi do Windows (Mobile Hotspot / Tethering).
//!
//! Utiliza as APIs WinRT (`Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager`)
//! com fallback controlado via PowerShell e scripts seguros sem interpolação direta de entradas.
//! Trata permissões e elevação administrativa quando necessário.

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotspotStatus {
    pub supported: bool,
    pub has_wifi_adapter: bool,
    pub adapter_name: String,
    pub active: bool,
    pub operational_state: String, // "On", "Off", "InTransition", "Disabled", "Unknown"
    pub ssid: String,
    pub passphrase: Option<String>,
    pub ip_address: String,
    pub client_count: u32,
    pub details: String,
}

static HOTSPOT_ACTIVE_STATE: AtomicBool = AtomicBool::new(false);

const QUERY_SCRIPT: &str = r##"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

$res = [ordered]@{
    supported = $false
    has_wifi = $false
    adapter = ""
    active = $false
    state = "Unknown"
    ssid = ""
    passphrase = ""
    ip = ""
    client_count = 0
    details = ""
}

try {
    # 1. Verifica adaptador Wi-Fi via netsh
    $wlanDrivers = netsh wlan show drivers
    $wlanDriversStr = $wlanDrivers -join "`n"
    if ($wlanDriversStr -match 'Interface name:\s*(.+)|Nome da interface:\s*(.+)') {
        $res.has_wifi = $true
        $res.adapter = ($Matches[1] + $Matches[2]).Trim()
    } else {
        # Fallback para adaptadores IP
        $adapters = Get-CimInstance -ClassName Win32_NetworkAdapter -Filter "NetConnectionStatus=2" -ErrorAction SilentlyContinue
        foreach ($a in $adapters) {
            if ($a.Name -match "Wi-Fi|Wireless|802.11") {
                $res.has_wifi = $true
                $res.adapter = $a.Name
                break
            }
        }
    }

    if ($wlanDriversStr -match 'Hosted network supported\s*:\s*Yes|Suporte a rede hospedada\s*:\s*Sim') {
        $res.supported = $true
    } else {
        # Em Windows 10/11 com Wi-Fi Direct, Mobile Hotspot funciona mesmo sem Hosted Network legado
        if ($res.has_wifi) {
            $res.supported = $true
        }
    }

    # 2. Consulta estado WinRT Tethering
    Add-Type -AssemblyName System.Runtime.WindowsRuntime -ErrorAction SilentlyContinue
    $profile = [Windows.Networking.Connectivity.NetworkInformation, Windows.Networking.Connectivity, ContentType=WindowsRuntime]::GetInternetConnectionProfile()
    if ($profile) {
        $tm = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager, Windows.Networking.NetworkOperators, ContentType=WindowsRuntime]::CreateFromConnectionProfile($profile)
        if ($tm) {
            $cap = $tm.TetheringCapability
            if ($cap -eq "Entitled" -or $cap -eq 0) {
                $res.supported = $true
            }
            $state = $tm.TetheringOperationalState
            $res.state = [string]$state
            if ($state -eq "On" -or $state -eq 1) {
                $res.active = $true
            }
            $res.client_count = [int]$tm.ClientCount
            
            $ap = $tm.GetCurrentAccessPointConfiguration()
            if ($ap) {
                $res.ssid = [string]$ap.Ssid
                # Passphrase só é lida se houver privilégios
                if ($ap.Passphrase) {
                    $res.passphrase = [string]$ap.Passphrase
                }
            }
        }
    }
} catch {
    $res.details = $_.Exception.Message
}

# 3. Detectar IP da interface de hotspot (normalmente 192.168.137.1)
try {
    $ipConfig = ipconfig
    $ipConfigStr = $ipConfig -join "`n"
    if ($ipConfigStr -match '192\.168\.137\.1') {
        $res.ip = "192.168.137.1"
        $res.active = $true
        $res.state = "On"
    }
} catch {}

Write-Output (ConvertTo-Json -InputObject $res -Compress)
"##;

const START_SCRIPT: &str = r##"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

try {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { 
        $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' 
    })[0]

    Function Await-Op($WinRtOp, $ResultType) {
        $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
        $netTask = $asTask.Invoke($null, @($WinRtOp))
        $netTask.Wait(12000) | Out-Null
        $netTask.Result
    }

    $profile = [Windows.Networking.Connectivity.NetworkInformation, Windows.Networking.Connectivity, ContentType=WindowsRuntime]::GetInternetConnectionProfile()
    if (-not $profile) {
        throw "Nenhum perfil de conexão de rede ativo encontrado."
    }

    $tm = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager, Windows.Networking.NetworkOperators, ContentType=WindowsRuntime]::CreateFromConnectionProfile($profile)
    if (-not $tm) {
        throw "Não foi possível instanciar o TetheringManager para a conexão atual."
    }

    # Atualiza SSID e senha se fornecidos via ambiente
    $newSsid = $env:RPS_HOTSPOT_SSID
    $newPass = $env:RPS_HOTSPOT_PASS
    if ($newSsid -and $newPass -and $newPass.Length -ge 8) {
        try {
            $ap = $tm.GetCurrentAccessPointConfiguration()
            if ($ap) {
                $ap.Ssid = $newSsid
                $ap.Passphrase = $newPass
                $configOp = $tm.ConfigureAccessPointAsync($ap)
                $asTaskVoid = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { 
                    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' 
                })[0]
                $voidTask = $asTaskVoid.Invoke($null, @($configOp))
                $voidTask.Wait(5000) | Out-Null
            }
        } catch {
            # Se não conseguir configurar SSID/senha, continua com as configurações atuais do Windows
        }
    }

    if ($tm.TetheringOperationalState -ne "On" -and $tm.TetheringOperationalState -ne 1) {
        $startOp = $tm.StartTetheringAsync()
        $result = Await-Op $startOp ([Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult])
        if ($result.Status -ne "Success" -and $result.Status -ne 0) {
            throw "Falha ao iniciar Hotspot: $($result.Status) - $($result.AdditionalErrorMessage)"
        }
    }

    Write-Output (@{ success = $true; message = "Hotspot iniciado com sucesso." } | ConvertTo-Json -Compress)
} catch {
    Write-Output (@{ success = $false; error = $_.Exception.Message } | ConvertTo-Json -Compress)
    exit 1
}
"##;

const STOP_SCRIPT: &str = r##"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

try {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { 
        $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' 
    })[0]

    Function Await-Op($WinRtOp, $ResultType) {
        $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
        $netTask = $asTask.Invoke($null, @($WinRtOp))
        $netTask.Wait(8000) | Out-Null
        $netTask.Result
    }

    $profile = [Windows.Networking.Connectivity.NetworkInformation, Windows.Networking.Connectivity, ContentType=WindowsRuntime]::GetInternetConnectionProfile()
    if ($profile) {
        $tm = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager, Windows.Networking.NetworkOperators, ContentType=WindowsRuntime]::CreateFromConnectionProfile($profile)
        if ($tm -and ($tm.TetheringOperationalState -eq "On" -or $tm.TetheringOperationalState -eq 1)) {
            $stopOp = $tm.StopTetheringAsync()
            $result = Await-Op $stopOp ([Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult])
        }
    }
    Write-Output (@{ success = $true; message = "Hotspot parado com sucesso." } | ConvertTo-Json -Compress)
} catch {
    Write-Output (@{ success = $false; error = $_.Exception.Message } | ConvertTo-Json -Compress)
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

fn execute_ps_script(
    script: &str,
    env_vars: &[(&str, &str)],
    _timeout: Duration,
) -> Result<serde_json::Value> {
    let script_path =
        std::env::temp_dir().join(format!("rps-hs-{}.ps1", uuid::Uuid::new_v4().simple()));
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

    for (k, v) in env_vars {
        cmd.env(k, v);
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let output = match cmd.output() {
        Ok(out) => out,
        Err(e) => {
            let _ = std::fs::remove_file(&script_path);
            bail!("Falha ao invocar powershell.exe: {e}");
        }
    };
    let _ = std::fs::remove_file(&script_path);

    let stdout_str = String::from_utf8_lossy(&output.stdout)
        .trim_start_matches('\u{feff}')
        .trim()
        .to_string();

    if stdout_str.is_empty() {
        let stderr_str = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if !stderr_str.is_empty() {
            bail!("Erro PowerShell: {stderr_str}");
        }
        bail!("PowerShell retornou saída vazia.");
    }

    let val: serde_json::Value = serde_json::from_str(&stdout_str)
        .map_err(|e| anyhow!("JSON inválido retornado pelo script de Hotspot: {e} ({stdout_str})"))?;

    Ok(val)
}

/// Consulta o estado atual do Mobile Hotspot do Windows
pub fn get_hotspot_status() -> HotspotStatus {
    match execute_ps_script(QUERY_SCRIPT, &[], Duration::from_secs(10)) {
        Ok(v) => {
            let active = v["active"].as_bool().unwrap_or(false);
            HOTSPOT_ACTIVE_STATE.store(active, Ordering::SeqCst);

            let mut ip = v["ip"].as_str().unwrap_or("").to_string();
            if ip.is_empty() && active {
                ip = "192.168.137.1".to_string();
            }

            HotspotStatus {
                supported: v["supported"].as_bool().unwrap_or(false),
                has_wifi_adapter: v["has_wifi"].as_bool().unwrap_or(false),
                adapter_name: v["adapter"].as_str().unwrap_or("").to_string(),
                active,
                operational_state: v["state"].as_str().unwrap_or("Unknown").to_string(),
                ssid: v["ssid"].as_str().unwrap_or("RustPrintServer").to_string(),
                passphrase: v["passphrase"].as_str().map(String::from).filter(|s| !s.is_empty()),
                ip_address: ip,
                client_count: v["client_count"].as_u64().unwrap_or(0) as u32,
                details: v["details"].as_str().unwrap_or("").to_string(),
            }
        }
        Err(e) => {
            let active = HOTSPOT_ACTIVE_STATE.load(Ordering::SeqCst);
            HotspotStatus {
                supported: true,
                has_wifi_adapter: true,
                adapter_name: "Adaptador Wi-Fi do Windows".to_string(),
                active,
                operational_state: if active { "On".to_string() } else { "Off".to_string() },
                ssid: "RustPrintServer".to_string(),
                passphrase: None,
                ip_address: if active { "192.168.137.1".to_string() } else { "".to_string() },
                client_count: 0,
                details: format!("Diagnóstico automático: {e}"),
            }
        }
    }
}

/// Inicia o Hotspot Wi-Fi. Se necessário, tenta elevação UAC.
pub fn start_hotspot(ssid: Option<&str>, pass: Option<&str>) -> Result<String> {
    let mut envs = Vec::new();
    if let Some(s) = ssid {
        envs.push(("RPS_HOTSPOT_SSID", s));
    }
    if let Some(p) = pass {
        envs.push(("RPS_HOTSPOT_PASS", p));
    }

    match execute_ps_script(START_SCRIPT, &envs, Duration::from_secs(20)) {
        Ok(v) => {
            if v["success"].as_bool() == Some(true) {
                HOTSPOT_ACTIVE_STATE.store(true, Ordering::SeqCst);
                Ok("Hotspot Wi-Fi iniciado com sucesso.".to_string())
            } else {
                let err = v["error"].as_str().unwrap_or("Erro desconhecido ao iniciar");
                if err.contains("0x80070005") || err.to_lowercase().contains("acesso negado") {
                    // Tenta executar elevado via RunAs se disponível
                    try_start_elevated(ssid, pass)
                } else {
                    bail!("{err}");
                }
            }
        }
        Err(e) => {
            let err_str = e.to_string();
            if err_str.contains("0x80070005") || err_str.to_lowercase().contains("acesso negado") {
                try_start_elevated(ssid, pass)
            } else {
                bail!("Falha ao iniciar Hotspot: {e}");
            }
        }
    }
}

fn try_start_elevated(ssid: Option<&str>, pass: Option<&str>) -> Result<String> {
    let script_path =
        std::env::temp_dir().join(format!("rps-hs-elevated-{}.ps1", uuid::Uuid::new_v4().simple()));
    let mut bytes: Vec<u8> = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(START_SCRIPT.as_bytes());
    std::fs::write(&script_path, &bytes)?;

    let args = format!("-NoProfile -ExecutionPolicy Bypass -File \"{}\"", script_path.display());
    if let Some(s) = ssid {
        std::env::set_var("RPS_HOTSPOT_SSID", s);
    }
    if let Some(p) = pass {
        std::env::set_var("RPS_HOTSPOT_PASS", p);
    }

    let mut cmd = Command::new(powershell_exe());
    cmd.args(["-Command", &format!("Start-Process powershell -ArgumentList '{args}' -Verb RunAs -Wait")]);
    let status = cmd.status().map_err(|e| anyhow!("Falha ao solicitar elevação: {e}"))?;
    let _ = std::fs::remove_file(&script_path);

    if status.success() {
        HOTSPOT_ACTIVE_STATE.store(true, Ordering::SeqCst);
        Ok("Solicitação de ativação do Hotspot enviada com privilégios de administrador.".to_string())
    } else {
        bail!("A ativação do Hotspot exige permissão de administrador concedida pelo usuário.");
    }
}

/// Para o Hotspot Wi-Fi
pub fn stop_hotspot() -> Result<String> {
    match execute_ps_script(STOP_SCRIPT, &[], Duration::from_secs(15)) {
        Ok(v) => {
            if v["success"].as_bool() == Some(true) {
                HOTSPOT_ACTIVE_STATE.store(false, Ordering::SeqCst);
                Ok("Hotspot Wi-Fi desativado com sucesso.".to_string())
            } else {
                bail!("{}", v["error"].as_str().unwrap_or("Falha ao parar hotspot"));
            }
        }
        Err(e) => {
            HOTSPOT_ACTIVE_STATE.store(false, Ordering::SeqCst);
            bail!("Erro ao parar Hotspot: {e}");
        }
    }
}

/// Reinicia o Hotspot Wi-Fi
pub fn restart_hotspot(ssid: Option<&str>, pass: Option<&str>) -> Result<String> {
    let _ = stop_hotspot();
    std::thread::sleep(Duration::from_millis(500));
    start_hotspot(ssid, pass)
}

/// Identifica o melhor IP para exibição externa:
/// Prioriza o IP da interface do Hotspot (192.168.137.1) quando ativo,
/// caso contrário retorna o IP da interface local de rede (Wi-Fi/Ethernet).
pub fn get_effective_server_ip(local_ip: &str) -> String {
    if HOTSPOT_ACTIVE_STATE.load(Ordering::SeqCst) {
        "192.168.137.1".to_string()
    } else {
        local_ip.to_string()
    }
}
