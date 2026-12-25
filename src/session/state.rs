use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::downloads;
use crate::fonts::font_file::{self, FontCheck};
use crate::game::folder;
use crate::work::build;
use crate::work::plan::{self, Entry, Kind, Plan};
use crate::work::project::{self, Project};

use super::{ChangedFile, FontKey, GameRecord, Letters, changes, letters, specimens};

const PROJECTS: &str = "projects";
const STATE_FILE: &str = "state.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameState {
    Original,
    Applied,
    Updated { files: Vec<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontStatus {
    Unchanged,
    Chosen,
    Applied,
    Error(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameView {
    pub record: GameRecord,
    pub state: GameState,
    pub plan: Option<Plan>,
    pub statuses: HashMap<FontKey, FontStatus>,
    pub notes: HashMap<FontKey, Vec<String>>,
    pub replacements: HashMap<FontKey, Replacement>,
    pub scan_errors: Vec<String>,
    pub rechecks: bool,
    pub discardable: bool,
    pub unfinished: bool,
    pub numbers: HashMap<FontKey, usize>,
    pub letters: Letters,
    pub changes: Vec<ChangedFile>,
    pub previews: Option<SystemTime>,
    pub home: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement {
    pub path: PathBuf,
    pub label: String,
    pub lacks: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Saved {
    pub applied: Vec<Choice>,
    pub results: Vec<FontResult>,
    pub scan_errors: Vec<String>,
    #[serde(default)]
    pub numbers: Vec<Numbered>,
    #[serde(default)]
    pub letters: String,
    #[serde(default)]
    pub unfinished: bool,
}

impl Saved {
    pub(crate) fn has_letters(&self, letters: &Letters) -> bool {
        self.letters.is_empty() || self.letters == letters::join_text(letters)
    }

    pub(crate) fn changed_fonts(&self) -> HashSet<FontKey> {
        let marked = self.numbers.iter().map(|item| FontKey {
            kind: item.kind,
            font: item.font.clone(),
            family: item.family.clone(),
        });
        to_wanted(&self.applied).into_keys().chain(marked).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Numbered {
    pub kind: Kind,
    pub font: String,
    pub family: String,
    pub number: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Choice {
    pub kind: Kind,
    pub font: String,
    pub family: String,
    pub source: String,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FontResult {
    pub kind: Kind,
    pub font: String,
    pub family: String,
    pub error: Option<String>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SourceFile {
    pub source: String,
    pub hash: String,
}

pub(crate) type Wanted = HashMap<FontKey, SourceFile>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameStatus {
    Original,
    Applied,
    Numbers,
    Updated,
}

impl GameStatus {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            GameStatus::Original => "Original",
            GameStatus::Applied => "Fonts applied",
            GameStatus::Numbers => "Fonts marked",
            GameStatus::Updated => "Game updated",
        }
    }
}

pub fn read_status(record: &GameRecord) -> GameStatus {
    let read = || -> Result<GameStatus> {
        let work = open_work(&downloads::find_home()?, record)?;
        if project::read_installed(&work)?.is_empty() {
            return Ok(GameStatus::Original);
        }
        match load_saved(&work)?.numbers.is_empty() {
            true => Ok(GameStatus::Applied),
            false => Ok(GameStatus::Numbers),
        }
    };
    read().unwrap_or(GameStatus::Original)
}

#[must_use]
pub fn status_of(view: &GameView) -> GameStatus {
    match view.state {
        GameState::Updated { .. } => GameStatus::Updated,
        _ if !view.numbers.is_empty() => GameStatus::Numbers,
        GameState::Applied => GameStatus::Applied,
        GameState::Original => GameStatus::Original,
    }
}

pub fn open_game(record: &GameRecord) -> Result<GameView> {
    open_game_in(&downloads::find_home()?, record)
}

pub(crate) fn open_game_in(home: &Path, record: &GameRecord) -> Result<GameView> {
    let work = open_work(home, record)?;
    let game = folder::locate(&record.folder)?;
    let state = detect_state(&work, &game.data_dir)?;
    let plan = match work.plan.is_file() {
        true => Some(plan::load(&work.plan)?),
        false => None,
    };
    let saved = load_saved(&work)?;
    let numbers = match state == GameState::Applied {
        true => saved
            .numbers
            .iter()
            .map(|item| {
                let key = FontKey {
                    kind: item.kind,
                    font: item.font.clone(),
                    family: item.family.clone(),
                };
                (key, item.number)
            })
            .collect(),
        false => HashMap::new(),
    };
    let letters = letters::read_letters(plan.as_ref(), &work.plan)?;
    let changes = changes::list_changes(&work, &game.data_dir, plan.as_ref(), &saved)?;
    let view = GameView {
        record: record.clone(),
        state,
        plan,
        statuses: HashMap::new(),
        notes: HashMap::new(),
        replacements: HashMap::new(),
        scan_errors: saved.scan_errors.clone(),
        rechecks: super::has_scan_cache(&work),
        discardable: false,
        unfinished: saved.unfinished,
        numbers,
        letters,
        changes,
        previews: specimens::read_stamp(&work),
        home: home.to_path_buf(),
    };
    with_statuses(view, &work, &saved)
}

pub fn set_source(view: &GameView, key: &FontKey, source: Option<PathBuf>) -> Result<GameView> {
    let work = open_work(&view.home, &view.record)?;
    let text = source.map_or_else(String::new, |path| {
        name_source(&path, &work.plan, &view.home)
    });
    let chosen = !text.is_empty();
    change_entry(view, &work, key, |entry| Entry {
        source: text.clone(),
        skip: !chosen,
        chosen: true,
        ..entry.clone()
    })
}

fn change_entry(
    view: &GameView,
    work: &Project,
    key: &FontKey,
    change: impl Fn(&Entry) -> Entry,
) -> Result<GameView> {
    let Some(plan) = &view.plan else {
        bail!("Scan the game first");
    };
    if !plan.fonts.iter().any(|entry| FontKey::of(entry) == *key) {
        bail!(
            "{} is no longer in the font list, scan the game again",
            key.font
        );
    }
    let fonts = plan
        .fonts
        .iter()
        .map(|entry| match FontKey::of(entry) == *key {
            true => change(entry),
            false => entry.clone(),
        })
        .collect();
    save_fonts(view, work, plan, fonts)
}

pub fn clear_choices(view: &GameView) -> Result<GameView> {
    let work = open_work(&view.home, &view.record)?;
    let Some(plan) = &view.plan else {
        bail!("Scan the game first");
    };
    let clear = |entries: &[Entry]| -> Vec<Entry> {
        entries
            .iter()
            .map(|entry| Entry {
                source: String::new(),
                skip: true,
                chosen: true,
                ..entry.clone()
            })
            .collect()
    };
    let cleared = Plan {
        kept: clear(&plan.kept),
        ..plan.clone()
    };
    save_fonts(view, &work, &cleared, clear(&plan.fonts))
}

pub(crate) fn save_fonts(
    view: &GameView,
    work: &Project,
    plan: &Plan,
    fonts: Vec<Entry>,
) -> Result<GameView> {
    let changed: Vec<FontKey> = plan
        .fonts
        .iter()
        .zip(&fonts)
        .filter(|(old, new)| old.source != new.source || old.skip != new.skip)
        .map(|(_, new)| FontKey::of(new))
        .collect();
    let plan = Plan {
        fonts,
        ..plan.clone()
    };
    project::write_text(&work.plan, &plan::to_json(&plan)?)?;
    let saved = forget_errors(load_saved(work)?, &changed);
    store_saved(work, &saved)?;
    let view = GameView {
        plan: Some(plan),
        ..view.clone()
    };
    with_statuses(view, work, &saved)
}

fn forget_errors(saved: Saved, changed: &[FontKey]) -> Saved {
    let results = saved
        .results
        .into_iter()
        .filter(|result| result.error.is_none() || !changed.contains(&result_key(result)))
        .collect();
    Saved { results, ..saved }
}

pub(crate) fn open_work(home: &Path, record: &GameRecord) -> Result<Project> {
    let folder = project_folder(home, record);
    project::open_project(&folder.join(format!("{}{}", record.id, project::SUFFIX)))
}

pub(crate) fn project_folder(home: &Path, record: &GameRecord) -> PathBuf {
    home.join(PROJECTS).join(&record.id)
}

pub(crate) fn name_source(path: &Path, plan_path: &Path, home: &Path) -> String {
    let base = plan_path.parent().unwrap_or(Path::new(""));
    let (Ok(inside), Ok(depth)) = (path.strip_prefix(home), base.strip_prefix(home)) else {
        return path.display().to_string();
    };
    let ups = depth
        .components()
        .filter(|part| matches!(part, Component::Normal(_)))
        .count();
    match inside.strip_prefix(depth) {
        Ok(below) => to_posix(below),
        Err(_) => format!("{}{}", "../".repeat(ups), to_posix(inside)),
    }
}

fn to_posix(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn with_statuses(view: GameView, work: &Project, saved: &Saved) -> Result<GameView> {
    let Some(plan) = &view.plan else {
        return Ok(view);
    };
    let wanted = list_wanted(plan, &work.plan);
    let in_files = match view.state == GameState::Applied {
        true if saved.has_letters(&view.letters) && !saved.unfinished => InFiles::Current,
        true => InFiles::Outdated,
        false => InFiles::Nothing,
    };
    let in_game = forget_unpatched(saved.clone(), plan, work)?;
    let statuses = compute_statuses(plan, &wanted, &in_game, in_files);
    let discardable = differs_from_applied(plan, &wanted, saved, &view.letters);
    let replacements = find_replacements(plan, &work.plan, &view.letters);
    let notes = saved
        .results
        .iter()
        .map(|result| (result_key(result), result.notes.clone()))
        .collect();
    Ok(GameView {
        statuses,
        notes,
        replacements,
        discardable,
        ..view
    })
}

fn differs_from_applied(plan: &Plan, wanted: &Wanted, saved: &Saved, letters: &Letters) -> bool {
    let applied = to_wanted(&saved.applied);
    let source_in = |files: &Wanted, key: &FontKey| files.get(key).map(|file| file.source.clone());
    let failed = saved.results.iter().any(|result| result.error.is_some());
    let other_letters = !applied.is_empty() && !saved.has_letters(letters);
    let other_choices = plan
        .fonts
        .iter()
        .map(FontKey::of)
        .any(|key| source_in(wanted, &key) != source_in(&applied, &key));
    failed || other_letters || other_choices
}

#[must_use]
pub fn name_file(path: &Path) -> String {
    path.file_stem().map_or_else(
        || path.display().to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

fn find_replacements(
    plan: &Plan,
    plan_path: &Path,
    letters: &Letters,
) -> HashMap<FontKey, Replacement> {
    let charset = letters::to_charset(letters).ok();
    build::share_family_sources(plan.clone())
        .plan
        .fonts
        .iter()
        .filter(|entry| !entry.skip && !entry.source.is_empty())
        .filter_map(|entry| {
            let path = build::resolve_source(entry, plan_path).ok()?;
            let checked = charset
                .as_ref()
                .and_then(|charset| font_file::check(&std::fs::read(&path).ok()?, charset).ok());
            let replacement = Replacement {
                label: checked
                    .as_ref()
                    .map_or_else(|| name_file(&path), FontCheck::label),
                lacks: checked.map(|checked| checked.unusable()),
                path,
            };
            Some((FontKey::of(entry), replacement))
        })
        .collect()
}

pub(crate) fn list_wanted(plan: &Plan, plan_path: &Path) -> Wanted {
    build::share_family_sources(plan.clone())
        .plan
        .fonts
        .iter()
        .filter(|entry| !entry.skip && !entry.source.is_empty())
        .map(|entry| {
            let hash = build::resolve_source(entry, plan_path)
                .and_then(|path| project::hash_file(&path))
                .unwrap_or_default();
            let file = SourceFile {
                source: entry.source.clone(),
                hash,
            };
            (FontKey::of(entry), file)
        })
        .collect()
}

pub(crate) fn forget_unpatched(saved: Saved, plan: &Plan, work: &Project) -> Result<Saved> {
    let installed = project::read_installed(work)?;
    let unpatched: HashSet<FontKey> = plan
        .fonts
        .iter()
        .filter(|entry| {
            let mut places = entry.places.iter().chain(&entry.resets);
            !places.all(|place| installed.contains_key(&place.file))
        })
        .map(FontKey::of)
        .collect();
    let applied: Wanted = to_wanted(&saved.applied)
        .into_iter()
        .filter(|(key, _)| !unpatched.contains(key))
        .collect();
    Ok(Saved {
        applied: to_choices(&applied),
        ..saved
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InFiles {
    Nothing,
    Outdated,
    Current,
}

pub(crate) fn compute_statuses(
    plan: &Plan,
    wanted: &Wanted,
    saved: &Saved,
    in_files: InFiles,
) -> HashMap<FontKey, FontStatus> {
    let applied = to_wanted(&saved.applied);
    let errors: HashMap<FontKey, &String> = saved
        .results
        .iter()
        .filter_map(|result| Some((result_key(result), result.error.as_ref()?)))
        .collect();
    plan.fonts
        .iter()
        .map(|entry| {
            let key = FontKey::of(entry);
            let in_game = applied.get(&key).filter(|_| in_files != InFiles::Nothing);
            let status = match (errors.get(&key), wanted.get(&key), in_game) {
                (Some(error), _, _) => FontStatus::Error((*error).clone()),
                (None, None, None) => FontStatus::Unchanged,
                (None, Some(choice), Some(now))
                    if choice == now && in_files == InFiles::Current =>
                {
                    FontStatus::Applied
                }
                _ => FontStatus::Chosen,
            };
            (key, status)
        })
        .collect()
}

pub(crate) fn to_wanted(choices: &[Choice]) -> Wanted {
    choices
        .iter()
        .map(|choice| {
            (
                FontKey {
                    kind: choice.kind,
                    font: choice.font.clone(),
                    family: choice.family.clone(),
                },
                SourceFile {
                    source: choice.source.clone(),
                    hash: choice.hash.clone(),
                },
            )
        })
        .collect()
}

pub(crate) fn to_choices(wanted: &Wanted) -> Vec<Choice> {
    let mut choices: Vec<Choice> = wanted
        .iter()
        .map(
            |(FontKey { kind, font, family }, SourceFile { source, hash })| Choice {
                kind: *kind,
                font: font.clone(),
                family: family.clone(),
                source: source.clone(),
                hash: hash.clone(),
            },
        )
        .collect();
    choices.sort_by(|a, b| (&a.font, &a.family).cmp(&(&b.font, &b.family)));
    choices
}

pub(crate) fn result_key(result: &FontResult) -> FontKey {
    FontKey {
        kind: result.kind,
        font: result.font.clone(),
        family: result.family.clone(),
    }
}

pub(crate) fn detect_state(work: &Project, data_dir: &Path) -> Result<GameState> {
    let updated = find_updated_files(work, data_dir)?;
    if !updated.is_empty() {
        return Ok(GameState::Updated { files: updated });
    }
    match project::read_installed(work)?.is_empty() {
        true => Ok(GameState::Original),
        false => Ok(GameState::Applied),
    }
}

pub(crate) fn find_updated_files(work: &Project, data_dir: &Path) -> Result<Vec<String>> {
    project::settle_interrupted(work, data_dir)?;
    let installed = project::read_installed(work)?;
    let files: BTreeSet<String> = project::list_files(&work.backup)?
        .into_iter()
        .chain(installed.keys().cloned())
        .collect();
    let marked = super::numbers::marked_files(work)?;
    let mut updated = Vec::new();
    for file in files {
        let current = project::hash_file(&data_dir.join(&file))?;
        let recorded = installed.get(&file).and_then(Value::as_str);
        let expected = match recorded {
            Some(digest) => digest.to_string(),
            None => project::hash_file(&work.backup.join(&file))?,
        };
        let built = [&work.patched, &marked]
            .into_iter()
            .map(|dir| project::hash_file(&dir.join(&file)))
            .collect::<Result<Vec<_>>>()?;
        let known = !current.is_empty() && (current == expected || built.contains(&current));
        if !known {
            updated.push(file);
        }
    }
    Ok(updated)
}

pub(crate) fn load_saved(work: &Project) -> Result<Saved> {
    let path = work.work.join(STATE_FILE);
    if !path.exists() {
        return Ok(Saved::default());
    }
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("Cannot read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("Cannot read {}", path.display()))
}

pub(crate) fn store_saved(work: &Project, saved: &Saved) -> Result<()> {
    write_json(&work.work.join(STATE_FILE), saved)
}

pub(crate) fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let folder = path.parent().context("No folder to write into")?;
    std::fs::create_dir_all(folder)
        .with_context(|| format!("Cannot create {}", folder.display()))?;
    let partial = path.with_extension("json.partial");
    project::write_text(&partial, &serde_json::to_string_pretty(value)?)?;
    std::fs::rename(&partial, path).with_context(|| format!("Cannot write {}", path.display()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn entry(font: &str, source: &str, skip: bool) -> Entry {
        Entry {
            font: font.to_string(),
            family: String::new(),
            missing: "Ґ".to_string(),
            source: source.to_string(),
            note: String::new(),
            places: Vec::new(),
            skip,
            chosen: false,
            suggested_source: String::new(),
            suggested_skip: false,
            kind: Kind::Tmp,
            resets: Vec::new(),
            texts: 0,
        }
    }

    pub(crate) fn plan_of(fonts: Vec<Entry>) -> Plan {
        Plan {
            game: String::new(),
            language: "uk".to_string(),
            chars: None,
            fonts,
            not_fixable: Vec::new(),
            kept: Vec::new(),
        }
    }

    fn key(font: &str) -> FontKey {
        FontKey {
            kind: Kind::Tmp,
            font: font.to_string(),
            family: String::new(),
        }
    }

    fn want(font: &str, source: &str, hash: &str) -> (FontKey, SourceFile) {
        let file = SourceFile {
            source: source.to_string(),
            hash: hash.to_string(),
        };
        (key(font), file)
    }

    fn choice(font: &str, source: &str, hash: &str) -> Choice {
        Choice {
            kind: Kind::Tmp,
            font: font.to_string(),
            family: String::new(),
            source: source.to_string(),
            hash: hash.to_string(),
        }
    }

    #[test]
    fn a_font_is_applied_only_with_the_same_source_file_in_the_game() {
        let plan = plan_of(vec![
            entry("Same", "a.ttf", false),
            entry("Edited", "a.ttf", false),
            entry("Other", "b.ttf", false),
            entry("Dropped", "", false),
            entry("Never", "", true),
            entry("Failed", "a.ttf", false),
        ]);
        let wanted: Wanted = [
            want("Same", "a.ttf", "h1"),
            want("Edited", "a.ttf", "h2"),
            want("Other", "b.ttf", "h3"),
            want("Failed", "a.ttf", "h1"),
        ]
        .into();
        let saved = Saved {
            applied: ["Same", "Edited", "Other", "Dropped"]
                .iter()
                .map(|font| choice(font, "a.ttf", "h1"))
                .collect(),
            results: vec![FontResult {
                kind: Kind::Tmp,
                font: "Failed".to_string(),
                family: String::new(),
                error: Some("Failed: broken".to_string()),
                notes: Vec::new(),
            }],
            ..Default::default()
        };
        let statuses = compute_statuses(&plan, &wanted, &saved, InFiles::Current);
        let shown: Vec<FontStatus> = plan
            .fonts
            .iter()
            .map(|entry| statuses[&FontKey::of(entry)].clone())
            .collect();
        assert_eq!(
            shown,
            [
                FontStatus::Applied,
                FontStatus::Chosen,
                FontStatus::Chosen,
                FontStatus::Chosen,
                FontStatus::Unchanged,
                FontStatus::Error("Failed: broken".to_string()),
            ]
        );
        let restored = compute_statuses(&plan, &wanted, &saved, InFiles::Nothing);
        assert_eq!(restored[&key("Same")], FontStatus::Chosen);
    }

    #[test]
    fn applied_fonts_need_a_new_apply_after_the_letters_change() {
        let uk = letters::letters_from_preset("uk").unwrap();
        let pl = letters::letters_from_preset("pl").unwrap();
        let saved = Saved {
            letters: letters::join_text(&uk),
            ..Saved::default()
        };
        assert!(saved.has_letters(&uk));
        assert!(!saved.has_letters(&pl));
        assert!(Saved::default().has_letters(&pl));
    }

    #[test]
    fn an_install_stopped_before_its_record_is_not_an_update() {
        let tmp = tempfile::tempdir().unwrap();
        let (data, work) = project::tests::make_game(tmp.path());
        project::tests::build_patch(&work, &data, &["resources.assets"]);
        let file = "resources.assets";
        std::fs::create_dir_all(&work.backup).unwrap();
        std::fs::copy(data.join(file), work.backup.join(file)).unwrap();
        std::fs::copy(work.patched.join(file), data.join(file)).unwrap();
        assert!(find_updated_files(&work, &data).unwrap().is_empty());
    }

    #[test]
    fn a_new_choice_drops_the_old_error_of_that_font_only() {
        let failed = |font: &str| FontResult {
            kind: Kind::Legacy,
            font: font.to_string(),
            family: String::new(),
            error: Some("broken".to_string()),
            notes: Vec::new(),
        };
        let saved = Saved {
            results: vec![failed("Changed"), failed("Kept")],
            ..Saved::default()
        };
        let changed = [result_key(&failed("Changed"))];
        let left = forget_errors(saved, &changed).results;
        assert_eq!(left, vec![failed("Kept")]);
    }

    #[test]
    fn installed_files_changed_by_an_update_are_found() {
        let tmp = tempfile::tempdir().unwrap();
        let (data, work) = project::tests::make_game(tmp.path());
        project::tests::build_patch(&work, &data, &["resources.assets"]);
        assert_eq!(detect_state(&work, &data).unwrap(), GameState::Original);
        project::install(&work, &data).unwrap();
        assert_eq!(detect_state(&work, &data).unwrap(), GameState::Applied);
        std::fs::write(data.join("resources.assets"), "updated").unwrap();
        assert_eq!(
            detect_state(&work, &data).unwrap(),
            GameState::Updated {
                files: vec!["resources.assets".to_string()]
            }
        );
    }
}
