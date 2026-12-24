use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::disk;
use crate::downloads;
use crate::game::folder::{self, Backend, Game};

use super::state;

const LIBRARY_FILE: &str = "games.json";
const UNREADABLE_FILE: &str = "games.unreadable.json";
const DATA_SUFFIX: &str = "_Data";
// Long enough to tell game folders apart, short enough for Windows' 260-character paths.
const ID_HASH: usize = 8;
const ID_NAME: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRecord {
    pub id: String,
    /// The folder that holds the game's data folder.
    pub folder: PathBuf,
    pub name: String,
    pub unity_version: String,
    pub backend: Backend,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    pub games: Vec<GameRecord>,
    pub folders: Vec<PathBuf>,
}

pub fn load_library() -> Result<Library> {
    read_library(&downloads::find_home()?)
}

pub fn save_library(library: &Library) -> Result<()> {
    write_library(&downloads::find_home()?, library)
}

pub(crate) fn read_library(home: &Path) -> Result<Library> {
    let path = home.join(LIBRARY_FILE);
    if !path.exists() {
        return Ok(Library::default());
    }
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("Cannot read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("Cannot read {}", path.display()))
}

pub(crate) fn write_library(home: &Path, library: &Library) -> Result<()> {
    let path = home.join(LIBRARY_FILE);
    // The window goes on with an empty list when it cannot read the file; the games in it must survive that.
    if read_library(home).is_err() {
        std::fs::rename(&path, home.join(UNREADABLE_FILE))
            .with_context(|| format!("Cannot rename {}", path.display()))?;
    }
    state::write_json(&path, library)
}

pub fn add_game(library: &Library, path: &Path) -> Result<(Library, GameRecord)> {
    Ok(add_record(library, read_game(path)?))
}

/// The folder the changed files are named from.
pub fn find_data_folder(record: &GameRecord) -> Result<PathBuf> {
    Ok(folder::locate(&record.folder)?.data_dir)
}

/// Reading a game takes a while; the library it goes into is taken only once it is read.
pub fn read_game(path: &Path) -> Result<GameRecord> {
    Ok(make_record(&folder::locate(path)?))
}

#[must_use]
pub fn add_record(library: &Library, record: GameRecord) -> (Library, GameRecord) {
    if let Some(known) = library.games.iter().find(|game| game.id == record.id) {
        return (library.clone(), known.clone());
    }
    let mut games = library.games.clone();
    games.push(record.clone());
    (
        Library {
            games,
            ..library.clone()
        },
        record,
    )
}

/// The project stays, so adding the game again brings its choices and backups back.
pub fn remove_game(library: &Library, id: &str) -> Result<Library> {
    if !library.games.iter().any(|game| game.id == id) {
        bail!("No game {id} in the list");
    }
    Ok(Library {
        games: library
            .games
            .iter()
            .filter(|game| game.id != id)
            .cloned()
            .collect(),
        ..library.clone()
    })
}

// Steam keeps games three levels below the library folder: steamapps/common/<game>.
const SEARCH_DEPTH: usize = 3;

pub fn find_games(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut games: Vec<PathBuf> = folders
        .iter()
        .flat_map(|root| find_below(root, SEARCH_DEPTH))
        .collect();
    games.sort();
    games.dedup();
    games
}

/// A game folder is not searched further: its own folders are not games.
fn find_below(dir: &Path, depth: usize) -> Vec<PathBuf> {
    if depth == 0 {
        return Vec::new();
    }
    list_dirs(dir)
        .into_iter()
        .flat_map(|child| match is_game_folder(&child) {
            true => vec![child],
            false => find_below(&child, depth - 1),
        })
        .collect()
}

fn list_dirs(path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}

fn is_game_folder(dir: &Path) -> bool {
    !folder::is_data_dir(dir) && folder::find_data_dir(dir).is_ok()
}

#[must_use]
pub(crate) fn make_record(game: &Game) -> GameRecord {
    let folder = game
        .data_dir
        .parent()
        .unwrap_or(&game.data_dir)
        .to_path_buf();
    let name = name_game(&game.data_dir, &folder);
    GameRecord {
        id: make_id(&name, &folder),
        folder,
        name,
        unity_version: game.unity_version.clone(),
        backend: game.backend,
    }
}

/// The data folder is named after the executable; the game folder's name reads as people write it.
fn name_game(data_dir: &Path, folder: &Path) -> String {
    let named = disk::file_name(folder);
    if !named.is_empty() {
        return named;
    }
    let data = disk::file_name(data_dir);
    data.strip_suffix(DATA_SUFFIX).unwrap_or(&data).to_string()
}

#[must_use]
pub(crate) fn make_id(name: &str, folder: &Path) -> String {
    use sha2::Digest;
    let dashed: String = name
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { '-' })
        .collect();
    let words: Vec<&str> = dashed.split('-').filter(|part| !part.is_empty()).collect();
    let slug: String = words.join("-").chars().take(ID_NAME).collect();
    let digest: String = Sha256::digest(folder.to_string_lossy().as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let hash = &digest[..ID_HASH];
    match slug.is_empty() {
        true => format!("game-{hash}"),
        false => format!("{slug}-{hash}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_library_file_is_an_empty_library() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(read_library(home.path()).unwrap(), Library::default());
    }

    #[test]
    fn an_unreadable_library_file_is_kept_aside() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(LIBRARY_FILE), "{broken").unwrap();
        write_library(home.path(), &Library::default()).unwrap();
        assert_eq!(read_library(home.path()).unwrap(), Library::default());
        let kept = std::fs::read_to_string(home.path().join(UNREADABLE_FILE)).unwrap();
        assert_eq!(kept, "{broken");
    }
}
