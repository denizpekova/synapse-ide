mod orchestrator;
mod protocol;
mod providers;
mod quota;
mod server;
mod subscriptions;
mod updater;

use server::{start_local_server, AppState};
use std::sync::{Arc, Mutex};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::{Icon, Theme, WindowBuilder},
};
use wry::WebViewBuilder;

fn main() -> wry::Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Tokio runtime başlatılamadı");

    let shared = Arc::new(Mutex::new(AppState::new()));
    let port = rt.block_on(start_local_server(shared));
    let url = format!("http://127.0.0.1:{port}");

    let event_loop = EventLoop::new();
    let app_icon = build_synapse_window_icon();

    let window = WindowBuilder::new()
        .with_title("Synapse — Açık Kaynak Otonom IDE")
        .with_inner_size(LogicalSize::new(1420.0, 880.0))
        .with_min_inner_size(LogicalSize::new(980.0, 640.0))
        .with_theme(Some(Theme::Dark))
        .with_window_icon(app_icon)
        .build(&event_loop)
        .expect("Pencere oluşturulamadı");

    let _webview = WebViewBuilder::new()
        .with_url(&url)
        .with_background_color((25, 25, 24, 255))
        .build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}

fn build_synapse_window_icon() -> Option<Icon> {
    const SIZE: u32 = 64;
    let size = SIZE as usize;
    let mut buf = vec![0u8; size * size * 4];
    let s = size as f32;
    let cx = s * 0.5;
    let cy = s * 0.5;
    let r_box = s * 0.44;
    let corner = s * 0.14;

    let hex_r = s * 0.30;
    let mut verts = [(0.0f32, 0.0f32); 6];
    for i in 0..6 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_2;
        verts[i] = (cx + hex_r * ang.cos(), cy + hex_r * ang.sin());
    }

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let qx = (px - cx).abs() - (r_box - corner);
            let qy = (py - cy).abs() - (r_box - corner);
            let sdf = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner;
            if sdf > 1.0 {
                continue;
            }
            let bg_alpha = (1.0 - sdf).clamp(0.0, 1.0);
            let (mut r, mut g, mut b) = if sdf > -1.8 {
                (62.0f32, 76.0f32, 70.0f32)
            } else {
                (25.0f32, 27.0f32, 26.0f32)
            };

            let mut min_d = 999.0f32;
            for i in 0..6 {
                let a = verts[i];
                let b_pt = verts[(i + 1) % 6];
                min_d = min_d.min(dist_seg(px, py, a.0, a.1, b_pt.0, b_pt.1));
            }
            for &vi in &[1usize, 3, 5] {
                let v = verts[vi];
                min_d = min_d.min(dist_seg(px, py, cx, cy, v.0, v.1));
            }

            let stroke_w = s * 0.042;
            if min_d < stroke_w + 1.0 {
                let t = (1.0 - (min_d - stroke_w).max(0.0)).clamp(0.0, 1.0);
                r = r * (1.0 - t) + 100.0 * t;
                g = g * (1.0 - t) + 217.0 * t;
                b = b * (1.0 - t) + 166.0 * t;
            }

            let dc = (px - cx).hypot(py - cy);
            let dot_r = s * 0.065;
            if dc < dot_r + 1.0 {
                let t = (1.0 - (dc - dot_r).max(0.0)).clamp(0.0, 1.0);
                r = r * (1.0 - t) + 236.0 * t;
                g = g * (1.0 - t) + 245.0 * t;
                b = b * (1.0 - t) + 240.0 * t;
            }

            let idx = (y * size + x) * 4;
            buf[idx] = r.round() as u8;
            buf[idx + 1] = g.round() as u8;
            buf[idx + 2] = b.round() as u8;
            buf[idx + 3] = (bg_alpha * 255.0).round() as u8;
        }
    }

    Icon::from_rgba(buf, SIZE, SIZE).ok()
}

fn dist_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let apx = px - ax;
    let apy = py - ay;
    let ab2 = abx * abx + aby * aby;
    let t = if ab2 > 0.0 {
        ((apx * abx + apy * aby) / ab2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - (ax + abx * t)).hypot(py - (ay + aby * t))
}
