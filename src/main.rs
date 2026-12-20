#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)]

mod checkpoint;
mod git;
mod icon;
mod mcp;
mod models;
mod orchestrator;
mod protocol;
mod providers;
mod quota;
mod skills;
mod state;
mod subscriptions;
mod ui;
mod updater;
mod workflow;

use gpui::{
    px, size, App, AppContext, Bounds, Focusable, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowOptions,
};
use state::AppState;
use std::sync::{Arc, Mutex};
use ui::icons::SynapseAssets;
use ui::SynapseApp;

fn main() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Tokio runtime başlatılamadı");
    let handle = rt.handle().clone();

    let shared = Arc::new(Mutex::new(AppState::new()));

    gpui_platform::application()
        .with_assets(SynapseAssets)
        .run(move |cx: &mut App| {
        ui::fonts::load_bundled_fonts(cx);
        let bounds = Bounds::centered(None, size(px(1420.0), px(860.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(980.0), px(620.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Synapse".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_decorations: Some(WindowDecorations::Client),
                window_background: WindowBackgroundAppearance::Blurred,
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title("Synapse");
                let view = cx.new(|cx| SynapseApp::new(shared.clone(), handle.clone(), cx));
                window.focus(&view.read(cx).focus_handle(cx), cx);
                view
            },
        )
        .detach();
        cx.activate(true);
    });
}
