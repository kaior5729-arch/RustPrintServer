//! Geração local de QR Codes (ASCII para terminal e SVG para interface gráfica e web).
//!
//! Não depende de conexões com a internet ou serviços de terceiros.

use anyhow::{anyhow, Result};
use qrcode::render::svg;
use qrcode::QrCode;

/// Gera a representação em texto/ASCII de um QR Code para o terminal.
pub fn generate_ascii_qr(data: &str) -> Result<String> {
    let code = QrCode::new(data.as_bytes()).map_err(|e| anyhow!("Falha ao gerar QR code: {e}"))?;
    let string = code
        .render::<char>()
        .quiet_zone(false)
        .module_dimensions(2, 1)
        .build();
    Ok(string)
}

/// Gera um SVG vetorial com o QR Code.
pub fn generate_svg_qr(data: &str) -> Result<String> {
    let code = QrCode::new(data.as_bytes()).map_err(|e| anyhow!("Falha ao gerar QR code: {e}"))?;
    let image = code
        .render()
        .min_dimensions(240, 240)
        .dark_color(svg::Color("#CE5A24")) // Cor da identidade visual
        .light_color(svg::Color("#FFFFFF"))
        .build();
    Ok(image)
}

/// Gera o formato de QR Code de conexão Wi-Fi padrão para smartphones.
/// Exemplo: `WIFI:S:MinhaRede;T:WPA;P:MinhaSenha;;`
pub fn format_wifi_payload(ssid: &str, password: &str) -> String {
    let safe_ssid = ssid.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace(':', "\\:");
    let safe_pass = password.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace(':', "\\:");
    if safe_pass.is_empty() {
        format!("WIFI:S:{safe_ssid};T:nopass;;")
    } else {
        format!("WIFI:S:{safe_ssid};T:WPA;P:{safe_pass};;")
    }
}

/// Gera o SVG para a rede Wi-Fi.
pub fn generate_wifi_svg(ssid: &str, password: &str) -> Result<String> {
    let payload = format_wifi_payload(ssid, password);
    generate_svg_qr(&payload)
}
