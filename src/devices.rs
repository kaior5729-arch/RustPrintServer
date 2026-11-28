//! Monitoramento de dispositivos conectados ao servidor e ao Hotspot Wi-Fi.

use std::process::Command;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectedDevice {
    pub ip: String,
    pub mac: String,
    pub interface_type: String,
    pub is_hotspot: bool,
    pub hostname: Option<String>,
}

/// Lista dispositivos conectados via ARP e vizinhança de rede.
pub fn get_connected_devices() -> Vec<ConnectedDevice> {
    let mut devices = Vec::new();

    let output = match Command::new("arp").arg("-a").output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).to_string(),
        Err(_) => return devices,
    };

    let mut current_interface = String::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Exemplo: Interface: 192.168.137.1 --- 0x14
        if trimmed.starts_with("Interface:") {
            if let Some(ip) = trimmed.split_whitespace().nth(1) {
                current_interface = ip.to_string();
            }
            continue;
        }

        // Exemplo: 192.168.137.45    00-1a-2b-3c-4d-5e     dinâmico
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 3 {
            let ip = parts[0];
            let mac = parts[1];
            let _entry_type = parts[2].to_lowercase();

            // Filtra broadcast, multicast e loopback
            if ip.starts_with("224.")
                || ip.starts_with("239.")
                || ip.ends_with(".255")
                || ip == "255.255.255.255"
                || mac == "ff-ff-ff-ff-ff-ff"
                || mac.starts_with("01-00-5e")
            {
                continue;
            }

            if ip.split('.').count() == 4 && mac.contains('-') {
                let is_hotspot = current_interface.starts_with("192.168.137") || ip.starts_with("192.168.137");
                devices.push(ConnectedDevice {
                    ip: ip.to_string(),
                    mac: mac.to_uppercase(),
                    interface_type: if is_hotspot { "Hotspot Wi-Fi".to_string() } else { "Rede Local (LAN)".to_string() },
                    is_hotspot,
                    hostname: None,
                });
            }
        }
    }

    devices
}
