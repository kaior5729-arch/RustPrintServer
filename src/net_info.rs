//! Descoberta e enumeração de interfaces de rede ativas (Wi-Fi doméstico, Ethernet, Hotspot).

use std::process::Command;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkInterfaceInfo {
    pub name: String,
    pub ip: String,
    pub is_hotspot: bool,
    pub is_wifi: bool,
}

/// Executa ipconfig e extrai os adaptadores com seus respectivos IPs IPv4.
pub fn list_network_interfaces() -> Vec<NetworkInterfaceInfo> {
    let mut interfaces = Vec::new();

    let output = match Command::new("ipconfig").output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).to_string(),
        Err(_) => return interfaces,
    };

    let mut current_name = String::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Exemplo: Adaptador de Rede sem Fio Wi-Fi: ou Adaptador Ethernet:
        if line.starts_with("Adaptador ") || line.starts_with("Wireless LAN adapter ") || line.starts_with("Ethernet adapter ") {
            let raw_name = line.trim_end_matches(':');
            current_name = raw_name.replace("Adaptador de Rede sem Fio ", "Wi-Fi: ")
                                   .replace("Adaptador Ethernet ", "Ethernet: ")
                                   .trim()
                                   .to_string();
            continue;
        }

        // Exemplo: Endereço IPv4. . . . . . . . . : 192.168.18.28
        // ou IPv4 Address. . . . . . . . . . . : 192.168.18.28
        if trimmed.contains("IPv4") {
            if let Some(idx) = trimmed.rfind(':') {
                let ip_candidate = trimmed[idx + 1..].trim();
                // Filtra IPs de autoconfiguração (169.254.x.x) e loopback
                if !ip_candidate.is_empty() 
                    && !ip_candidate.starts_with("127.") 
                    && !ip_candidate.starts_with("169.254.") {
                    
                    let is_hotspot = ip_candidate.starts_with("192.168.137.") || current_name.contains("Local*");
                    let is_wifi = current_name.to_lowercase().contains("wi-fi") || current_name.to_lowercase().contains("wireless");

                    interfaces.push(NetworkInterfaceInfo {
                        name: if current_name.is_empty() { "Rede Local".to_string() } else { current_name.clone() },
                        ip: ip_candidate.to_string(),
                        is_hotspot,
                        is_wifi,
                    });
                }
            }
        }
    }

    interfaces
}
