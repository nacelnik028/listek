//! Ikona: nakřivo položený lístek se žlutým tahem. Jen `std`, používá ji i `build.rs`.

/// Pixely RGBA o straně `size`.
pub fn pixels(size: u32) -> Vec<u8> {
    const FINE: u32 = 4;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0.0_f32; 4];
            for s in 0..FINE * FINE {
                let at = |v: u32, sub: u32| (v as f32 + (sub as f32 + 0.5) / FINE as f32) / size as f32;
                if let Some(color) = color_at(at(x, s % FINE), at(y, s / FINE), size) {
                    for (total, c) in sum.iter_mut().zip(color) {
                        *total += c;
                    }
                    sum[3] += 1.0;
                }
            }
            let hits = sum[3].max(1.0);
            out.extend([sum[0], sum[1], sum[2]].map(|c| (c / hits).round() as u8));
            out.push((sum[3] / (FINE * FINE) as f32 * 255.0).round() as u8);
        }
    }
    out
}

fn color_at(x: f32, y: f32, size: u32) -> Option<[f32; 3]> {
    const PAPER: [f32; 3] = [252.0, 251.0, 246.0];
    const EDGE: [f32; 3] = [122.0, 134.0, 164.0];
    const INK: [f32; 3] = [46.0, 66.0, 128.0];
    const YELLOW: [f32; 3] = [255.0, 214.0, 41.0];
    const FOLD: [f32; 3] = [206.0, 216.0, 232.0];

    // Lístek je pootočený, souřadnice převedeme do jeho roviny.
    let (sin, cos) = (-0.10_f32).sin_cos();
    let (dx, dy) = (x - 0.5, y - 0.5);
    let (u, v) = (dx * cos + dy * sin + 0.5, dy * cos - dx * sin + 0.5);
    let (left, right, top, bottom) = (0.15, 0.85, 0.07, 0.93);
    if !(left..right).contains(&u) || !(top..bottom).contains(&v) {
        return None;
    }
    let corner = (right - u) + (bottom - v);
    if corner < 0.20 {
        return None;
    }
    if corner < 0.27 {
        return Some(FOLD);
    }
    let edge = (1.1 / size as f32).max(0.022);
    if u - left < edge || right - u < edge || v - top < edge || bottom - v < edge {
        return Some(EDGE);
    }
    let marker = 0.40 - 0.10 * (u - 0.5);
    if (0.22..0.79).contains(&u) && (v - marker).abs() < 0.115 {
        let word = size >= 24 && (0.29..0.70).contains(&u) && (v - 0.40).abs() < 0.03;
        return Some(if word { INK } else { YELLOW });
    }
    let line = |at: f32, to: f32| (0.25..to).contains(&u) && (v - at).abs() < 0.026;
    if line(0.20, 0.60) || line(0.62, 0.74) || (size >= 24 && line(0.75, 0.58)) {
        return Some(INK);
    }
    Some(PAPER)
}
