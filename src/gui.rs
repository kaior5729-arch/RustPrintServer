//! Interface gráfica nativa profissional do Windows para o Rust Print Server.
//!
//! Utiliza `tao` (janela nativa do Windows), `wry` (Microsoft Edge WebView2) e `tray-icon` (bandeja do sistema).
//! 100% Rust nativo — sem Electron, Dart, Flutter, Node.js ou Python.

use anyhow::{anyhow, Result};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::{Icon, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{TrayIconBuilder, TrayIconEvent};
use wry::WebViewBuilder;

use crate::config;
use crate::hotspot;
use crate::server::AppState;

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn load_window_icon() -> Option<Icon> {
    if let Ok(img) = image::load_from_memory(ICON_PNG) {
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        Icon::from_rgba(rgba.into_raw(), width, height).ok()
    } else {
        None
    }
}

fn load_tray_icon() -> Option<tray_icon::Icon> {
    if let Ok(img) = image::load_from_memory(ICON_PNG) {
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        tray_icon::Icon::from_rgba(rgba.into_raw(), width, height).ok()
    } else {
        None
    }
}

pub fn run_desktop_gui(state: AppState) -> Result<()> {
    let event_loop = EventLoop::new();

    let win_icon = load_window_icon();

    let mut window_builder = WindowBuilder::new()
        .with_title("Rust Print Server — Central de Gerenciamento")
        .with_inner_size(LogicalSize::new(1120.0, 740.0))
        .with_min_inner_size(LogicalSize::new(840.0, 600.0));

    if let Some(ref ic) = win_icon {
        window_builder = window_builder.with_window_icon(Some(ic.clone()));
    }

    let window = window_builder
        .build(&event_loop)
        .map_err(|e| anyhow!("Falha ao criar janela nativa do Windows: {e}"))?;

    // Configuração do Menu da Bandeja do Sistema (System Tray)
    let tray_menu = Menu::new();
    let header_item = MenuItem::new("Rust Print Server", false, None);
    let open_item = MenuItem::new("Abrir Central de Gerenciamento", true, None);
    let separator = PredefinedMenuItem::separator();
    let toggle_hotspot_item = MenuItem::new("Alternar Hotspot Wi-Fi", true, None);
    let quit_item = MenuItem::new("Sair", true, None);

    let _ = tray_menu.append_items(&[
        &header_item,
        &PredefinedMenuItem::separator(),
        &open_item,
        &toggle_hotspot_item,
        &separator,
        &quit_item,
    ]);

    let mut tray_builder = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip("Rust Print Server");

    if let Some(tray_ic) = load_tray_icon() {
        tray_builder = tray_builder.with_icon(tray_ic);
    }

    let _tray_icon = tray_builder
        .build()
        .map_err(|e| anyhow!("Falha ao inicializar o ícone na bandeja do sistema: {e}"))?;

    let port = state.port;
    let desktop_url = format!("http://127.0.0.1:{port}/desktop");

    let _webview = WebViewBuilder::new()
        .with_url(&desktop_url)
        .build(&window)
        .map_err(|e| anyhow!("Falha ao inicializar o Microsoft Edge WebView2: {e}"))?;

    let open_id = open_item.id().clone();
    let toggle_hs_id = toggle_hotspot_item.id().clone();
    let quit_id = quit_item.id().clone();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        // Processa eventos de clique no menu da bandeja
        if let Ok(menu_event) = MenuEvent::receiver().try_recv() {
            if menu_event.id == open_id {
                window.set_visible(true);
                window.set_focus();
            } else if menu_event.id == toggle_hs_id {
                let hs = hotspot::get_hotspot_status();
                if hs.active {
                    let _ = hotspot::stop_hotspot();
                } else {
                    let cfg = config::get_settings();
                    let _ = hotspot::start_hotspot(
                        Some(&cfg.hotspot_ssid),
                        Some(&cfg.hotspot_password),
                    );
                }
            } else if menu_event.id == quit_id {
                *control_flow = ControlFlow::Exit;
            }
        }

        // Processa clique direto no ícone da bandeja
        if let Ok(tray_event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click { button, .. } = tray_event {
                if button == tray_icon::MouseButton::Left {
                    window.set_visible(true);
                    window.set_focus();
                }
            }
        }

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                let cfg = config::get_settings();
                if cfg.close_to_tray {
                    window.set_visible(false);
                } else {
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}
