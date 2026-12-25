use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use freya::prelude::{
    ScrollConfig, ScrollController, State, use_hook, use_scroll_controller, use_state,
};

use super::sort::Sort;
use super::specimen::Faces;
use crate::session::{self, FontKey, FontOption, GameView, Letters, Library, Progress};

#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    None,
    Folders,
    Updated(Vec<String>),
    Notice(String),
    Restore,
    RemoveGame(session::GameRecord),
    Unopened(session::GameRecord, String),
    SaveFonts,
    Letters,
    Mark,
    ChangedFiles,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Pick {
    #[default]
    Original,
    File(PathBuf),
}

impl Pick {
    #[must_use]
    pub fn file(&self) -> Option<&Path> {
        match self {
            Pick::File(path) => Some(path),
            Pick::Original => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Ui {
    pub library: State<Library>,
    pub view: State<Option<GameView>>,
    pub preset: State<String>,
    pub chars: State<String>,
    pub busy: State<Option<Progress>>,
    pub slow: State<bool>,
    pub stoppable: State<bool>,
    pub error: State<Option<String>>,
    pub done: State<Option<String>>,
    pub dialog: State<Dialog>,
    pub options: State<Option<Result<Vec<FontOption>, String>>>,
    pub page: State<Option<FontKey>>,
    pub visit: State<usize>,
    pub kept: State<Option<Pick>>,
    pub picked: State<Pick>,
    pub found_games: State<Vec<PathBuf>>,
    pub search: State<String>,
    pub letters_draft: State<String>,
    pub custom_letters: State<String>,
    pub ticked: State<Vec<FontKey>>,
    pub sort: State<Sort>,
    pub list_scroll: ScrollController,
    pub statuses: State<HashMap<String, session::GameStatus>>,
    pub sample: State<String>,
    pub faces: State<Faces>,
}

impl fmt::Debug for Ui {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Ui").finish_non_exhaustive()
    }
}

impl Ui {
    #[must_use]
    pub fn latest_library(&self) -> Library {
        session::load_library().unwrap_or_else(|_| self.library.peek().clone())
    }

    pub fn current_letters(&self) -> Letters {
        session::split_text(&self.chars.read(), &self.preset.read())
    }
}

pub fn use_ui() -> Ui {
    let loaded = use_hook(|| session::load_library().map_err(|error| format!("{error:#}")));
    let uk = use_hook(|| {
        session::letters_from_preset("uk").unwrap_or(Letters {
            preset: "uk".to_string(),
            letters: String::new(),
            marks: String::new(),
        })
    });
    Ui {
        library: use_state(|| loaded.clone().unwrap_or_default()),
        view: use_state(|| None),
        preset: use_state(|| "uk".to_string()),
        chars: use_state(|| session::join_text(&uk)),
        busy: use_state(|| None),
        slow: use_state(|| false),
        stoppable: use_state(|| false),
        error: use_state(|| loaded.clone().err()),
        done: use_state(|| None),
        dialog: use_state(|| Dialog::None),
        options: use_state(|| None),
        page: use_state(|| None),
        visit: use_state(|| 0),
        kept: use_state(|| None),
        picked: use_state(Pick::default),
        found_games: use_state(Vec::new),
        search: use_state(String::new),
        letters_draft: use_state(String::new),
        custom_letters: use_state(String::new),
        ticked: use_state(Vec::new),
        sort: use_state(Sort::default),
        list_scroll: use_scroll_controller(ScrollConfig::default),
        statuses: use_state(HashMap::new),
        sample: use_state(String::new),
        faces: use_state(Faces::default),
    }
}
