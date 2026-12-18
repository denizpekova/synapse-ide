#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod checkpoint;
mod icon;
mod orchestrator;
mod protocol;
mod providers;
mod quota;
mod server;
mod subscriptions;
mod updater;

use server::{AppState, start_local_server};
use std::sync::{Arc, Mutex};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Icon, ResizeDirection, Theme, WindowBuilder},
};
#[cfg(windows)]
use tao::platform::windows::WindowBuilderExtWindows;
use wry::WebViewBuilder;

fn main() -> wry::Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Tokio runtime başlatılamadı");

    let shared = Arc::new(Mutex::new(AppState::new()));
    let port = rt.block_on(start_local_server(shared));
    let url = format!("http://127.0.0.1:{port}");

    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let app_icon = Icon::from_rgba(icon::render_synapse_rgba(64), 64, 64).ok();

    let mut wb = WindowBuilder::new()
        .with_title("Synapse — Açık Kaynak Otonom IDE")
        .with_inner_size(LogicalSize::new(1420.0, 880.0))
        .with_min_inner_size(LogicalSize::new(980.0, 640.0))
        .with_visible(false)
        .with_decorations(!cfg!(windows))
        .with_theme(Some(Theme::Dark))
        .with_window_icon(app_icon.clone());
    #[cfg(windows)]
    {
        wb = wb.with_taskbar_icon(app_icon);
    }
    let window = wb
        .build(&event_loop)
        .expect("Pencere oluşturulamadı");

    let proxy = event_loop.create_proxy();
    let page = format!("{url}/");
    let builder = WebViewBuilder::new()
        .with_url(&url)
        .with_background_color((5, 5, 7, 255))
        .with_ipc_handler(move |request| {
            let uri = request.uri().to_string();
            let body = request.into_body();
            if body == "app_ready" || (cfg!(windows) && uri == page) {
                let _ = proxy.send_event(body);
            }
        });
    #[cfg(windows)]
    let builder = builder.with_initialization_script("window.synapseFrame = true;");
    let webview = builder.build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } if cfg!(windows) => {
                let _ = webview
                    .evaluate_script(&format!("window.syncFrame?.({})", window.is_maximized()));
            }
            Event::UserEvent(command) => match command.as_str() {
                "app_ready" => {
                    window.set_visible(true);
                    window.set_focus();
                }
                "close" => *control_flow = ControlFlow::Exit,
                "minimize" => window.set_minimized(true),
                "maximize" => window.set_maximized(!window.is_maximized()),
                "drag" => {
                    let _ = window.drag_window();
                }
                other => {
                    let dir = match other {
                        "resize:n" => Some(ResizeDirection::North),
                        "resize:s" => Some(ResizeDirection::South),
                        "resize:e" => Some(ResizeDirection::East),
                        "resize:w" => Some(ResizeDirection::West),
                        "resize:ne" => Some(ResizeDirection::NorthEast),
                        "resize:nw" => Some(ResizeDirection::NorthWest),
                        "resize:se" => Some(ResizeDirection::SouthEast),
                        "resize:sw" => Some(ResizeDirection::SouthWest),
                        _ => None,
                    };
                    if let Some(dir) = dir {
                        let _ = window.drag_resize_window(dir);
                    }
                }
            },
            _ => {}
        }
    });
}
