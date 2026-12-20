#[cfg(windows)]
#[path = "src/icon.rs"]
mod icon;

#[cfg(target_os = "windows")]
use std::fs;
#[cfg(target_os = "windows")]
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    // Release version: `VERSION` (may have 4 parts, e.g. 0.5.5.1); Cargo.toml only allows 3.
    println!("cargo:rerun-if-changed=VERSION");
    let version = std::fs::read_to_string("VERSION")
        .map(|v| v.trim().to_string())
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=SYNAPSE_VERSION={version}");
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
    let rgba = icon::render_synapse_rgba(SIZE);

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
