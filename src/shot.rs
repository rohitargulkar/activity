//! Draws the window into a picture file without opening it: activity.exe --shot out.png [options].

use crate::gfx;
use crate::message;
use crate::model::World;
use crate::ui::{Key, Ui, View};
use crate::waste::Answer;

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
    // The small message: --message "Title|Text|Name|Quit", and with --always its third button.
    if let Some(m) = value("--message") {
        let part = |i: usize| m.split('|').nth(i).unwrap_or_default().to_string();
        let mut buttons = vec![("Ignore".to_string(), Answer::Ignore), (part(3), Answer::Yes)];
        if has("--always") {
            buttons.insert(1, ("Always Quit".into(), Answer::Always));
        }
        let m = message::Message { title: part(0), text: part(1), icon: value("--icon").unwrap_or_default(), name: part(2), buttons };
        let tall = message::height(&mut gfx::on_picture(&kit, 8, 8, 96.0 * scale)?.0, &m);
        let (mut canvas, picture) = gfx::on_picture(&kit, (348.0 * scale) as u32, (tall * scale) as u32, 96.0 * scale)?;
        canvas.begin();
        message::paint(&mut canvas, &m, tall, has("--dark"), None, None);
        canvas.end()?;
        return gfx::save(&kit, &picture, &out);
    }
    if has("--storage") {
        (ui.storage, ui.store, ui.store_picked) = (true, crate::storage::demo(), value("--place"));
        if has("--unfold") {
            ui.key(&world, Key::Right);
            ui.store.places[2].note = "This project is being built right now. Try again when that is done.".into();
        }
    }
    if has("--choices") {
        ui.keep = true;
        ui.choices = vec![("a".into(), "Widgets".into(), true), ("b".into(), "Idle chats".into(), true), ("c".into(), "HP helpers, when busy".into(), false)];
    }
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
