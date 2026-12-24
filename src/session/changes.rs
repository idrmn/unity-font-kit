use std::collections::BTreeSet;
use std::path::Path;

use anyhow::Result;

use crate::work::plan::{Entry, Plan};
use crate::work::project::{self, Project};

use super::FontKey;
use super::state::Saved;

/// A game file ufk has changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedFile {
    pub file: String,
    /// The replaced or marked fonts in it; none for a catalog that only lists the other files.
    pub fonts: Vec<String>,
    pub original_size: u64,
    pub size: u64,
}

pub(super) fn list_changes(
    work: &Project,
    data_dir: &Path,
    plan: Option<&Plan>,
    saved: &Saved,
) -> Result<Vec<ChangedFile>> {
    let changed = saved.changed_fonts();
    let fonts: Vec<&Entry> = plan
        .iter()
        .flat_map(|plan| &plan.fonts)
        .filter(|entry| changed.contains(&FontKey::of(entry)))
        .collect();
    let size = |path: &Path| std::fs::metadata(path).map_or(0, |found| found.len());
    Ok(project::read_installed(work)?
        .keys()
        .map(|file| ChangedFile {
            fonts: fonts
                .iter()
                .filter(|entry| {
                    let mut places = entry.places.iter().chain(&entry.resets);
                    places.any(|place| place.file == *file)
                })
                .map(|entry| entry.font.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            original_size: size(&work.backup.join(file)),
            size: size(&data_dir.join(file)),
            file: file.clone(),
        })
        .collect())
}
