use freya::prelude::{
    Alignment, ChildrenExt, ContainerExt, ContainerSizeExt, ContainerWithContentExt, Content,
    Element, FontWeight, KeyExt, Rect, ScrollView, Size, StyleExt, TextStyleExt, Tooltip,
    TooltipContainer, WritableUtils, rect,
};

use super::icons;
use super::parts::{self, BarKind, MenuButton, MenuEntry, Tone};
use super::sort::{self, Sort, SortKey};
use super::specimen::{self, FaceKey, Scale};
use super::status::{self, Kind, Status};
use super::theme::{self, ERROR, FRAME, SECONDARY, SMALL, TEXT};
use super::ui::{Dialog, Ui};
use super::{actions, font_page};
use crate::session::{self, FontKey, GameState, GameView, ScanDepth};
use crate::work::plan::Entry;

const SEARCH_FROM: usize = 10;

pub fn tools(ui: Ui, game: &GameView) -> Rect {
    let bar = parts::bar(BarKind::Tools).child(letters_menu(ui));
    let Some(plan) = &game.plan else {
        return bar;
    };
    let scan = MenuButton::new(
        "Scan",
        Some(icons::FAST_SCAN),
        vec![
            MenuEntry::with_icon(icons::FAST_SCAN, "Fast scan", move |()| {
                actions::scan(ui, ScanDepth::Fast);
            }),
            MenuEntry::with_icon(icons::DEEP_SCAN, "Deep scan", move |()| {
                actions::scan(ui, ScanDepth::Deep);
            }),
        ],
    );
    let (mut dialog, mut ticked) = (ui.dialog, ui.ticked);
    let every: Vec<FontKey> = plan.fonts.iter().map(FontKey::of).collect();
    let lacking: Vec<FontKey> = plan
        .fonts
        .iter()
        .filter(|entry| !entry.missing.is_empty())
        .map(FontKey::of)
        .collect();
    let updated = matches!(game.state, GameState::Updated { .. });
    let can_mark = game.numbers.is_empty() && !updated;
    let searching = plan.fonts.len() > SEARCH_FROM || !ui.search.read().is_empty();
    bar.child(
        rect()
            .width(Size::flex(1.))
            .child(parts::field(ui.sample, "Type to preview")),
    )
    .maybe_child(searching.then(|| {
        rect()
            .width(Size::flex(1.))
            .child(parts::field(ui.search, "Search fonts or files"))
    }))
    .maybe_child((!updated).then_some(scan))
    .maybe_child(can_mark.then(|| {
        parts::button(Tone::Plain, Some(icons::MARK), "Mark…").on_press(move |_| {
            ticked.set(lacking.clone());
            dialog.set(Dialog::Mark);
        })
    }))
    .child(
        parts::button(Tone::Plain, Some(icons::SAVE), "Save fonts…").on_press(move |_| {
            ticked.set(every.clone());
            dialog.set(Dialog::SaveFonts);
        }),
    )
}

const PRESETS: [(&str, &str); 2] = [("uk", "Ukrainian"), ("pl", "Polish")];

fn letters_menu(ui: Ui) -> MenuButton {
    let (mut preset, mut chars) = (ui.preset, ui.chars);
    let (mut dialog, mut draft, custom_letters) = (ui.dialog, ui.letters_draft, ui.custom_letters);
    let untouched = session::letters_from_preset(&preset.read())
        .is_ok_and(|filled| session::join_text(&filled) == *chars.read());
    let chosen = PRESETS
        .iter()
        .find(|(id, _)| untouched && *id == preset.read().as_str())
        .map_or("Custom", |(_, label)| label);
    let custom = MenuEntry::new("Custom…", move |()| {
        let custom = custom_letters.peek().clone();
        draft.set(match custom.is_empty() {
            true => chars.peek().clone(),
            false => custom,
        });
        dialog.set(Dialog::Letters);
    })
    .selected(chosen == "Custom");
    let presets = PRESETS.iter().map(|(id, name)| {
        MenuEntry::new(*name, move |()| {
            if let Ok(filled) = session::letters_from_preset(id) {
                chars.set(session::join_text(&filled));
            }
            preset.set((*id).to_string());
        })
        .selected(chosen == *name)
    });
    MenuButton::new(chosen, None, presets.chain([custom]).collect())
}

pub fn first_scan(ui: Ui) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::flex(1.))
        .center()
        .child(
            rect()
                .horizontal()
                .spacing(8.)
                .child(
                    parts::button(Tone::Primary, Some(icons::FAST_SCAN), "Fast scan")
                        .on_press(move |_| actions::scan(ui, ScanDepth::Fast)),
                )
                .child(
                    parts::button(Tone::Plain, Some(icons::DEEP_SCAN), "Deep scan")
                        .on_press(move |_| actions::scan(ui, ScanDepth::Deep)),
                ),
        )
}

const USED_WIDTH: f32 = 72.;
const STATUS_WIDTH: f32 = 190.;
const ARROW_WIDTH: f32 = 16.;
const LABEL_WIDTH: f32 = 120.;
const ROW_HEIGHT: f32 = 70.;
const PICKED_HEIGHT: f32 = 36.;
const PICKED_SHARE: f32 = 36.;

struct Cells {
    font: Element,
    used: Option<Element>,
    replacement: Element,
    status: Element,
    arrow: Option<Element>,
}

fn row(cells: Cells) -> Rect {
    let fixed = |width: f32| rect().width(Size::px(width));
    let flexible = || rect().width(Size::flex(1.));
    rect()
        .width(Size::fill())
        .horizontal()
        .cross_align(Alignment::Center)
        .content(Content::flex())
        .spacing(24.)
        .child(flexible().child(cells.font))
        .maybe_child(cells.used.map(|used| fixed(USED_WIDTH).child(used)))
        .child(flexible().child(cells.replacement))
        .child(fixed(STATUS_WIDTH).child(cells.status))
        .child(fixed(ARROW_WIDTH).maybe_child(cells.arrow))
}

pub fn view(ui: Ui, game: &GameView) -> Rect {
    let counted = sort::has_counts(game);
    let sort = ui.sort.read().in_effect(counted);
    let search = ui.search.read().clone();
    let picked = sort::list_picked(game, sort);
    let rest = sort::list_rest(game, &search, sort);
    let all_picked = rest.is_empty() && search.trim().is_empty() && !picked.is_empty();
    let block = (!picked.is_empty()).then(|| {
        let rows = picked
            .iter()
            .map(|entry| picked_row(ui, game, entry, counted));
        let list = rect().width(Size::fill()).padding(4.).children(rows);
        match all_picked {
            true => rect()
                .width(Size::fill())
                .height(Size::flex(1.))
                .background(FRAME)
                .key("picked")
                .child(ScrollView::new().child(list)),
            false => rect()
                .width(Size::fill())
                .background(FRAME)
                .key("picked")
                .child(theme::divider())
                .child(
                    ScrollView::new()
                        .height(Size::Inner)
                        .max_height(Size::window_percent(PICKED_SHARE))
                        .child(list),
                ),
        }
    });
    rect()
        .width(Size::fill())
        .height(Size::flex(1.))
        .content(Content::flex())
        .child(head(ui, game, sort, counted))
        .child(theme::divider())
        .maybe_child(unread_files(&game.scan_errors))
        .maybe_child((!all_picked).then(|| rest_list(ui, game, rest, sort, counted).key("rest")))
        .maybe_child(block)
}

fn head(ui: Ui, game: &GameView, sort: Sort, counted: bool) -> Rect {
    let chosen_any = game
        .plan
        .iter()
        .flat_map(|plan| plan.fonts.iter())
        .any(|entry| status::is_replaced(game, entry));
    let clear = chosen_any.then(|| {
        TooltipContainer::new(Tooltip::new("Sets every font back to Keep original.")).child(
            parts::text_button(parts::underlined("Clear all"))
                .on_press(move |_| actions::clear_choices(ui)),
        )
    });
    let replacement = rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(8.)
        .child(theme::caption("Replacement"))
        .maybe_child(clear);
    rect()
        .width(Size::fill())
        .padding((0., 16.))
        .child(row(Cells {
            font: sort_head(ui, sort, SortKey::Name, "Font"),
            used: counted.then(|| sort_head(ui, sort, SortKey::Used, "Used in")),
            replacement: replacement.into(),
            status: sort_head(ui, sort, SortKey::Status, "Status"),
            arrow: None,
        }))
}

fn sort_head(ui: Ui, sort: Sort, key: SortKey, title: &str) -> Element {
    let by_file = key == SortKey::Name && sort.key == SortKey::File;
    let mark = match (by_file, sort.key == key, sort.descending) {
        (true, _, _) => " by file",
        (_, true, false) => " ↑",
        (_, true, true) => " ↓",
        (_, false, _) => "",
    };
    let color = match mark.is_empty() {
        true => SECONDARY,
        false => TEXT,
    };
    let mut chosen = ui.sort;
    rect()
        .offset_x(-parts::TEXT_BUTTON_PADDING)
        .child(
            parts::text_button(
                theme::text(format!("{title}{mark}"), SMALL, color).font_weight(FontWeight::MEDIUM),
            )
            .on_press(move |_| chosen.set(sort.after_click(key))),
        )
        .into()
}

fn rest_list(ui: Ui, game: &GameView, rest: Vec<Entry>, sort: Sort, counted: bool) -> Rect {
    let nothing = rest.is_empty();
    let nothing_found = match ui.search.read().trim().is_empty() {
        true => "No fonts found. Deep scan reads every game file.",
        false => "No font matches the search.",
    };
    let sections = sort::group_entries(rest, sort).into_iter().map(|section| {
        rect()
            .width(Size::fill())
            .maybe_child((!section.heading.is_empty()).then(|| {
                rect()
                    .padding((12., 12., 4., 12.))
                    .child(theme::caption(section.heading.clone()))
            }))
            .children(
                section
                    .entries
                    .iter()
                    .map(|entry| rest_row(ui, game, entry, sort, counted)),
            )
            .into()
    });
    rect().width(Size::fill()).height(Size::flex(1.)).child(
        ScrollView::new_controlled(ui.list_scroll).child(
            rect()
                .width(Size::fill())
                .padding(4.)
                .maybe_child(nothing.then(|| {
                    rect()
                        .padding(12.)
                        .child(theme::text(nothing_found, theme::BODY, SECONDARY))
                }))
                .children(sections),
        ),
    )
}

const LISTED_ERRORS: usize = 8;

fn unread_files(errors: &[String]) -> Option<Rect> {
    let count = errors.len();
    if count == 0 {
        return None;
    }
    let mut listed: Vec<String> = errors.iter().take(LISTED_ERRORS).cloned().collect();
    if count > LISTED_ERRORS {
        listed.push(format!("and {} more", count - LISTED_ERRORS));
    }
    let shown = Status {
        kind: Kind::Error,
        text: format!("{} could not be read", status::count_of(count, "file")),
        details: listed.join("; "),
    };
    Some(rect().padding((8., 16.)).child(parts::status(&shown)))
}

fn used_cell(entry: &Entry) -> Element {
    let shown = match entry.texts {
        0 => "–".to_string(),
        _ => status::count_texts(entry),
    };
    theme::line(shown, SMALL, SECONDARY).into()
}

fn name_line(entry: &Entry, show_file: bool) -> Rect {
    let files = sort::list_files(entry).join(", ");
    rect()
        .width(Size::fill())
        .horizontal()
        .cross_align(Alignment::Center)
        .content(Content::flex())
        .spacing(12.)
        .child(
            parts::fit_line(entry.font.clone())
                .font_size(SMALL)
                .font_weight(FontWeight::MEDIUM),
        )
        .maybe_child((show_file && !files.is_empty()).then(|| {
            rect().width(Size::flex(1.)).child(
                TooltipContainer::new(Tooltip::new(files.clone()))
                    .child(theme::line(files, SMALL, SECONDARY)),
            )
        }))
}

fn arrow() -> Element {
    icons::draw(icons::NEXT, SECONDARY).into()
}

fn rest_row(ui: Ui, game: &GameView, entry: &Entry, sort: Sort, counted: bool) -> Element {
    let key = FontKey::of(entry);
    let cells = Cells {
        font: rect()
            .width(Size::fill())
            .child(specimen::line(ui, &FaceKey::Game(key.clone()), Scale::Line))
            .child(name_line(entry, sort.key != SortKey::File))
            .into(),
        used: counted.then(|| used_cell(entry)),
        replacement: theme::text("Keep original", SMALL, SECONDARY).into(),
        status: parts::status(&status::describe_font(game, entry)),
        arrow: Some(arrow()),
    };
    parts::choice(false, ROW_HEIGHT)
        .on_press(move |_| font_page::open(ui, key.clone()))
        .child(row(cells))
        .into()
}

fn picked_row(ui: Ui, game: &GameView, entry: &Entry, counted: bool) -> Element {
    let key = FontKey::of(entry);
    let replacement: Element = match game.replacements.get(&key) {
        Some(chosen) => rect()
            .width(Size::fill())
            .horizontal()
            .cross_align(Alignment::Center)
            .content(Content::flex())
            .spacing(16.)
            .child(
                theme::line(chosen.label.clone(), SMALL, TEXT)
                    .font_weight(FontWeight::MEDIUM)
                    .width(Size::px(LABEL_WIDTH)),
            )
            .child(rect().width(Size::flex(1.)).child(specimen::line(
                ui,
                &FaceKey::File(chosen.path.clone()),
                Scale::Line,
            )))
            .into(),
        None if status::is_replaced(game, entry) => {
            theme::line(format!("{} (file not found)", entry.source), SMALL, ERROR).into()
        }
        None => theme::text("Keep original", SMALL, SECONDARY).into(),
    };
    let cells = Cells {
        font: name_line(entry, true).into(),
        used: counted.then(|| used_cell(entry)),
        replacement,
        status: parts::status(&status::describe_font(game, entry)),
        arrow: Some(arrow()),
    };
    parts::choice(false, PICKED_HEIGHT)
        .on_press(move |_| font_page::open(ui, key.clone()))
        .child(row(cells))
        .into()
}
