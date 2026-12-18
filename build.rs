#[cfg(target_os = "windows")]
use std::fs;
#[cfg(target_os = "windows")]
use std::path::Path;

fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rustc-link-lib=advapi32");

        let icon_path = Path::new("assets/synapse.ico");
        if let Some(parent) = icon_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        write_synapse_ico(icon_path);

        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/synapse.ico");
        let _ = res.compile();
    }
}

#[cfg(target_os = "windows")]
fn write_synapse_ico(path: &Path) {
    const SIZE: usize = 64;
    let rgba = render_synapse_rgba(SIZE);

    let xor_size = SIZE * SIZE * 4;
    let and_row_bytes = ((SIZE + 31) / 32) * 4;
    let and_size = and_row_bytes * SIZE;
    let image_bytes = 40 + xor_size + and_size;

    let mut ico = Vec::with_capacity(22 + image_bytes);

    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());

    ico.push(SIZE as u8);
    ico.push(SIZE as u8);
    ico.push(0);
    ico.push(0);
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&(image_bytes as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());

    ico.extend_from_slice(&40u32.to_le_bytes());
    ico.extend_from_slice(&(SIZE as i32).to_le_bytes());
    ico.extend_from_slice(&((SIZE * 2) as i32).to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&0u32.to_le_bytes());
    ico.extend_from_slice(&(xor_size as u32).to_le_bytes());
    ico.extend_from_slice(&0i32.to_le_bytes());
    ico.extend_from_slice(&0i32.to_le_bytes());
    ico.extend_from_slice(&0u32.to_le_bytes());
    ico.extend_from_slice(&0u32.to_le_bytes());

    for y in (0..SIZE).rev() {
        for x in 0..SIZE {
            let idx = (y * SIZE + x) * 4;
            ico.push(rgba[idx + 2]);
            ico.push(rgba[idx + 1]);
            ico.push(rgba[idx]);
            ico.push(rgba[idx + 3]);
        }
    }

    ico.resize(ico.len() + and_size, 0);

    let _ = fs::write(path, ico);
}

#[cfg(target_os = "windows")]
fn render_synapse_rgba(size: usize) -> Vec<u8> {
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

            let mut r = 25.0f32;
            let mut g = 27.0f32;
            let mut b = 26.0f32;

            if sdf > -1.8 {
                r = 62.0;
                g = 76.0;
                b = 70.0;
            }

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
    buf
}

#[cfg(target_os = "windows")]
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
