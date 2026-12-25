use crate::session::{FontKey, FontStatus, GameStatus, GameView};
use crate::work::plan::Entry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Lacks,
    Pending,
    Applied,
    Marked,
    Updated,
    Error,
    Complete,
    Original,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub kind: Kind,
    pub text: String,
    pub details: String,
}

impl Status {
    #[must_use]
    pub fn new(kind: Kind, text: impl Into<String>) -> Self {
        Status {
            kind,
            text: text.into(),
            details: String::new(),
        }
    }
}

#[must_use]
pub fn describe_game(status: GameStatus) -> Status {
    let kind = match status {
        GameStatus::Original => Kind::Original,
        GameStatus::Applied => Kind::Applied,
        GameStatus::Numbers => Kind::Marked,
        GameStatus::Updated => Kind::Updated,
    };
    Status::new(kind, status.label())
}

#[must_use]
pub fn count_of(count: usize, noun: &str) -> String {
    match count {
        1 => format!("1 {noun}"),
        _ => format!("{count} {noun}s"),
    }
}

#[must_use]
pub fn count_texts(entry: &Entry) -> String {
    count_of(usize::try_from(entry.texts).unwrap_or_default(), "text")
}

const LISTED_ON_PAGE: usize = 12;
const LISTED_IN_ROW: usize = 5;

fn list_letters(missing: &str, listed: usize) -> String {
    let count = missing.chars().count();
    if count > listed {
        return count.to_string();
    }
    let letters: Vec<String> = missing.chars().map(String::from).collect();
    letters.join(" ")
}

#[must_use]
pub fn describe_lacking(missing: &str) -> Option<Status> {
    if missing.is_empty() {
        return None;
    }
    let shown = list_letters(missing, LISTED_ON_PAGE);
    Some(Status::new(Kind::Lacks, format!("Lacks {shown}")))
}

#[must_use]
pub fn is_picked(game: &GameView, entry: &Entry) -> bool {
    is_waiting(game, entry) || is_replaced(game, entry)
}

#[must_use]
pub fn is_replaced(game: &GameView, entry: &Entry) -> bool {
    let chosen = !entry.skip && !entry.source.is_empty();
    chosen || game.replacements.contains_key(&FontKey::of(entry))
}

#[must_use]
pub fn is_waiting(game: &GameView, entry: &Entry) -> bool {
    matches!(
        game.statuses.get(&FontKey::of(entry)),
        Some(FontStatus::Chosen | FontStatus::Error(_))
    )
}

#[must_use]
pub fn count_changes(game: &GameView) -> usize {
    game.statuses
        .values()
        .filter(|status| matches!(status, FontStatus::Chosen | FontStatus::Error(_)))
        .count()
}

#[must_use]
pub fn describe_font(game: &GameView, entry: &Entry) -> Status {
    let key = FontKey::of(entry);
    if let Some(number) = game.numbers.get(&key) {
        return Status::new(Kind::Marked, format!("Shows {number}"));
    }
    let status = game
        .statuses
        .get(&key)
        .cloned()
        .unwrap_or(FontStatus::Unchanged);
    let lacking = match game.replacements.get(&key) {
        Some(chosen) => chosen.lacks.clone().unwrap_or_default(),
        None if is_replaced(game, entry) => String::new(),
        None => entry.missing.clone(),
    };
    let notes = match status {
        FontStatus::Applied => game.notes.get(&key).cloned().unwrap_or_default(),
        _ => Vec::new(),
    };
    let details = [
        (!lacking.is_empty()).then(|| format!("Lacks {lacking}")),
        (!notes.is_empty()).then(|| notes.join("; ")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(". ");
    let lacks_any = !lacking.is_empty();
    let (kind, parts) = match status {
        FontStatus::Error(reason) => {
            return Status {
                kind: Kind::Error,
                text: "Failed".to_string(),
                details: reason,
            };
        }
        FontStatus::Chosen if !is_replaced(game, entry) => {
            return Status::new(Kind::Pending, "Not applied yet");
        }
        FontStatus::Chosen => (Kind::Pending, vec!["Not applied yet".to_string()]),
        FontStatus::Applied if !lacks_any => (Kind::Applied, vec!["Applied".to_string()]),
        FontStatus::Applied => (Kind::Lacks, vec!["Applied".to_string()]),
        FontStatus::Unchanged if lacks_any => (Kind::Lacks, Vec::new()),
        FontStatus::Unchanged => (Kind::Complete, Vec::new()),
    };
    let text = parts
        .into_iter()
        .chain(lacks_any.then(|| format!("lacks {}", list_letters(&lacking, LISTED_IN_ROW))))
        .chain((!notes.is_empty()).then(|| count_of(notes.len(), "note")))
        .collect::<Vec<_>>()
        .join(", ");
    Status {
        kind,
        text: match text.strip_prefix("lacks") {
            Some(rest) => format!("Lacks{rest}"),
            None if text.is_empty() => "All letters".to_string(),
            None => text,
        },
        details,
    }
}
