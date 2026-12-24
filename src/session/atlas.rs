use std::rc::Rc;

use anyhow::{Context, Result};
use png::{ColorType, Compression, Encoder};
use rabex::files::serializedfile::ObjectInfo;
use serde_json::Value;

use crate::game::assets::{self, Fit, Source, Tpk, Unit};
use crate::game::folder;
use crate::game::scan::{self, Pointers, Reader, Ref};
use crate::game::texture;
use crate::game::typetrees;
use crate::rebuild::render::Gray;
use crate::work::plan::{Entry, Kind, Place};
use crate::work::project;

use super::{FontKey, GameView, state};

pub fn atlas_png(view: &GameView, key: &FontKey) -> Result<Option<Vec<u8>>> {
    match read_game_font(view, key)? {
        Some(atlas) => Ok(Some(encode_gray(&atlas, Compression::Balanced)?)),
        None => Ok(None),
    }
}

pub(super) fn find_entry<'a>(view: &'a GameView, key: &FontKey) -> Option<&'a Entry> {
    view.plan
        .as_ref()?
        .fonts
        .iter()
        .find(|entry| FontKey::of(entry) == *key)
}

pub(super) fn read_legacy_data(view: &GameView, entry: &Entry) -> Result<Option<Vec<u8>>> {
    let Some(place) = entry.places.first() else {
        return Ok(None);
    };
    let game = folder::locate(&view.record.folder)?;
    let work = state::open_work(&view.home, &view.record)?;
    let path = project::original_file(Some(&work.backup), &game.data_dir, &place.file);
    let home = game.data_dir.join(&place.file);
    let source = assets::open(&path, home.parent())?;
    let Some((unit, info)) = find_object(&source, place) else {
        return Ok(None);
    };
    let tpk = Tpk::embedded();
    let node = assets::node_for(unit, info, &tpk).context("No Font typetree")?;
    let font = assets::read_value(unit, info, &node, Fit::Prefix)?;
    let data = assets::read_bytes(font.get("m_FontData"));
    Ok((!data.is_empty()).then_some(data))
}

fn read_game_font(view: &GameView, key: &FontKey) -> Result<Option<Gray>> {
    let Some((entry, place)) = find_tmp_place(view, key) else {
        return Ok(None);
    };
    let game = folder::locate(&view.record.folder)?;
    let work = state::open_work(&view.home, &view.record)?;
    let path = project::original_file(Some(&work.backup), &game.data_dir, &place.file);
    let home = game.data_dir.join(&place.file);
    let source = assets::open(&path, home.parent())?;
    let generator =
        typetrees::build_generator(&game.unity_version, typetrees::find_dll_dir(&game)?)?;
    let reader = Reader::new(generator.as_ref(), "");
    let (unit, info) = find_object(&source, place)
        .with_context(|| format!("{}: not found in {}", entry.font, place.file))?;
    let node = scan::tree_node(&source, unit, info, &reader)
        .with_context(|| format!("{}: cannot read the font", entry.font))?;
    let Value::Object(tree) = assets::read_value(unit, info, &node, Fit::Exact)? else {
        return Ok(None);
    };
    let font = scan::read_tmp_font(&path, &Pointers::of(unit), place.path_id, &tree)?;
    match font.atlases.iter().flatten().flatten().next() {
        Some(reference) => read_atlas(&source, reference),
        None => Ok(None),
    }
}

pub(super) fn find_object<'a>(
    source: &'a Source,
    place: &Place,
) -> Option<(&'a Rc<Unit>, &'a ObjectInfo)> {
    source
        .units
        .iter()
        .filter(|unit| place.cab.is_empty() || unit.name == place.cab)
        .find_map(|unit| Some((unit, unit.file.get_object_info(place.path_id)?)))
}

/// None when the texture is in a file outside this source.
pub(super) fn read_atlas(source: &Source, reference: &Ref) -> Result<Option<Gray>> {
    let Some(unit) = source
        .units
        .iter()
        .find(|unit| unit.name == reference.serialized_file)
    else {
        return Ok(None);
    };
    let info = unit
        .file
        .get_object_info(reference.path_id)
        .context("No atlas texture")?;
    let tpk = Tpk::embedded();
    let node = assets::node_for(unit, info, &tpk).context("No Texture2D typetree")?;
    let texture = assets::read_value(unit, info, &node, Fit::Prefix)?;
    texture::read_alpha(&texture, source).map(Some)
}

pub(super) fn encode_gray(image: &Gray, compression: Compression) -> Result<Vec<u8>> {
    let mut png = Vec::new();
    let mut encoder = Encoder::new(
        &mut png,
        u32::try_from(image.width)?,
        u32::try_from(image.height)?,
    );
    encoder.set_color(ColorType::Grayscale);
    encoder.set_compression(compression);
    encoder.write_header()?.write_image_data(&image.data)?;
    Ok(png)
}
fn find_tmp_place<'a>(view: &'a GameView, key: &FontKey) -> Option<(&'a Entry, &'a Place)> {
    let entry = view
        .plan
        .as_ref()?
        .fonts
        .iter()
        .find(|entry| FontKey::of(entry) == *key && entry.kind == Kind::Tmp)?;
    Some((entry, entry.places.first()?))
}
