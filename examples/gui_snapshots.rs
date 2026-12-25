use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use freya::prelude::Size2D;
use freya_testing::prelude::TestingRunner;
use unity_font_kit::session::ScanDepth;
use unity_font_kit::{progress, session};

const TYPED: &str = "Привіт, рибалко!";

fn settle(runner: &mut TestingRunner, millis: u64) {
    runner.poll(Duration::from_millis(20), Duration::from_millis(millis));
}

fn click(runner: &mut TestingRunner, scale: f64, (x, y): (f64, f64)) {
    let point = (x * scale, y * scale);
    runner.move_cursor(point);
    runner.click_cursor(point);
    settle(runner, 100);
}

fn shoot(
    runner: &mut TestingRunner,
    (out, scale): (&Path, f64),
    name: &str,
    at: Option<(f64, f64)>,
) {
    if let Some(point) = at {
        click(runner, scale, point);
        settle(runner, 3000);
    }
    runner.render_to_file(out.join(name));
}

fn prepare(game: &Path, fonts: &[PathBuf]) -> Result<()> {
    let (mut library, record) = session::add_game(&session::load_library()?, game)?;
    library.last_opened = Some(record.id.clone());
    session::save_library(&library)?;
    let letters = session::letters_from_preset("uk")?;
    for font in fonts {
        session::add_font_file(font, &letters)?;
    }
    let mut view = session::scan(&record, ScanDepth::Fast, &letters, &progress::silent)?;
    let keys: Vec<session::FontKey> = view
        .plan
        .iter()
        .flat_map(|plan| plan.fonts.iter())
        .filter(|entry| entry.texts > 0)
        .map(session::FontKey::of)
        .collect();
    for (key, font) in keys.iter().zip(fonts.iter().cycle()) {
        view = session::set_source(&view, key, Some(font.clone()))?;
    }
    session::apply(&view, &progress::silent)?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let out = Path::new(&args[1]);
    std::fs::create_dir_all(out)?;
    let scale: f64 = args[3].parse()?;
    let fonts: Vec<PathBuf> = args[4..].iter().map(PathBuf::from).collect();
    prepare(Path::new(&args[2]), &fonts)?;
    let (mut runner, _) = TestingRunner::new(
        unity_font_kit::gui::app,
        Size2D::new(1180. * scale as f32, 700. * scale as f32),
        |_| {},
        scale,
    );
    settle(&mut runner, 3000);
    let out = (out, scale);
    shoot(&mut runner, out, "1-game.png", None);
    shoot(&mut runner, out, "2-games.png", Some((60., 28.)));
    click(&mut runner, scale, (700., 560.));
    shoot(&mut runner, out, "3-font.png", Some((300., 607.)));
    shoot(&mut runner, out, "4-back.png", Some((32., 28.)));
    click(&mut runner, scale, (400., 84.));
    runner.write_text(TYPED);
    settle(&mut runner, 600);
    shoot(&mut runner, out, "5-typed.png", None);
    shoot(&mut runner, out, "6-mark.png", Some((980., 84.)));
    Ok(())
}
