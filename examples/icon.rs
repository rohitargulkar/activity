//! Draws the app's icon, the graph on a white tile, and writes activity.ico: cargo run --example icon
#[allow(dead_code)]
#[path = "../src/gfx.rs"]
mod gfx;
use gfx::*;

fn main() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    let kit = Kit::new().unwrap();
    let mut files = Vec::new();
    for size in [256u32, 128, 64, 48, 32, 24, 20, 16] {
        let (mut c, picture) = on_picture(&kit, size, size, 96.0).unwrap();
        let s = size as f32;
        let edge = if size < 40 { s * 0.02 } else { s * 0.07 };
        let tile = rect(edge, edge, s - 2.0 * edge, s - 2.0 * edge);
        let round = tile.w * 0.23;
        c.begin();
        if size >= 48 {
            for i in 1..=6 {
                let far = i as f32 * s * 0.006;
                c.round(Rect { x: tile.x - far, y: tile.y - far + s * 0.012, w: tile.w + 2.0 * far, h: tile.h + 2.0 * far }, round + far, Ink(0.0, 0.0, 0.0, 0.03));
            }
        }
        c.round(tile, round, Ink::hex(0xFFFFFF));
        // How far the tile reaches up and down at x: round corners, straight between.
        let bounds = |x: f32| {
            let near = (x - tile.x).min(tile.right() - x).clamp(0.0, round);
            let cut = round - (round * round - (round - near) * (round - near)).max(0.0).sqrt();
            (tile.y + cut, tile.bottom() - cut)
        };
        let wave = |level: f32, high: f32, turn: f32, u: f32| 1.0 - level - high * (u * 6.0 + turn).sin() - 0.10 * u;
        let layers: [(f32, f32, f32, u32); 4] = [(0.56, 0.085, 0.4, 0xFF9500), (0.40, 0.055, 0.9, 0xAF52DE), (0.27, 0.045, 1.5, 0x007AFF), (0.13, 0.025, 2.2, 0x8E8E93)];
        for (level, high, turn, colour) in layers {
            let steps = 220;
            let (mut top, mut low) = (Vec::new(), Vec::new());
            for k in 0..=steps {
                let u = k as f32 / steps as f32;
                let x = tile.x + u * tile.w;
                let (a, b) = bounds(x);
                top.push((x, (tile.y + wave(level, high, turn, u) * tile.h).clamp(a, b)));
                low.push((x, b));
            }
            low.reverse();
            top.extend(low);
            c.fill_path(&c.path(&top, true).unwrap(), Ink::hex(colour));
        }
        c.outline(tile, round, (s / 256.0).max(0.6), Ink(0.0, 0.0, 0.0, 0.16));
        c.end().unwrap();
        let path = std::env::temp_dir().join(format!("activity-icon-{size}.png"));
        save(&kit, &picture, &path.to_string_lossy()).unwrap();
        files.push((size, std::fs::read(&path).unwrap()));
        if size == 256 { let _ = std::fs::create_dir_all("assets"); std::fs::copy(&path, "assets/activity.png").unwrap(); }
        let _ = std::fs::remove_file(path);
    }
    // The file: how many pictures, where each one is, then the pictures.
    let mut ico = vec![0, 0, 1, 0, files.len() as u8, 0];
    let mut place = 6 + 16 * files.len() as u32;
    for (size, data) in &files {
        let side = if *size == 256 { 0 } else { *size as u8 };
        ico.extend([side, side, 0, 0, 1, 0, 32, 0]);
        ico.extend((data.len() as u32).to_le_bytes());
        ico.extend(place.to_le_bytes());
        place += data.len() as u32;
    }
    files.iter().for_each(|(_, data)| ico.extend(data));
    std::fs::write("assets/activity.ico", ico).unwrap();
}
