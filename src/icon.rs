// The window and Windows executable share the same two orbital rings.
pub fn render_synapse_rgba(size: usize) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(size * size * 4);
    let scale = size as f32 / 36.0;
    for y in 0..size {
        for x in 0..size {
            let x = (x as f32 + 0.5) / scale - 18.0;
            let y = (y as f32 + 0.5) / scale - 18.0;
            let u = (x + y) * std::f32::consts::FRAC_1_SQRT_2;
            let v = (x - y) * std::f32::consts::FRAC_1_SQRT_2;
            let ring = |a: f32, b: f32| {
                let r = (a / 7.0).hypot(b / 16.0);
                let slope = (a / 49.0).hypot(b / 256.0);
                (r - 1.0).abs() * r.max(0.02) / slope.max(0.001)
            };
            let distance = ring(u, v).min(ring(v, u));
            let alpha = ((1.9 - distance) * scale + 0.5).clamp(0.0, 1.0);
            pixels.extend([195, 177, 255, (alpha * 255.0) as u8]);
        }
    }
    pixels
}
