//! Draws the window into a picture file without opening it: activity.exe --shot out.png [options].

use crate::gfx;
use crate::model::World;
use crate::ui::{Key, Ui, View};

pub fn run(args: &[String]) -> windows::core::Result<()> {
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let has = |name: &str| args.iter().any(|a| a == name);
    let out = value("--shot").unwrap_or_else(|| "shot.png".into());
    let (w, h) = value("--size").and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(980.0), b.parse().unwrap_or(680.0)))).unwrap_or((980.0f32, 680.0f32));
    let scale: f32 = value("--scale").and_then(|s| s.parse().ok()).unwrap_or(1.25);
    let world = if has("--demo") {
        crate::demo::world()
    } else {
        let mut world = World::default();
        for _ in 0..value("--looks").and_then(|s| s.parse().ok()).unwrap_or(3) {
            world.tick();
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        world
    };
    let mut ui = Ui::default();
    (ui.dark, ui.active, ui.motion, ui.inspector) = (has("--dark"), !has("--behind"), false, !has("--no-inspector"));
    if has("--cpu") {
        ui.key(&world, Key::View(View::Processor));
    }
    if let Some(span) = value("--span").and_then(|s| s.parse().ok()) {
        ui.span = span;
    }
    ui.picked = value("--pick");
    if let Some(id) = value("--open") {
        ui.open.insert(id);
    }
    if let Some(text) = value("--search") {
        ui.typed(&text);
    }
    let kit = gfx::Kit::new()?;
    let (wide, tall) = ((w * scale).round() as u32, (h * scale).round() as u32);
    let (mut canvas, picture) = gfx::on_picture(&kit, wide, tall, 96.0 * scale)?;
    let now = world.points.back().map_or(0, |p| p.at);
    // Twice or more: the icons come some at a time.
    for i in 0..12 {
        if i == 1 {
            // Now it is known where things are.
            if let Some((x, y)) = value("--click").and_then(|s| s.split_once(',').map(|(a, b)| (a.parse().unwrap_or(0.0), b.parse().unwrap_or(0.0)))) {
                ui.press(&world, x, y);
                println!("{:?}", ui.release(&world, x, y));
            }
            if let Some((x, y)) = value("--mouse").and_then(|s| s.split_once(',').map(|(a, b)| (a.parse().unwrap_or(0.0), b.parse().unwrap_or(0.0)))) {
                ui.moved(&world, x, y);
            }
        }
        canvas.begin();
        let more = ui.paint(&mut canvas, &world, w, h, i as f64 * 0.1, now);
        canvas.end()?;
        if i > 1 && !more {
            break;
        }
    }
    gfx::save(&kit, &picture, &out)
}
