//! Where the time goes: activity.exe --profile out.txt
use std::time::Instant;

pub fn run(path: &str) -> windows::core::Result<()> {
    let mut said = String::new();
    let mut time = |name: &str, times: u32, f: &mut dyn FnMut()| {
        let start = Instant::now();
        for _ in 0..times {
            f();
        }
        said += &format!("{name:<34} {:>8.2} ms\n", start.elapsed().as_secs_f64() * 1000.0 / times as f64);
    };
    let mut buffer = Vec::new();
    let mut world = crate::model::World::default();
    time("first look", 1, &mut || world.tick());
    time("one look", 30, &mut || world.tick());
    time("  the processes", 30, &mut || drop(crate::sample::processes(&mut buffer)));
    time("  the open windows", 30, &mut || drop(crate::windows_open::list()));
    let mut world = crate::demo::world();
    let kit = crate::gfx::Kit::new()?;
    let (mut canvas, _picture) = crate::gfx::on_picture(&kit, 1250, 900, 120.0)?;
    let mut ui = crate::ui::Ui::default();
    let now = crate::demo::NOW;
    let mut clock = 0.0;
    let mut paint = |all: bool, ui: &mut crate::ui::Ui, world: &crate::model::World| {
        clock += 1.0;
        canvas.begin();
        if all { ui.paint(&mut canvas, world, 1000.0, 720.0, clock, now); } else { ui.paint_graph(&mut canvas, world, now + (clock as i64 % 10) * 1_000_000); }
        canvas.end().unwrap();
    };
    time("first picture", 1, &mut || paint(true, &mut ui, &world));
    time("whole picture", 60, &mut || paint(true, &mut ui, &world));
    time("graph only", 200, &mut || paint(false, &mut ui, &world));
    ui.span = 1800;
    paint(true, &mut ui, &world);
    time("graph only, 30 minutes", 200, &mut || paint(false, &mut ui, &world));
    time("whole picture, new numbers", 60, &mut || {
        for g in &mut world.groups { g.memory += 7 << 20; }
        let at = world.points.back().unwrap().at + 10_000_000;
        world.points.push_back(crate::model::Point { at, ..*world.points.back().unwrap() });
        world.tracks.values_mut().for_each(|t| { let (m, c) = (*t.memory.back().unwrap(), *t.cpu.back().unwrap()); t.memory.push_back(m); t.cpu.push_back(c); });
        paint(true, &mut ui, &world);
    });
    let _ = std::fs::write(path, said);
    Ok(())
}
