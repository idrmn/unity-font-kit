use std::cmp::Ordering;
use std::collections::BTreeSet;

use super::status;
use crate::session::{FontKey, FontStatus, GameView};
use crate::work::plan::Entry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    File,
    Name,
    Used,
    Status,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Sort {
            key: SortKey::Used,
            descending: true,
        }
    }
}

impl Sort {
    #[must_use]
    pub fn in_effect(self, counted: bool) -> Sort {
        match (self.key, counted) {
            (SortKey::Used, false) => Sort {
                key: SortKey::File,
                descending: false,
            },
            _ => self,
        }
    }

    #[must_use]
    pub fn after_click(self, clicked: SortKey) -> Sort {
        match (clicked, self.key) {
            (SortKey::Name | SortKey::File, SortKey::Name) => Sort {
                key: SortKey::File,
                descending: false,
            },
            (SortKey::Name | SortKey::File, _) => Sort {
                key: SortKey::Name,
                descending: false,
            },
            (clicked, current) if clicked == current => Sort {
                descending: !self.descending,
                ..self
            },
            (SortKey::Used, _) => Sort {
                key: SortKey::Used,
                descending: true,
            },
            (clicked, _) => Sort {
                key: clicked,
                descending: false,
            },
        }
    }
}

#[must_use]
pub fn has_counts(game: &GameView) -> bool {
    game.plan
        .iter()
        .flat_map(|plan| plan.fonts.iter())
        .any(|entry| entry.texts > 0)
}

#[must_use]
pub fn list_picked(game: &GameView, sort: Sort) -> Vec<Entry> {
    let (waiting, applied): (Vec<Entry>, Vec<Entry>) =
        select_entries(game, sort, |entry| status::is_picked(game, entry))
            .into_iter()
            .partition(|entry| status::is_waiting(game, entry));
    [waiting, applied].concat()
}

#[must_use]
pub fn list_rest(game: &GameView, search: &str, sort: Sort) -> Vec<Entry> {
    let wanted = search.trim().to_lowercase();
    select_entries(game, sort, |entry| {
        !status::is_picked(game, entry) && matches_search(entry, &wanted)
    })
}

fn select_entries(game: &GameView, sort: Sort, keeps: impl Fn(&Entry) -> bool) -> Vec<Entry> {
    let mut shown: Vec<Entry> = game
        .plan
        .iter()
        .flat_map(|plan| plan.fonts.iter())
        .filter(|entry| keeps(entry))
        .cloned()
        .collect();
    shown.sort_by(|a, b| {
        let order = compare(game, a, b, sort.key);
        match sort.descending {
            true => order.reverse(),
            false => order,
        }
    });
    shown
}

fn compare(game: &GameView, a: &Entry, b: &Entry, key: SortKey) -> Ordering {
    let name = |entry: &Entry| entry.font.to_lowercase();
    match key {
        SortKey::File => (first_file(a), name(a)).cmp(&(first_file(b), name(b))),
        SortKey::Name => name(a).cmp(&name(b)),
        SortKey::Used => a.texts.cmp(&b.texts),
        SortKey::Status => (rank_status(game, a), name(a)).cmp(&(rank_status(game, b), name(b))),
    }
}

fn rank_status(game: &GameView, entry: &Entry) -> u8 {
    let key = FontKey::of(entry);
    let lacking = match game.replacements.get(&key) {
        Some(chosen) => chosen
            .lacks
            .as_deref()
            .is_some_and(|lacks| !lacks.is_empty()),
        None => !entry.missing.is_empty(),
    };
    match game.statuses.get(&key) {
        Some(FontStatus::Error(_)) => 0,
        _ if lacking => 1,
        Some(FontStatus::Chosen) => 2,
        Some(FontStatus::Applied) => 3,
        _ => 4,
    }
}

fn first_file(entry: &Entry) -> &str {
    entry
        .places
        .iter()
        .map(|place| place.file.as_str())
        .min()
        .unwrap_or("")
}

#[must_use]
pub fn list_files(entry: &Entry) -> Vec<&str> {
    let files: BTreeSet<&str> = entry
        .places
        .iter()
        .map(|place| place.file.as_str())
        .collect();
    files.into_iter().collect()
}

fn matches_search(entry: &Entry, wanted: &str) -> bool {
    entry.font.to_lowercase().contains(wanted)
        || entry
            .places
            .iter()
            .any(|place| place.file.to_lowercase().contains(wanted))
}

pub struct Group {
    pub heading: String,
    pub entries: Vec<Entry>,
}

#[must_use]
pub fn group_entries(entries: Vec<Entry>, sort: Sort) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for entry in entries {
        let heading = match sort.key {
            SortKey::File => first_file(&entry).to_string(),
            _ => String::new(),
        };
        match groups.last_mut() {
            Some(last) if last.heading == heading => last.entries.push(entry),
            _ => groups.push(Group {
                heading,
                entries: vec![entry],
            }),
        }
    }
    groups
}
