//! Módulo de Federação e Cluster Empresarial do Rust Print Server.
//!
//! Permite que computadores em salas diferentes (ex: Sala 1 com Epson, Sala 2 com HP)
//! se descubram automaticamente na rede local via broadcast UDP (porta 8089) ou através
//! de um servidor dedicado central. 
//! Clientes (Web, Desktop, Mobile) podem enviar impressões para impressoras conectadas
//! a qualquer outro computador da empresa com identificação de dispositivo.

use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const MESH_BROADCAST_PORT: u16 = 8089;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshPrinter {
    pub name: String,
    pub status: String,
    pub is_default: bool,
    pub node_id: String,
    pub node_name: String,
    pub node_addr: String, // ex: "http://192.168.18.28:8080"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshNodeAnnouncement {
    pub node_id: String,
    pub node_name: String, // Nome do computador (ex: "PC-SALA-1")
    pub http_addr: String, // URL base deste servidor
    pub printers: Vec<MeshPrinter>,
    pub timestamp_ms: u64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceIdentity {
    pub client_type: String, // "desktop", "mobile", "web"
    pub device_name: String, // ex: "iPhone de Kaio", "Notebook Recepção"
    pub ip_address: Option<String>,
}

#[derive(Clone)]
pub struct MeshManager {
    local_node_id: String,
    local_node_name: String,
    known_printers: Arc<RwLock<HashMap<String, (MeshPrinter, Instant)>>>,
}

impl MeshManager {
    pub fn new(local_node_name: Option<String>) -> Self {
        let node_id = uuid::Uuid::new_v4().to_string();
        let name = local_node_name.unwrap_or_else(|| {
            std::env::var("COMPUTERNAME")
                .or_else(|_| std::env::var("HOSTNAME"))
                .unwrap_or_else(|_| "PC-Central".to_string())
        });

        Self {
            local_node_id: node_id,
            local_node_name: name,
            known_printers: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn node_name(&self) -> &str {
        &self.local_node_name
    }

    /// Registra impressoras recebidas de outros computadores da rede
    pub fn register_remote_printers(&self, announcement: MeshNodeAnnouncement) {
        if announcement.node_id == self.local_node_id {
            return; // Ignora o próprio anúncio
        }

        let mut map = self.known_printers.write().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();

        for p in announcement.printers {
            let key = format!("{}@{}", p.name, announcement.node_name);
            map.insert(key, (p, now));
        }
    }

    /// Retorna todas as impressoras descobertas na rede da empresa (remotas ativas)
    pub fn get_cluster_printers(&self) -> Vec<MeshPrinter> {
        let mut map = self.known_printers.write().unwrap_or_else(|e| e.into_inner());
        // Remove nós inativos há mais de 25 segundos
        map.retain(|_, (_, last_seen)| last_seen.elapsed() < Duration::from_secs(25));

        map.values().map(|(p, _)| p.clone()).collect()
    }

    /// Inicia o transmissor de anúncio periódico UDP broadcast
    pub fn start_broadcaster(self: Arc<Self>, http_port: u16, printers_provider: impl Fn() -> Vec<String> + Send + 'static) {
        std::thread::spawn(move || {
            let socket = match UdpSocket::bind("0.0.0.0:0") {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!("Falha ao iniciar broadcast UDP da malha empresarial: {e}");
                    return;
                }
            };
            let _ = socket.set_broadcast(true);
            let target: SocketAddr = format!("255.255.255.255:{MESH_BROADCAST_PORT}").parse().unwrap();

            loop {
                let local_printers = printers_provider();
                let my_ip = crate::server::local_ip();
                let http_addr = format!("http://{my_ip}:{http_port}");

                let mesh_printers: Vec<MeshPrinter> = local_printers
                    .into_iter()
                    .map(|name| MeshPrinter {
                        name: name.clone(),
                        status: "ONLINE".to_string(),
                        is_default: false,
                        node_id: self.local_node_id.clone(),
                        node_name: self.local_node_name.clone(),
                        node_addr: http_addr.clone(),
                    })
                    .collect();

                let announcement = MeshNodeAnnouncement {
                    node_id: self.local_node_id.clone(),
                    node_name: self.local_node_name.clone(),
                    http_addr,
                    printers: mesh_printers,
                    timestamp_ms: chrono::Utc::now().timestamp_millis() as u64,
                };

                if let Ok(bytes) = serde_json::to_vec(&announcement) {
                    let _ = socket.send_to(&bytes, target);
                }

                std::thread::sleep(Duration::from_secs(5));
            }
        });
    }

    /// Inicia o listener que escuta os outros PCs da empresa na rede
    pub fn start_listener(self: Arc<Self>) {
        std::thread::spawn(move || {
            let socket = match UdpSocket::bind(format!("0.0.0.0:{MESH_BROADCAST_PORT}")) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!("Falha ao escutar porta {MESH_BROADCAST_PORT} para descoberta empresarial: {e}");
                    return;
                }
            };

            let mut buf = [0u8; 65535];
            loop {
                if let Ok((len, _from)) = socket.recv_from(&mut buf) {
                    if let Ok(announcement) = serde_json::from_slice::<MeshNodeAnnouncement>(&buf[..len]) {
                        self.register_remote_printers(announcement);
                    }
                }
            }
        });
    }
}
