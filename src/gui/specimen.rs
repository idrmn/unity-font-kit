//! A line of the user's text drawn with a game font, one glyph after another as the game does.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::SystemTime;

use freya::engine::prelude::{
    BlendMode, Canvas as SkiaCanvas, ClipOp, Color4f, Colors, Data, FilterMode, Font, FontMgr,
    Gradient, Image, ImageInfo, Interpolation, MipmapMode, Paint, Rect as SkRect, SamplingOptions,
    SaveLayerRec, TileMode, Typeface, raster_from_data, shaders,
};
use freya::prelude::{
    Alignment, CanvasContext, ChildrenExt, Color, ContainerSizeExt, ContainerWithContentExt,
    Element, KeyExt, RenderCallback, Size, WritableUtils, canvas, rect, spawn,
};

use super::tasks;
use super::theme::{self, TERTIARY, TEXT, WARN};
use super::ui::Ui;
use crate::fonts::numbers::LETTERS;
use crate::fonts::sheet::{Cell, Sheet};
use crate::session::{self, FontKey, Specimen};

pub const DEFAULT_TEXT: &str = "Hamburg Quest 1234";
pub const HEIGHT: f32 = 40.;
const CAP: f32 = 17.;
const BASELINE: f32 = 29.;
const SPACE: f32 = 0.4;
const OWN_LETTERS: usize = 8;
// Latin letters with accents end here; a font without Latin starts its own script later.
const LAST_LATIN: char = '\u{2ff}';
const FADE: f32 = 48.;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FaceKey {
    Game(FontKey),
    File(PathBuf),
}

/// Changes when another game opens or a scan reads its fonts again.
type Owner = (String, Option<SystemTime>);

#[derive(Default)]
pub struct Faces {
    owner: Option<Owner>,
    /// None while the fonts are being read.
    game: Option<HashMap<FontKey, Face>>,
    files: HashMap<PathBuf, Option<Face>>,
}

#[derive(Clone)]
enum Face {
    Drawn { shape: Shape, sample: String },
    Missing(String),
}

#[derive(Clone)]
enum Shape {
    Sheet {
        image: Image,
        cells: HashMap<char, Cell>,
    },
    /// The typeface and the size that gives it our cap height.
    File(Typeface, f32),
}

impl Face {
    fn read(specimen: Specimen) -> Face {
        let shape = match specimen {
            Specimen::Sheet(sheet) => read_sheet(sheet),
            Specimen::File(data) => read_file(&data),
            Specimen::Missing(reason) => return Face::Missing(reason),
        };
        match shape {
            Some(shape) => Face::Drawn {
                sample: shape.pick_sample(),
                shape,
            },
            None => Face::Missing("ufk cannot read this font".to_string()),
        }
    }
}

fn read_sheet(sheet: Sheet) -> Option<Shape> {
    let (width, height) = (sheet.image.width, sheet.image.height);
    let info = ImageInfo::new_a8((i32::try_from(width).ok()?, i32::try_from(height).ok()?));
    Some(Shape::Sheet {
        image: raster_from_data(&info, Data::new_copy(&sheet.image.data), width)?,
        cells: sheet
            .cells
            .into_iter()
            .map(|cell| (cell.character, cell))
            .collect(),
    })
}

fn read_file(data: &[u8]) -> Option<Shape> {
    const PROBE: f32 = 1000.;
    let typeface = FontMgr::new().new_from_data(data, None)?;
    let font = Font::from_typeface(typeface.clone(), PROBE);
    let cap = match font.unichar_to_glyph('H' as i32) {
        0 => font.metrics().1.cap_height.abs(),
        glyph => -glyph_bounds(&font, glyph).top,
    };
    let cap = if cap > 0. { cap } else { PROBE * 0.7 };
    Some(Shape::File(typeface, CAP / cap * PROBE))
}

fn glyph_bounds(font: &Font, glyph: u16) -> SkRect {
    let mut bounds = [SkRect::default()];
    font.get_bounds(&[glyph], &mut bounds, None);
    bounds[0]
}

impl Shape {
    /// None when the font lacks the character; a glyph without ink counts as lacking too.
    fn advance(&self, character: char) -> Option<f32> {
        let blank = character.is_whitespace();
        match self {
            Shape::Sheet { cells, .. } => cells
                .get(&character)
                .filter(|cell| blank || cell.width > 0)
                .map(|cell| cell.advance * CAP),
            Shape::File(typeface, size) => {
                let font = Font::from_typeface(typeface.clone(), *size);
                let glyph = font.unichar_to_glyph(character as i32);
                if glyph == 0 || (!blank && glyph_bounds(&font, glyph).is_empty()) {
                    return None;
                }
                let mut widths = [0.];
                font.get_widths(&[glyph], &mut widths);
                Some(widths[0])
            }
        }
    }

    fn draw(&self, canvas: &SkiaCanvas, character: char, pen: f32, paint: &Paint) {
        match self {
            Shape::File(typeface, size) => {
                let mut font = Font::from_typeface(typeface.clone(), *size);
                font.set_subpixel(true);
                canvas.draw_str(character.to_string(), (pen, BASELINE), &font, paint);
            }
            Shape::Sheet { image, cells } => {
                let Some(cell) = cells.get(&character) else {
                    return;
                };
                let scale = cell.scale * CAP;
                let left = pen + cell.left * CAP;
                let top = BASELINE - cell.top * CAP;
                let spot = SkRect::from_xywh(
                    left,
                    top,
                    cell.width as f32 * scale,
                    cell.height as f32 * scale,
                );
                let sheet = SkRect::from_xywh(
                    left - cell.x as f32 * scale,
                    top - cell.y as f32 * scale,
                    image.width() as f32 * scale,
                    image.height() as f32 * scale,
                );
                canvas.save();
                canvas.clip_rect(spot, ClipOp::Intersect, false);
                canvas.draw_image_rect_with_sampling_options(
                    image,
                    None,
                    sheet,
                    SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear),
                    paint,
                );
                canvas.restore();
            }
        }
    }

    /// A font without Latin letters shows its own script.
    fn pick_sample(&self) -> String {
        if self.advance('H').is_some() {
            return DEFAULT_TEXT.to_string();
        }
        let is_own = |character: &char| *character > LAST_LATIN && character.is_alphabetic();
        match self {
            Shape::Sheet { cells, .. } => {
                let mut own: Vec<char> = cells
                    .values()
                    .filter(|cell| cell.width > 0)
                    .map(|cell| cell.character)
                    .filter(is_own)
                    .collect();
                own.sort_unstable();
                own.into_iter().take(OWN_LETTERS).collect()
            }
            Shape::File(typeface, size) => {
                let font = Font::from_typeface(typeface.clone(), *size);
                (LAST_LATIN..='\u{ffff}')
                    .filter(is_own)
                    .filter(|character| font.unichar_to_glyph(*character as i32) != 0)
                    .take(OWN_LETTERS)
                    .collect()
            }
        }
    }
}

/// Reads the open game's fonts and every font file on screen, off the window's thread.
pub fn load_faces(ui: Ui) {
    let mut faces = ui.faces;
    let Some(game) = ui.view.read().clone() else {
        return;
    };
    let owner: Owner = (game.record.id.clone(), game.previews);
    let files: HashSet<PathBuf> = game
        .replacements
        .values()
        .map(|chosen| chosen.path.clone())
        .chain(
            ui.options
                .read()
                .iter()
                .flatten()
                .flatten()
                .map(|option| option.path.clone()),
        )
        .collect();
    if faces.peek().owner.as_ref() != Some(&owner) {
        faces.set(Faces {
            owner: Some(owner.clone()),
            ..Faces::default()
        });
        let owner = owner.clone();
        spawn(async move {
            let read = tasks::read_aside(move || {
                let specimens = session::load_specimens(&game)?;
                Ok(specimens
                    .into_iter()
                    .map(|(key, specimen)| (key, Face::read(specimen)))
                    .collect())
            })
            .await
            .unwrap_or_default();
            if faces.peek().owner.as_ref() == Some(&owner) {
                faces.write().game = Some(read);
            }
        });
    }
    let new: Vec<PathBuf> = files
        .into_iter()
        .filter(|path| !faces.peek().files.contains_key(path))
        .collect();
    if new.is_empty() {
        return;
    }
    faces
        .write()
        .files
        .extend(new.iter().map(|path| (path.clone(), None)));
    spawn(async move {
        let asked = new.clone();
        let read = tasks::read_aside(move || {
            Ok(new
                .into_iter()
                .map(|path| {
                    let specimen = match std::fs::read(&path) {
                        Ok(data) => Specimen::File(data),
                        Err(error) => Specimen::Missing(error.to_string()),
                    };
                    (path, Some(Face::read(specimen)))
                })
                .collect::<Vec<_>>())
        })
        .await
        .unwrap_or_else(|error| {
            let failed = Face::Missing(format!("{error:#}"));
            asked
                .into_iter()
                .map(|path| (path, Some(failed.clone())))
                .collect()
        });
        if faces.peek().owner.as_ref() == Some(&owner) {
            faces.write().files.extend(read);
        }
    });
}

/// The user's text in this font, or why the font cannot be shown.
pub fn line(ui: Ui, key: &FaceKey) -> Element {
    let blank = || rect().width(Size::fill()).height(Size::px(HEIGHT));
    let note = |text: String| {
        blank()
            .main_align(Alignment::Center)
            .child(theme::line(text, theme::BODY, TERTIARY))
            .into()
    };
    let faces = ui.faces.read();
    let face = match key {
        FaceKey::Game(font) => match &faces.game {
            None => return blank().into(),
            Some(game) => match game.get(font) {
                Some(face) => face,
                None => return note("No preview yet: press Fast scan".to_string()),
            },
        },
        FaceKey::File(path) => match faces.files.get(path) {
            Some(Some(face)) => face,
            _ => return blank().into(),
        },
    };
    match face {
        Face::Missing(reason) => note(format!("No preview: {reason}")),
        Face::Drawn { shape, sample } => {
            let typed = ui.sample.read();
            let text = match typed.trim().is_empty() {
                true => sample.clone(),
                false => typed.clone(),
            };
            // Freya takes two canvases for equal whatever they draw, so the key tells them apart.
            let identity = (key.clone(), text.clone());
            let shape = shape.clone();
            canvas(RenderCallback::new(move |context: &mut CanvasContext| {
                paint_text(context.canvas, context.size.width, &shape, &text);
            }))
            .width(Size::fill())
            .height(Size::px(HEIGHT))
            .key(identity)
            .into()
        }
    }
}

fn paint_text(canvas: &SkiaCanvas, width: f32, shape: &Shape, text: &str) {
    let area = SkRect::from_wh(width, HEIGHT);
    canvas.save();
    canvas.clip_rect(area, ClipOp::Intersect, false);
    canvas.save_layer(&SaveLayerRec::default().bounds(&area));
    let mut ink = Paint::default();
    ink.set_anti_alias(true);
    ink.set_color(TEXT);
    let mut pen = 1.;
    for character in text.chars() {
        if pen > width {
            break;
        }
        pen += match shape.advance(character) {
            Some(advance) => {
                shape.draw(canvas, character, pen, &ink);
                advance
            }
            None if character.is_whitespace() => SPACE * CAP,
            None => paint_lacking(canvas, character, pen),
        };
    }
    if pen > width {
        fade_out(canvas, width, area);
    }
    canvas.restore();
    canvas.restore();
}

thread_local! {
    static LABEL: OnceCell<Option<Typeface>> = const { OnceCell::new() };
}

/// A dashed box with the character in the window's own font; returns its width.
fn paint_lacking(canvas: &SkiaCanvas, character: char, pen: f32) -> f32 {
    let label = LABEL.with(|cell| {
        cell.get_or_init(|| FontMgr::new().new_from_data(LETTERS, None))
            .clone()
    });
    let text = character.to_string();
    let font = label.map(|typeface| Font::from_typeface(typeface, theme::CAPTION));
    let known = font
        .as_ref()
        .filter(|font| font.unichar_to_glyph(character as i32) != 0);
    let label_width = known.map_or(0., |font| font.measure_str(&text, None).0);
    let width = (label_width + 5.).max(13.).round();
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    paint.set_color(WARN);
    if let Some(font) = known {
        let left = pen + 1.5 + (width - label_width) / 2.;
        canvas.draw_str(&text, (left, BASELINE - 3.), font, &paint);
    }
    let spot = SkRect::from_xywh(pen.round() + 1., BASELINE - CAP - 1., width, CAP + 3.);
    paint_dashes(canvas, spot, &paint);
    width + 4.
}

const DASH: f32 = 2.;

fn paint_dashes(canvas: &SkiaCanvas, frame: SkRect, paint: &Paint) {
    let starts = |side: f32| {
        (0..)
            .map(|step| step as f32 * DASH * 2.)
            .take_while(move |start| *start < side)
    };
    for start in starts(frame.width()) {
        let dash = DASH.min(frame.width() - start);
        for y in [frame.top, frame.bottom - 1.] {
            let spot = SkRect::from_xywh(frame.left + start, y, dash, 1.);
            canvas.draw_rect(spot, paint);
        }
    }
    for start in starts(frame.height()) {
        let dash = DASH.min(frame.height() - start);
        for x in [frame.left, frame.right - 1.] {
            let spot = SkRect::from_xywh(x, frame.top + start, 1., dash);
            canvas.draw_rect(spot, paint);
        }
    }
}

/// Text that does not fit fades instead of ending in the middle of a letter.
fn fade_out(canvas: &SkiaCanvas, width: f32, area: SkRect) {
    let stops = [
        Color4f::from(Color::BLACK),
        Color4f::from(Color::TRANSPARENT),
    ];
    let colors = Colors::new(&stops[..], None, TileMode::Clamp, None);
    let gradient = Gradient::new(colors, Interpolation::default());
    let mut paint = Paint::default();
    paint.set_blend_mode(BlendMode::DstIn);
    paint.set_shader(shaders::linear_gradient(
        ((width - FADE, 0.), (width, 0.)),
        &gradient,
        None,
    ));
    canvas.draw_rect(area, &paint);
}
