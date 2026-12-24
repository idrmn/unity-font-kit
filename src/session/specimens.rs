//! What the window needs to draw any text in the game's own fonts, saved by a scan.

use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use indexmap::IndexMap;
use png::Compression;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::disk;
use crate::fonts::sheet::{self, Cell, Look, Sheet};
use crate::game::assets::{self, Fit, Source};
use crate::game::folder::{self, Game};
use crate::game::scan::{Reader, Ref, TmpFont};
use crate::game::texture;
use crate::game::typetrees::Generator;
use crate::progress::{self, Report};
use crate::rebuild::render::{self, Gray};
use crate::work::plan::{Entry, Kind, Place, Plan};
use crate::work::project::{self, Project};

use super::scanning::ScanCache;
use super::{FontKey, GameView, atlas, state};

const FOLDER: &str = "specimens";
const INDEX: &str = "specimens.json";

/// A game font, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub enum Specimen {
    Sheet(Sheet),
    /// A TTF or OTF file.
    File(Vec<u8>),
    /// Why the font cannot be drawn.
    Missing(String),
}

#[derive(Serialize, Deserialize)]
struct SavedSpecimen {
    kind: Kind,
    font: String,
    family: String,
    drawn: Drawn,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Drawn {
    Sheet { image: String, cells: Vec<Cell> },
    File(String),
    Missing(String),
}

enum Found {
    Sheet(Sheet),
    File(String),
    Missing(String),
}

/// Reads the fonts of a plan; the files are written only once all are read, so Stop leaves the old ones.
pub(super) fn save(
    game: &Game,
    work: &Project,
    plan: &Plan,
    cache: &ScanCache,
    generator: Option<&Generator>,
    progress: Report,
) -> Result<()> {
    let mut found: Vec<(FontKey, Found)> = Vec::new();
    let mut sheets: IndexMap<&str, Vec<(&Entry, &Place, &TmpFont)>> = IndexMap::new();
    for entry in &plan.fonts {
        let Some(place) = entry.places.first() else {
            continue;
        };
        match find_origin(game, cache, entry, place) {
            Origin::File(path) => found.push((FontKey::of(entry), Found::File(path))),
            Origin::Atlas(font) => sheets
                .entry(&place.file)
                .or_default()
                .push((entry, place, font)),
            Origin::Unknown => {
                let reason = "the game holds no font file for it".to_string();
                found.push((FontKey::of(entry), Found::Missing(reason)));
            }
        }
    }
    let files: Vec<&str> = sheets.keys().copied().collect();
    let reader = Reader::new(generator, "");
    let named = |file: &&str| disk::file_name(Path::new(file));
    for file in progress::track(&files, "Drawing the fonts of", named, progress) {
        let path = project::original_file(Some(&work.backup), &game.data_dir, file);
        let home = game.data_dir.join(file);
        // The vendored parser panics on some malformed files.
        let source = panic::catch_unwind(AssertUnwindSafe(|| assets::open(&path, home.parent())))
            .unwrap_or_else(|_| bail!("ufk could not read this file"));
        for (entry, place, font) in &sheets[*file] {
            let read = match &source {
                Ok(source) => {
                    panic::catch_unwind(AssertUnwindSafe(|| cut(source, place, font, &reader)))
                        .unwrap_or_else(|_| bail!("ufk could not read this font"))
                }
                Err(error) => Err(anyhow::anyhow!("{error:#}")),
            };
            let shown = match read {
                Ok(sheet) => Found::Sheet(sheet),
                Err(error) => Found::Missing(format!("{error:#}")),
            };
            found.push((FontKey::of(entry), shown));
        }
    }
    progress::check(progress, "Saving the font previews")?;
    write(work, found)
}

/// What the game draws a font from.
enum Origin<'a> {
    File(String),
    Atlas(&'a TmpFont),
    Unknown,
}

fn find_origin<'a>(game: &Game, cache: &'a ScanCache, entry: &Entry, place: &Place) -> Origin<'a> {
    let is_here = |file: &Path, reference: &Ref| {
        reference.path_id == place.path_id
            && (place.cab.is_empty() || reference.serialized_file == place.cab)
            && folder::format_relative(file, &game.data_dir) == place.file
    };
    let mut saved = cache.extracted.iter();
    if entry.kind == Kind::Legacy {
        return saved
            .find(|font| is_here(&font.file, &font.reference))
            .map_or(Origin::Unknown, |font| Origin::File(font.path.clone()));
    }
    let Some(font) = cache
        .result
        .tmp
        .iter()
        .find(|font| is_here(&font.file, &font.reference))
    else {
        return Origin::Unknown;
    };
    // A dynamic font adds letters from its file while the game runs, so its atlas shows only some.
    font.source_font
        .as_ref()
        .filter(|_| font.dynamic == Some(true))
        .and_then(|source| saved.find(|font| font.reference == *source))
        .map_or(Origin::Atlas(font), |font| Origin::File(font.path.clone()))
}

fn cut(source: &Source, place: &Place, font: &TmpFont, reader: &Reader) -> Result<Sheet> {
    let Some((unit, info)) = atlas::find_object(source, place) else {
        bail!("not found in {}", place.file);
    };
    let node = crate::game::scan::tree_node(source, unit, info, reader)
        .context("ufk cannot read its glyphs")?;
    let Value::Object(tree) = assets::read_value(unit, info, &node, Fit::Exact)? else {
        bail!("ufk cannot read its glyphs");
    };
    let atlases: Vec<Gray> = font
        .atlases
        .iter()
        .flatten()
        .map(|reference| match reference {
            Some(reference) => atlas::read_atlas(source, reference)?
                .context("its atlas is in a file ufk did not read"),
            None => Ok(Gray::default()),
        })
        .collect::<Result<_>>()?;
    // Fonts from TextMeshPro before 1.4 do not name their mode; they are distance fields.
    let mode = font.render_mode.and_then(|mode| u32::try_from(mode).ok());
    let is_field = mode.is_none_or(render::is_distance_field);
    let look = Look {
        spread: is_field.then(|| font.padding.unwrap_or(0) as f32 + 1.),
        point_size: font
            .point_size
            .as_ref()
            .and_then(serde_json::Number::as_f64)
            .unwrap_or(0.) as f32,
    };
    let sheet = sheet::cut(&tree, &atlases, look);
    if sheet.cells.iter().all(|cell| cell.width == 0) {
        bail!("its atlas is empty until the game runs");
    }
    Ok(sheet)
}

fn write(work: &Project, found: Vec<(FontKey, Found)>) -> Result<()> {
    let folder = work.work.join(FOLDER);
    disk::remove_dir(&folder)?;
    std::fs::create_dir_all(&folder)
        .with_context(|| format!("Cannot create {}", folder.display()))?;
    let saved = found
        .into_iter()
        .enumerate()
        .map(|(index, (key, found))| {
            let drawn = match found {
                Found::Sheet(sheet) => {
                    let image = format!("{}.png", index + 1);
                    let path = folder.join(&image);
                    std::fs::write(
                        &path,
                        atlas::encode_gray(&sheet.image, Compression::Fastest)?,
                    )
                    .with_context(|| format!("Cannot write {}", path.display()))?;
                    Drawn::Sheet {
                        image,
                        cells: sheet.cells,
                    }
                }
                Found::File(path) => Drawn::File(path),
                Found::Missing(reason) => Drawn::Missing(reason),
            };
            Ok(SavedSpecimen {
                kind: key.kind,
                font: key.font,
                family: key.family,
                drawn,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    state::write_json(&folder.join(INDEX), &saved)
}

/// Changes with every scan; None before the first scan that saved specimens.
pub(super) fn read_stamp(work: &Project) -> Option<SystemTime> {
    std::fs::metadata(work.work.join(FOLDER).join(INDEX))
        .and_then(|found| found.modified())
        .ok()
}

pub fn load_specimens(view: &GameView) -> Result<HashMap<FontKey, Specimen>> {
    let work = state::open_work(&view.home, &view.record)?;
    let folder = work.work.join(FOLDER);
    let index = folder.join(INDEX);
    if !index.is_file() {
        return Ok(HashMap::new());
    }
    let text = std::fs::read_to_string(&index)
        .with_context(|| format!("Cannot read {}", index.display()))?;
    let saved: Vec<SavedSpecimen> =
        serde_json::from_str(&text).with_context(|| format!("Cannot read {}", index.display()))?;
    let base: PathBuf = work.plan.parent().unwrap_or(Path::new("")).to_path_buf();
    Ok(saved
        .into_iter()
        .map(|item| {
            let read = match item.drawn {
                Drawn::Sheet { image, cells } => texture::read_png_alpha(&folder.join(image))
                    .map(|image| Specimen::Sheet(Sheet { image, cells })),
                Drawn::File(path) => std::fs::read(base.join(path))
                    .map(Specimen::File)
                    .map_err(Into::into),
                Drawn::Missing(reason) => Ok(Specimen::Missing(reason)),
            };
            let key = FontKey {
                kind: item.kind,
                font: item.font,
                family: item.family,
            };
            let shown = read.unwrap_or_else(|error| Specimen::Missing(format!("{error:#}")));
            (key, shown)
        })
        .collect())
}
