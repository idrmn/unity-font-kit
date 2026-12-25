use std::path::PathBuf;

use freya::prelude::{WritableUtils, spawn, spawn_forever};

use super::tasks;
use super::ui::{Dialog, Ui};
use crate::crash;
use crate::session::{self, GameRecord, GameState};

pub fn open_last(ui: Ui) {
    let Some(id) = ui
        .library
        .peek()
        .game_to_open()
        .map(|record| record.id.clone())
    else {
        return;
    };
    spawn_forever(async move { open_game(ui, &id) });
}

pub fn open_game(ui: Ui, id: &str) {
    let found = ui
        .library
        .peek()
        .games
        .iter()
        .find(|game| game.id == id)
        .cloned();
    let Some(record) = found else {
        return;
    };
    if ui.busy.peek().is_some() {
        return;
    }
    let asked = record.clone();
    tasks::run(
        ui,
        "Opening the game",
        move |_| {
            Ok(session::open_game(&record).map(|opened| {
                let custom = session::read_custom_letters(&opened).unwrap_or_default();
                (opened, custom)
            }))
        },
        move |read| {
            let mut dialog = ui.dialog;
            let (opened, custom) = match read {
                Ok(read) => read,
                Err(failure) => {
                    return dialog.set(Dialog::Unopened(asked, crash::describe(&failure)));
                }
            };
            let mut custom_letters = ui.custom_letters;
            let (mut page, mut search, mut scroll) = (ui.page, ui.search, ui.list_scroll);
            let (mut preset, mut chars, mut view) = (ui.preset, ui.chars, ui.view);
            custom_letters.set(custom);
            page.set(None);
            search.set(String::new());
            scroll.scroll_to_y(0);
            if let GameState::Updated { files } = &opened.state {
                dialog.set(Dialog::Updated(files.clone()));
            }
            preset.set(opened.letters.preset.clone());
            chars.set(session::join_text(&opened.letters));
            remember_open(ui, &opened.record.id);
            view.set(Some(opened));
        },
    );
}

fn remember_open(ui: Ui, id: &str) {
    let (mut library, mut error) = (ui.library, ui.error);
    let mut next = ui.latest_library();
    if next.last_opened.as_deref() == Some(id) {
        return;
    }
    next.last_opened = Some(id.to_string());
    match session::save_library(&next) {
        Ok(()) => library.set(next),
        Err(failure) => error.set(Some(crash::describe(&failure))),
    }
}

pub fn remove_game(ui: Ui, record: &GameRecord) {
    let mut dialog = ui.dialog;
    dialog.set(Dialog::None);
    let removed = record.clone();
    let id = record.id.clone();
    tasks::run(
        ui,
        "Removing the game",
        move |_| session::remove_game_data(&removed),
        move |()| drop_from_library(ui, &id),
    );
}

fn drop_from_library(ui: Ui, id: &str) {
    let (mut library, mut view, mut page, mut error) = (ui.library, ui.view, ui.page, ui.error);
    let removed = session::remove_game(&ui.latest_library(), id).and_then(|next| {
        session::save_library(&next)?;
        Ok(next)
    });
    match removed {
        Ok(next) => {
            library.set(next);
            let was_open = view
                .peek()
                .as_ref()
                .is_some_and(|game| game.record.id == id);
            if was_open {
                view.set(None);
                page.set(None);
                open_last(ui);
            }
        }
        Err(failure) => error.set(Some(crash::describe(&failure))),
    }
}

pub async fn find_games(ui: Ui, folders: Vec<PathBuf>) {
    let (mut found_games, mut error) = (ui.found_games, ui.error);
    let asked = folders.clone();
    let read = tasks::read_aside(move || Ok(session::find_games(&folders))).await;
    if ui.library.peek().folders != asked {
        return;
    }
    match read {
        Ok(found) => found_games.set(found),
        Err(failure) => error.set(Some(crash::describe(&failure))),
    }
}

pub fn open_find_games(ui: Ui) {
    let mut dialog = ui.dialog;
    dialog.set(Dialog::Folders);
    let folders = ui.library.peek().folders.clone();
    spawn_forever(find_games(ui, folders));
}

pub fn add_folder(ui: Ui) {
    let (mut library, mut error) = (ui.library, ui.error);
    spawn(async move {
        let Some(picked) = rfd::AsyncFileDialog::new()
            .set_title("Add a folder with games")
            .pick_folder()
            .await
        else {
            return;
        };
        let mut next = ui.latest_library();
        let folder = picked.path().to_path_buf();
        if !next.folders.contains(&folder) {
            next.folders.push(folder);
        }
        if let Err(failure) = session::save_library(&next) {
            error.set(Some(crash::describe(&failure)));
        }
        let folders = next.folders.clone();
        library.set(next);
        find_games(ui, folders).await;
    });
}

pub fn remove_folder(ui: Ui, folder: &PathBuf) {
    let (mut library, mut error) = (ui.library, ui.error);
    let mut next = ui.latest_library();
    next.folders.retain(|kept| kept != folder);
    if let Err(failure) = session::save_library(&next) {
        error.set(Some(crash::describe(&failure)));
    }
    spawn_forever(find_games(ui, next.folders.clone()));
    library.set(next);
}

pub fn add_game(ui: Ui) {
    spawn_forever(async move {
        let picked = rfd::AsyncFileDialog::new()
            .set_title("Add game")
            .pick_folder()
            .await;
        if let Some(folder) = picked {
            add_game_folder(ui, folder.path().to_path_buf());
        }
    });
}

fn add_game_folder(ui: Ui, path: PathBuf) {
    let mut error = ui.error;
    tasks::run(
        ui,
        "Reading the game",
        move |_| session::read_game(&path),
        move |record| match store_record(ui, record) {
            Ok(added) => open_game(ui, &added.id),
            Err(failure) => error.set(Some(crash::describe(&failure))),
        },
    );
}

pub fn add_to_library(ui: Ui, path: PathBuf) {
    let mut error = ui.error;
    spawn(async move {
        let read = tasks::read_aside(move || session::read_game(&path)).await;
        match read.and_then(|record| store_record(ui, record)) {
            Ok(added) if ui.view.peek().is_none() => open_game(ui, &added.id),
            Ok(_) => {}
            Err(failure) => error.set(Some(crash::describe(&failure))),
        }
    });
}

fn store_record(ui: Ui, record: GameRecord) -> anyhow::Result<GameRecord> {
    let mut library = ui.library;
    let (next, added) = session::add_record(&ui.latest_library(), record);
    session::save_library(&next)?;
    library.set(next);
    Ok(added)
}
