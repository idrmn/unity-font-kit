use std::path::PathBuf;

use freya::prelude::{WritableUtils, spawn};

use super::status;
use super::tasks;
use super::ui::{Dialog, Ui};
use crate::session::{self, FontKey, FontStatus, GameRecord, GameState, GameView, ScanDepth};

pub fn scan(ui: Ui, depth: ScanDepth) {
    let Some(record) = ui.view.peek().as_ref().map(|game| game.record.clone()) else {
        return;
    };
    let letters = ui.current_letters();
    let mut view = ui.view;
    let label = match depth {
        ScanDepth::Deep => "Reading every game file",
        ScanDepth::Fast => "Looking for fonts",
    };
    tasks::run_stoppable(
        ui,
        label,
        move |progress| session::scan(&record, depth, &letters, progress),
        move |scanned| view.set(Some(scanned)),
    );
}

fn find_obstacle(record: &GameRecord) -> Option<String> {
    if session::is_game_running(record) {
        return Some("Close the game first.".to_string());
    }
    if !session::can_write(record) {
        let how = if cfg!(windows) {
            "Close ufk, then right-click it and choose Run as administrator."
        } else {
            "Give your user write access to the game folder."
        };
        return Some(format!(
            "ufk cannot change the files in this game folder. {how}"
        ));
    }
    None
}

fn open_for_writing(ui: Ui) -> Option<GameView> {
    let game = ui.view.peek().clone()?;
    let mut dialog = ui.dialog;
    match find_obstacle(&game.record) {
        Some(obstacle) => {
            dialog.set(Dialog::Notice(obstacle));
            None
        }
        None => Some(game),
    }
}

pub fn apply(ui: Ui) {
    let Some(game) = open_for_writing(ui) else {
        return;
    };
    let (mut view, mut done) = (ui.view, ui.done);
    tasks::run(
        ui,
        "Applying fonts",
        move |progress| session::apply(&game, progress),
        move |applied| {
            done.set(describe_apply(&applied));
            view.set(Some(applied));
        },
    );
}

fn describe_apply(applied: &GameView) -> Option<String> {
    let failed = applied
        .statuses
        .values()
        .filter(|status| matches!(status, FontStatus::Error(_)))
        .count();
    match failed {
        0 if applied.state == GameState::Original => None,
        0 => Some("Start the game to check them.".to_string()),
        count => Some(format!("{} failed", status::count_of(count, "font"))),
    }
}

pub fn mark(ui: Ui, keys: Vec<FontKey>) {
    let Some(game) = open_for_writing(ui) else {
        return;
    };
    let mut view = ui.view;
    tasks::run_stoppable(
        ui,
        "Marking the fonts",
        move |progress| session::mark_fonts(&game, &keys, progress),
        move |marked| view.set(Some(marked)),
    );
}

pub fn unmark(ui: Ui) {
    let Some(game) = open_for_writing(ui) else {
        return;
    };
    let mut view = ui.view;
    tasks::run(
        ui,
        "Taking the marks out",
        move |_| session::unmark_fonts(&game),
        move |unmarked| view.set(Some(unmarked)),
    );
}

pub fn restore(ui: Ui) {
    let Some(game) = open_for_writing(ui) else {
        return;
    };
    let mut view = ui.view;
    tasks::run(
        ui,
        "Restoring the original files",
        move |_| session::restore(&game),
        move |restored| view.set(Some(restored)),
    );
}

pub fn take_update(ui: Ui) {
    let Some(game) = ui.view.peek().clone() else {
        return;
    };
    let mut view = ui.view;
    let letters = ui.current_letters();
    tasks::run(
        ui,
        "Taking the new game files",
        move |progress| session::take_update(&game, &letters, progress),
        move |applied| view.set(Some(applied)),
    );
}

pub fn clear_choices(ui: Ui) {
    let Some(game) = ui.view.peek().clone() else {
        return;
    };
    let mut view = ui.view;
    tasks::run(
        ui,
        "Clearing your choices",
        move |_| session::clear_choices(&game),
        move |cleared| view.set(Some(cleared)),
    );
}

pub fn discard_changes(ui: Ui) {
    let Some(game) = ui.view.peek().clone() else {
        return;
    };
    let (mut view, mut preset, mut chars) = (ui.view, ui.preset, ui.chars);
    let mut custom_letters = ui.custom_letters;
    tasks::run(
        ui,
        "Putting back your applied choices",
        move |_| {
            let discarded = session::discard_changes(&game)?;
            let custom = session::read_custom_letters(&discarded).unwrap_or_default();
            Ok((discarded, custom))
        },
        move |(discarded, custom)| {
            custom_letters.set(custom);
            preset.set(discarded.letters.preset.clone());
            chars.set(session::join_text(&discarded.letters));
            view.set(Some(discarded));
        },
    );
}

pub fn choose_source(ui: Ui, key: FontKey, source: Option<PathBuf>) {
    let Some(game) = ui.view.peek().clone() else {
        return;
    };
    let mut view = ui.view;
    tasks::run(
        ui,
        "Saving your choice",
        move |_| session::set_source(&game, &key, source),
        move |next| view.set(Some(next)),
    );
}

pub fn export_patch(ui: Ui) {
    let Some(game) = ui.view.peek().clone() else {
        return;
    };
    let mut dialog = ui.dialog;
    spawn(async move {
        let Some(target) = rfd::AsyncFileDialog::new()
            .set_title("Save patch")
            .set_file_name(format!("{} fonts.zip", game.record.name))
            .save_file()
            .await
        else {
            return;
        };
        let target = target.path().to_path_buf();
        let now = ui.view.peek().clone();
        let Some(game) = now.filter(|now| now.record.id == game.record.id) else {
            return;
        };
        tasks::run(
            ui,
            "Making the zip",
            move |progress| session::export(&game, &target, progress),
            move |saved| dialog.set(Dialog::Notice(format!("Saved {}", saved.display()))),
        );
    });
}

pub fn save_fonts(ui: Ui, keys: Vec<FontKey>) {
    let Some(game) = ui.view.peek().clone() else {
        return;
    };
    let mut dialog = ui.dialog;
    spawn(async move {
        let Some(folder) = rfd::AsyncFileDialog::new()
            .set_title("Save fonts")
            .pick_folder()
            .await
        else {
            return;
        };
        let folder = folder.path().to_path_buf();
        if *dialog.peek() == Dialog::SaveFonts {
            dialog.set(Dialog::None);
        }
        let shown = folder.display().to_string();
        tasks::run(
            ui,
            "Saving font files",
            move |_| session::save_font_files(&game, &keys, &folder),
            move |(written, failed)| {
                let files = status::count_of(written.len(), "file");
                let saved = format!("Saved {files} to {shown}");
                dialog.set(Dialog::Notice(match failed.is_empty() {
                    true => saved,
                    false => format!("{saved}. Not saved:\n{}", failed.join("\n")),
                }));
            },
        );
    });
}
