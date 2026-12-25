use anyhow::{Result, bail};

use crate::work::plan::{Entry, Plan};

use super::state::{self, Saved, Wanted};
use super::{FontKey, GameView, letters, scanning};

pub fn discard_changes(view: &GameView) -> Result<GameView> {
    let work = state::open_work(&view.home, &view.record)?;
    let saved = state::load_saved(&work)?;
    let view = match saved.applied.is_empty() || saved.has_letters(&view.letters) {
        true => view.clone(),
        false => scanning::recheck_in(
            &view.home,
            &view.record,
            &letters::name_letters(&saved.letters),
        )?,
    };
    let Some(plan) = &view.plan else {
        bail!("Scan the game first");
    };
    let applied = state::to_wanted(&saved.applied);
    let results = saved
        .results
        .iter()
        .filter(|result| result.error.is_none())
        .cloned()
        .collect();
    state::store_saved(&work, &Saved { results, ..saved })?;
    let previous = Plan {
        kept: put_back(&plan.kept, &applied),
        ..plan.clone()
    };
    state::save_fonts(&view, &work, &previous, put_back(&plan.fonts, &applied))
}

fn put_back(entries: &[Entry], applied: &Wanted) -> Vec<Entry> {
    entries
        .iter()
        .map(|entry| {
            let file = applied.get(&FontKey::of(entry));
            Entry {
                source: file.map_or_else(String::new, |file| file.source.clone()),
                skip: file.is_none(),
                chosen: true,
                ..entry.clone()
            }
        })
        .collect()
}
