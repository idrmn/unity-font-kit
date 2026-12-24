//! Glyphs of a TextMeshPro font cut out of its atlases, to draw any text without opening the game.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::game::tmp_schema::{self, Tree, number};
use crate::rebuild::render::Gray;

/// Sharp for a line of about half this height on a screen with 200% scale.
const CAP_PIXELS: f32 = 32.;
const SHEET_WIDTH: usize = 4096;
// The window shrinks the glyphs, which blends pixels this far apart.
const GAP: usize = 4;
// A plain image much larger than its cell needs several looks per pixel; a distance field is smooth.
const IMAGE_SAMPLES: usize = 3;
// Cap height of a common font, for fonts without a Latin H.
const CAP_SHARE: f32 = 0.7;

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub image: Gray,
    pub cells: Vec<Cell>,
}

/// Where a glyph is in the sheet, and how it sits on the line in cap heights.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "CellWire", into = "CellWire")]
pub struct Cell {
    pub character: char,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub left: f32,
    pub top: f32,
    pub advance: f32,
    pub scale: f32,
}

// Fonts have thousands of glyphs, so the file keeps values without names.
type CellWire = (char, [u32; 4], [f32; 4]);

impl From<CellWire> for Cell {
    fn from((character, [x, y, width, height], [left, top, advance, scale]): CellWire) -> Self {
        Cell {
            character,
            x,
            y,
            width,
            height,
            left,
            top,
            advance,
            scale,
        }
    }
}

impl From<Cell> for CellWire {
    fn from(cell: Cell) -> Self {
        (
            cell.character,
            [cell.x, cell.y, cell.width, cell.height],
            [cell.left, cell.top, cell.advance, cell.scale],
        )
    }
}

/// How the atlas stores its glyphs.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// Atlas pixels from the outline to where the distance field ends; None for plain images.
    pub spread: Option<f32>,
    pub point_size: f32,
}

#[derive(Clone, Copy)]
struct GlyphBox {
    character: char,
    atlas: usize,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    left: f32,
    top: f32,
    advance: f32,
}

#[must_use]
pub fn cut(tree: &Tree, atlases: &[Gray], look: Look) -> Sheet {
    let boxes = list_boxes(tree, atlases);
    let cap = boxes
        .iter()
        .find(|glyph| glyph.character == 'H' && glyph.top > 0.)
        .map_or(look.point_size * CAP_SHARE, |glyph| glyph.top)
        .max(1.);
    // An image gets no sharper when enlarged; a distance field does.
    let scale = match look.spread {
        Some(_) => CAP_PIXELS / cap,
        None => (CAP_PIXELS / cap).min(1.),
    };
    let (mut x, mut y, mut row) = (0, 0, 0);
    let cells: Vec<Cell> = boxes
        .iter()
        .map(|glyph| {
            let (width, height) = match glyph.width > 0. && glyph.height > 0. {
                true => (padded(glyph.width, scale), padded(glyph.height, scale)),
                false => (0, 0),
            };
            if x + width > SHEET_WIDTH {
                (x, y, row) = (0, y + row + GAP, 0);
            }
            let cell = Cell {
                character: glyph.character,
                x: x as u32,
                y: y as u32,
                width: width as u32,
                height: height as u32,
                left: (glyph.left - 1.) / cap,
                top: (glyph.top + 1.) / cap,
                advance: glyph.advance / cap,
                scale: 1. / (scale * cap),
            };
            x += width + GAP;
            row = row.max(height);
            cell
        })
        .collect();
    let mut image = Gray {
        width: SHEET_WIDTH,
        height: (y + row).max(1),
        data: vec![0; SHEET_WIDTH * (y + row).max(1)],
    };
    for (cell, glyph) in cells.iter().zip(&boxes) {
        draw(&mut image, cell, glyph, &atlases[glyph.atlas], look, scale);
    }
    Sheet { image, cells }
}

/// The outline runs along the glyph's box, so its soft edge lies one atlas pixel outside.
fn padded(side: f32, scale: f32) -> usize {
    ((side + 2.) * scale).ceil() as usize
}

fn list_boxes(tree: &Tree, atlases: &[Gray]) -> Vec<GlyphBox> {
    let list = |key: &str| {
        tree.get(key)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
    };
    let boxes: Vec<GlyphBox> = if tmp_schema::is_new_schema(tree) {
        let glyphs: std::collections::HashMap<i64, &Value> = list("m_GlyphTable")
            .iter()
            .map(|glyph| (number(&glyph["m_Index"]) as i64, glyph))
            .collect();
        list("m_CharacterTable")
            .iter()
            .filter_map(|character| {
                let glyph = glyphs.get(&(number(&character["m_GlyphIndex"]) as i64))?;
                let atlas = number(&glyph["m_AtlasIndex"]) as usize;
                let height = i64::try_from(atlases.get(atlas)?.height).ok()?;
                let info = tmp_schema::to_glyph_info(&character["m_Unicode"], glyph, height);
                read_box(&info, atlas)
            })
            .collect()
    } else {
        list("m_glyphInfoList")
            .iter()
            .filter_map(|info| read_box(info, 0))
            .collect()
    };
    boxes
        .into_iter()
        .filter(|glyph| glyph.atlas < atlases.len())
        .collect()
}

fn read_box(info: &Value, atlas: usize) -> Option<GlyphBox> {
    let field = |key: &str| number(&info[key]) as f32;
    Some(GlyphBox {
        character: char::from_u32(number(&info["id"]) as u32)?,
        atlas,
        x: field("x"),
        y: field("y"),
        width: field("width"),
        height: field("height"),
        left: field("xOffset"),
        top: field("yOffset"),
        advance: field("xAdvance"),
    })
}

fn draw(image: &mut Gray, cell: &Cell, glyph: &GlyphBox, atlas: &Gray, look: Look, scale: f32) {
    let samples = if look.spread.is_some() {
        1
    } else {
        IMAGE_SAMPLES
    };
    for row in 0..cell.height as usize {
        let start = (cell.y as usize + row) * image.width + cell.x as usize;
        let line = &mut image.data[start..start + cell.width as usize];
        for (column, pixel) in line.iter_mut().enumerate() {
            let inside = |index: usize, part: usize| {
                (index as f32 + (part as f32 + 0.5) / samples as f32) / scale - 1.
            };
            let sum: f32 = (0..samples * samples)
                .map(|part| {
                    let x = glyph.x + inside(column, part % samples);
                    let y = glyph.y + inside(row, part / samples);
                    sample(atlas, x, y)
                })
                .sum();
            let value = sum / (samples * samples) as f32;
            let ink = match look.spread {
                Some(spread) => ((value - 0.5) * 2. * spread * scale + 0.5).clamp(0., 1.),
                None => value,
            };
            *pixel = (ink * 255.).round() as u8;
        }
    }
}

/// Bilinear, 0 to 1; outside the atlas there is no ink.
fn sample(atlas: &Gray, x: f32, y: f32) -> f32 {
    let (x, y) = (x - 0.5, y - 0.5);
    let (left, top) = (x.floor(), y.floor());
    let (right_share, bottom_share) = (x - left, y - top);
    let pixel = |column: f32, row: f32| {
        if column < 0. || row < 0. || column >= atlas.width as f32 || row >= atlas.height as f32 {
            return 0.;
        }
        f32::from(atlas.data[row as usize * atlas.width + column as usize]) / 255.
    };
    let upper = pixel(left, top) * (1. - right_share) + pixel(left + 1., top) * right_share;
    let lower =
        pixel(left, top + 1.) * (1. - right_share) + pixel(left + 1., top + 1.) * right_share;
    upper * (1. - bottom_share) + lower * bottom_share
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_cut_glyph_keeps_its_ink_and_its_place_on_the_line() {
        // A 10 x 20 block whose top left corner is 5 pixels from the left and 10 from the top.
        let data = (0..40 * 40)
            .map(|at| {
                let (x, y) = (at % 40, at / 40);
                if (5..15).contains(&x) && (10..30).contains(&y) {
                    255
                } else {
                    0
                }
            })
            .collect();
        let atlas = Gray {
            width: 40,
            height: 40,
            data,
        };
        let Value::Object(tree) = json!({
            "m_CharacterTable": [{"m_Unicode": 72, "m_GlyphIndex": 3}],
            "m_GlyphTable": [{"m_Index": 3, "m_AtlasIndex": 0,
                "m_GlyphRect": {"m_X": 5, "m_Y": 10, "m_Width": 10, "m_Height": 20},
                "m_Metrics": {"m_Width": 10, "m_Height": 20, "m_HorizontalBearingX": 1,
                    "m_HorizontalBearingY": 20, "m_HorizontalAdvance": 12}}],
        }) else {
            unreachable!()
        };
        let look = Look {
            spread: None,
            point_size: 30.,
        };
        let sheet = cut(&tree, &[atlas], look);
        let cell = sheet.cells[0];
        assert_eq!((cell.width, cell.height), (12, 22));
        assert_eq!((cell.top, cell.advance), (1.05, 0.6));
        let ink = sheet
            .image
            .data
            .iter()
            .filter(|value| **value > 127)
            .count();
        assert_eq!(ink, 200);
    }
}
