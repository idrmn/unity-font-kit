use std::path::{Path, PathBuf};

use freya::prelude::{
    Alignment, ChildrenExt, ContainerExt, ContainerSizeExt, ContainerWithContentExt, Content,
    Element, FontWeight, KeyExt, Rect, ScrollView, Size, TextStyleExt, WritableUtils, rect, spawn,
    spawn_forever,
};

use super::icons;
use super::parts::{self, BarKind, Tone};
use super::specimen::{self, FaceKey, Scale};
use super::status::{self, Kind};
use super::theme::{self, SECONDARY, SMALL};
use super::ui::{Pick, Ui};
use super::{actions, sort, tasks};
use crate::crash;
use crate::session::{self, FontKey, FontOption, FontStatus, GameView};
use crate::work::plan::Entry;
use crate::work::project;

pub fn open(ui: Ui, key: FontKey) {
    if tasks::reject_busy(ui) {
        return;
    }
    let Some(game) = ui.view.peek().clone() else {
        return;
    };
    let current = game
        .replacements
        .get(&key)
        .map(|chosen| chosen.path.clone());
    let lost = current.is_none()
        && game
            .plan
            .iter()
            .flat_map(|plan| plan.fonts.iter())
            .any(|entry| FontKey::of(entry) == key && status::is_replaced(&game, entry));
    let start = current.clone().map_or(Pick::Original, Pick::File);
    let (mut page, mut options, mut error) = (ui.page, ui.options, ui.error);
    let (mut picked, mut kept) = (ui.picked, ui.kept);
    page.set(Some(key));
    let visit = start_visit(ui);
    error.set(None);
    picked.set(start.clone());
    kept.set((!lost).then(|| start.clone()));
    options.set(None);
    let letters = ui.current_letters();
    spawn_forever(async move {
        let read = tasks::read_aside(move || {
            let listed = session::list_options(&game, &letters)?;
            let matching = current.and_then(|path| find_same_file(&listed, &path));
            Ok((listed, matching))
        })
        .await;
        if *ui.visit.peek() != visit {
            return;
        }
        let (listed, matching) = match read {
            Ok(read) => read,
            Err(failure) => return options.set(Some(Err(crash::describe(&failure)))),
        };
        if let Some(same) = matching {
            if *picked.peek() == start {
                picked.set(Pick::File(same.clone()));
            }
            kept.set(Some(Pick::File(same)));
        }
        let added: Vec<FontOption> = match &*options.peek() {
            Some(Ok(shown)) => shown
                .iter()
                .filter(|option| !listed.iter().any(|known| known.path == option.path))
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        options.set(Some(Ok([listed, added].concat())));
    });
}

fn find_same_file(options: &[FontOption], path: &Path) -> Option<PathBuf> {
    let digest = project::hash_file(path).ok()?;
    options
        .iter()
        .find(|option| project::hash_file(&option.path).is_ok_and(|other| other == digest))
        .map(|option| option.path.clone())
}

fn start_visit(ui: Ui) -> usize {
    let mut visit = ui.visit;
    let next = *visit.peek() + 1;
    visit.set(next);
    next
}

fn close(ui: Ui) {
    start_visit(ui);
    let (mut page, mut error) = (ui.page, ui.error);
    page.set(None);
    error.set(None);
}

fn add_font(ui: Ui) {
    let (mut options, mut picked, mut error) = (ui.options, ui.picked, ui.error);
    let letters = ui.current_letters();
    let visit = *ui.visit.peek();
    spawn(async move {
        let Some(file) = rfd::AsyncFileDialog::new()
            .set_title("Add font file")
            .add_filter("Fonts", &["ttf", "otf"])
            .pick_file()
            .await
        else {
            return;
        };
        let path = file.path().to_path_buf();
        let read = tasks::read_aside(move || session::add_font_file(&path, &letters)).await;
        if *ui.visit.peek() != visit {
            return;
        }
        match read {
            Ok(added) => {
                error.set(None);
                picked.set(Pick::File(added.path.clone()));
                let mut shown = options.write();
                match shown.as_mut() {
                    Some(Ok(listed)) if listed.iter().any(|known| known.path == added.path) => {}
                    Some(Ok(listed)) => listed.push(added),
                    _ => *shown = Some(Ok(vec![added])),
                }
            }
            Err(failure) => error.set(Some(crash::describe(&failure))),
        }
    });
}

struct Chosen {
    path: PathBuf,
    label: String,
    missing: String,
}

pub fn view(ui: Ui, game: &GameView, entry: &Entry, failure: Option<Rect>) -> Rect {
    let picked = ui.picked.read().clone();
    let unchanged = ui.kept.read().as_ref() == Some(&picked);
    let listed = ui.options.read().clone();
    let options = listed.clone().and_then(Result::ok).unwrap_or_default();
    let current = game.replacements.get(&FontKey::of(entry));
    let chosen = picked.file().map(|path| {
        let known = current.filter(|_| unchanged);
        let option = options.iter().find(|option| option.path == path);
        Chosen {
            path: path.to_path_buf(),
            label: option
                .map(|option| option.label.clone())
                .or_else(|| known.map(|current| current.label.clone()))
                .unwrap_or_else(|| session::name_file(path)),
            missing: option.map_or_else(String::new, |option| option.missing.clone()),
        }
    });
    let hint = match listed {
        None => Some("Reading the fonts…".to_string()),
        Some(Err(reason)) => Some(reason),
        Some(Ok(listed)) if listed.is_empty() => Some(
            "No font in this game has all your letters. Add a font file that has them.".to_string(),
        ),
        Some(Ok(_)) => None,
    };
    rect()
        .key(FontKey::of(entry))
        .expanded()
        .content(Content::flex())
        .child(title_bar(ui, entry, chosen.as_ref(), unchanged))
        .maybe_child(failure)
        .child(compare(ui, game, entry, chosen.as_ref(), unchanged))
        .child(theme::divider())
        .child(tools(ui, chosen.is_some()))
        .maybe_child(hint.map(|hint| {
            rect()
                .padding((4., 16.))
                .child(theme::text(hint, theme::BODY, SECONDARY))
        }))
        .child(tiles(ui, &options, &picked))
}

const TITLE_WIDTH: f32 = 560.;

fn title_bar(ui: Ui, entry: &Entry, chosen: Option<&Chosen>, unchanged: bool) -> Rect {
    let key = FontKey::of(entry);
    let source = chosen.map(|chosen| chosen.path.clone());
    let action = chosen.map_or_else(
        || "Keep original".to_string(),
        |chosen| format!("Use {}", chosen.label),
    );
    let about: Vec<String> = (entry.texts > 0)
        .then(|| status::count_texts(entry))
        .into_iter()
        .chain(sort::list_files(entry).into_iter().map(String::from))
        .collect();
    parts::bar(BarKind::Place)
        .child(parts::icon_button(icons::BACK).on_press(move |_| close(ui)))
        .child(
            rect().padding((0., 4.)).child(
                parts::fit_line(entry.font.clone())
                    .max_width(Size::px(TITLE_WIDTH))
                    .font_size(theme::TITLE)
                    .font_weight(FontWeight::SEMI_BOLD),
            ),
        )
        .child(parts::gap().child(theme::line(about.join(", "), SMALL, SECONDARY)))
        .maybe_child((!unchanged).then(|| {
            parts::button(Tone::Primary, Some(icons::APPLY), &action).on_press(move |_| {
                close(ui);
                actions::choose_source(ui, key.clone(), source.clone());
            })
        }))
}

fn half(ui: Ui, face: &FaceKey, name: &str, shown: Option<Element>) -> Rect {
    rect()
        .width(Size::flex(1.))
        .spacing(4.)
        .child(specimen::line(ui, face, Scale::Large))
        .child(parts::name_with_status(name, shown))
}

fn compare(
    ui: Ui,
    game: &GameView,
    entry: &Entry,
    chosen: Option<&Chosen>,
    unchanged: bool,
) -> Rect {
    let key = FontKey::of(entry);
    let lacks = |missing: &str| {
        status::describe_lacking(missing)
            .as_ref()
            .map(parts::status)
    };
    let original = half(
        ui,
        &FaceKey::Game(key.clone()),
        "Original",
        lacks(&entry.missing),
    );
    let replacement = match chosen {
        Some(chosen) => {
            let shown = match unchanged {
                true => Some(parts::status(&status::describe_font(game, entry))),
                false => lacks(&chosen.missing),
            };
            half(
                ui,
                &FaceKey::File(chosen.path.clone()),
                &chosen.label,
                shown,
            )
        }
        None => rect()
            .width(Size::flex(1.))
            .height(Size::px(Scale::Large.height()))
            .main_align(Alignment::Center)
            .child(theme::text("No replacement", theme::BODY, SECONDARY)),
    };
    let notice = match game.statuses.get(&key).filter(|_| unchanged) {
        Some(FontStatus::Error(reason)) => Some((Kind::Error, vec![reason.clone()])),
        Some(FontStatus::Applied) => game
            .notes
            .get(&key)
            .filter(|notes| !notes.is_empty())
            .map(|notes| (Kind::Lacks, notes.clone())),
        _ => None,
    };
    rect()
        .width(Size::fill())
        .padding((24., 16., 28., 16.))
        .spacing(16.)
        .child(
            rect()
                .width(Size::fill())
                .horizontal()
                .content(Content::flex())
                .spacing(24.)
                .child(original)
                .child(replacement),
        )
        .maybe_child(notice.map(|(kind, lines)| parts::notice(kind, &lines)))
}

fn tools(ui: Ui, replaced: bool) -> Rect {
    let mut picked = ui.picked;
    parts::bar(BarKind::Tools)
        .child(
            rect()
                .width(Size::flex(1.))
                .child(parts::field(ui.sample, "Type to preview")),
        )
        .maybe_child(replaced.then(|| {
            parts::button(Tone::Plain, Some(icons::CLEAR), "Keep original")
                .on_press(move |_| picked.set(Pick::Original))
        }))
        .child(
            parts::button(Tone::Plain, Some(icons::ADD_FONT), "Add font file…")
                .on_press(move |_| add_font(ui)),
        )
}

const TILES: usize = 3;

fn tiles(ui: Ui, options: &[FontOption], picked: &Pick) -> Rect {
    let mut chosen = ui.picked;
    let rows = options.chunks(TILES).map(|line| {
        let filler = (line.len()..TILES).map(|_| rect().width(Size::flex(1.)).into());
        rect()
            .width(Size::fill())
            .horizontal()
            .content(Content::flex())
            .spacing(4.)
            .children(line.iter().map(|option| {
                let path = option.path.clone();
                let face = FaceKey::File(option.path.clone());
                let twins = options.iter().filter(|other| other.label == option.label);
                let name = match twins.count() {
                    1 => option.label.clone(),
                    _ => format!("{} ({})", option.label, session::name_file(&option.path)),
                };
                let selected = picked.file() == Some(option.path.as_path());
                rect()
                    .width(Size::flex(1.))
                    .child(
                        parts::font_tile(ui, &face, &name, &option.missing, selected)
                            .on_press(move |_| chosen.set(Pick::File(path.clone()))),
                    )
                    .into()
            }))
            .children(filler)
            .into()
    });
    rect().width(Size::fill()).height(Size::flex(1.)).child(
        ScrollView::new().child(
            rect()
                .width(Size::fill())
                .padding((0., 4., 8., 4.))
                .spacing(4.)
                .children(rows),
        ),
    )
}
