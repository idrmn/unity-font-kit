use freya::prelude::{
    Alignment, Button, Checkbox, ChildrenExt, ContainerExt, ContainerPositionExt, ContainerSizeExt,
    ContainerWithContentExt, Content, Element, FontWeight, IntoElement, Popup,
    PopupThemePartialExt, Rect, ScrollView, Size, TextStyleExt, WritableUtils, rect,
};

use super::parts::{self, Tone};
use super::text_area::TextArea;
use super::theme::{self, SECONDARY, SMALL};
use super::ui::{Dialog, Ui};
use super::{actions, games, icons, status};
use crate::session::{self, FontKey, GameStatus};
use crate::work::plan::Entry;

pub fn view(ui: Ui) -> impl IntoElement {
    let dialog = ui.dialog.read().clone();
    let mut close = ui.dialog;
    let (width, title, body, buttons): (Size, String, Option<Element>, Element) = match dialog {
        Dialog::None => return Popup::new().on_close_request(move |_| close.set(Dialog::None)),
        Dialog::Folders => (
            Size::px(560.),
            "Find games".to_string(),
            Some(folders_body(ui).into()),
            close_button(ui, "Done").into(),
        ),
        Dialog::Updated(files) => (
            Size::px(480.),
            "The game was updated".to_string(),
            Some(updated_body(&files).into()),
            updated_buttons(ui).into(),
        ),
        Dialog::Restore => (
            Size::px(480.),
            "Restore the original game files?".to_string(),
            Some(
                theme::text(
                    "Every game file ufk changed goes back to its original state.",
                    theme::BODY,
                    SECONDARY,
                )
                .into(),
            ),
            restore_buttons(ui).into(),
        ),
        Dialog::RemoveGame(record) => (
            Size::px(480.),
            format!("Remove {} from the list?", record.name),
            Some(remove_body(ui, &record).into()),
            remove_buttons(ui, record).into(),
        ),
        Dialog::Unopened(record, reason) => (
            Size::px(480.),
            format!("Cannot open {}", record.name),
            Some(theme::text(reason, theme::BODY, SECONDARY).into()),
            unopened_buttons(ui, record).into(),
        ),
        Dialog::SaveFonts => (
            Size::px(480.),
            "Save fonts".to_string(),
            Some(
                checklist(
                ui,
                "A font gets its TTF or OTF file, a TextMeshPro font its atlas as PNG.",
                )
                .into(),
            ),
            save_fonts_buttons(ui).into(),
        ),
        Dialog::Notice(message) => (
            Size::px(480.),
            message,
            None,
            close_button(ui, "OK").into(),
        ),
        Dialog::Mark => (
            Size::px(480.),
            "Mark fonts".to_string(),
            Some(
                checklist(
                ui,
                "The picked fonts show their numbers in the game. Unmark puts back what the game had.",
                )
                .into(),
            ),
            mark_buttons(ui).into(),
        ),
        Dialog::ChangedFiles => (
            Size::px(720.),
            "Changed files".to_string(),
            Some(changes_body(ui).into()),
            changes_buttons(ui).into(),
        ),
        Dialog::Letters => (
            Size::px(720.),
            "Your letters".to_string(),
            Some(letters_body(ui).into()),
            letters_buttons(ui).into(),
        ),
    };
    Popup::new()
        .width(width)
        .on_close_request(move |_| close.set(Dialog::None))
        .child(
            theme::modal(rect())
                .width(Size::fill())
                .padding(24.)
                .spacing(16.)
                .child(
                    theme::text(title, theme::TITLE, theme::TEXT)
                        .font_weight(FontWeight::SEMI_BOLD),
                )
                .maybe_child(body)
                .child(
                    rect()
                        .width(Size::fill())
                        .horizontal()
                        .main_align(Alignment::End)
                        .child(buttons),
                ),
        )
}

const LIST_HEIGHT: f32 = 320.;

fn checklist(ui: Ui, about: &str) -> Rect {
    let mut ticked = ui.ticked;
    let chosen = ticked.read().clone();
    let entries: Vec<Entry> = ui
        .view
        .read()
        .iter()
        .flat_map(|game| &game.plan)
        .flat_map(|plan| plan.fonts.clone())
        .collect();
    let every: Vec<FontKey> = entries.iter().map(FontKey::of).collect();
    let rows = entries.iter().enumerate().map(|(index, entry)| {
        let key = FontKey::of(entry);
        let selected = chosen.contains(&key);
        parts::choice(false, 36.)
            .on_press(move |_| {
                let mut next = ticked.peek().clone();
                match selected {
                    true => next.retain(|kept| kept != &key),
                    false => next.push(key.clone()),
                }
                ticked.set(next);
            })
            .child(
                rect()
                    .width(Size::fill())
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .content(Content::flex())
                    .spacing(12.)
                    .child(Checkbox::new().selected(selected))
                    .child(
                        theme::text((index + 1).to_string(), SMALL, SECONDARY).width(Size::px(20.)),
                    )
                    .child(
                        theme::line(entry.font.clone(), theme::BODY, theme::TEXT)
                            .width(Size::flex(1.)),
                    )
                    .maybe_child(
                        (entry.texts > 0)
                            .then(|| theme::text(status::count_texts(entry), SMALL, SECONDARY)),
                    ),
            )
            .into()
    });
    rect()
        .width(Size::fill())
        .spacing(16.)
        .child(theme::text(about, theme::BODY, SECONDARY))
        .child(
            rect()
                .horizontal()
                .spacing(8.)
                .child(plain("Select all").on_press(move |_| ticked.set(every.clone())))
                .child(plain("Select none").on_press(move |_| ticked.set(Vec::new()))),
        )
        .child(
            rect()
                .width(Size::fill())
                .margin((0., -parts::CHOICE_PADDING))
                .child(
                    ScrollView::new()
                        .height(Size::Inner)
                        .max_height(Size::px(LIST_HEIGHT))
                        .child(rect().width(Size::fill()).children(rows)),
                ),
        )
}

fn plain(text: &str) -> Button {
    parts::button(Tone::Plain, None, text)
}

fn primary(text: &str) -> Button {
    parts::button(Tone::Primary, None, text)
}

fn cancel(ui: Ui, text: &str) -> Button {
    let mut dialog = ui.dialog;
    plain(text).on_press(move |_| dialog.set(Dialog::None))
}

fn mark_buttons(ui: Ui) -> Rect {
    let mut dialog = ui.dialog;
    let keys = ui.ticked.read().clone();
    let ready = !keys.is_empty();
    rect()
        .horizontal()
        .spacing(8.)
        .child(cancel(ui, "Cancel"))
        .child(parts::ready_button(
            ready,
            primary("Generate").on_press(move |_| {
                dialog.set(Dialog::None);
                actions::mark(ui, keys.clone());
            }),
        ))
}

fn letters_body(ui: Ui) -> Rect {
    rect()
        .width(Size::fill())
        .spacing(10.)
        .child(theme::text(
            "Every letter and mark your texts use. ufk checks each font against them.",
            theme::BODY,
            SECONDARY,
        ))
        .child(TextArea::new(ui.letters_draft).min_height(200.))
}

fn letters_buttons(ui: Ui) -> Rect {
    let mut dialog = ui.dialog;
    let (mut chars, mut preset, draft) = (ui.chars, ui.preset, ui.letters_draft);
    let mut custom_letters = ui.custom_letters;
    let typed = session::name_letters(&draft.read());
    let named = typed.preset.clone();
    let use_typed = primary("Use these letters").on_press(move |_| {
        custom_letters.set(draft.read().clone());
        chars.set(draft.read().clone());
        preset.set(named.clone());
        dialog.set(Dialog::None);
    });
    rect()
        .horizontal()
        .spacing(8.)
        .child(cancel(ui, "Cancel"))
        .child(parts::ready_button(!typed.letters.is_empty(), use_typed))
}

fn close_button(ui: Ui, label: &str) -> Button {
    let mut dialog = ui.dialog;
    primary(label).on_press(move |_| dialog.set(Dialog::None))
}

const MEGABYTE: f64 = 1024. * 1024.;

const CHANGE_COLUMNS: [f32; 3] = [3., 3., 1.4];

fn change_row(cells: [Element; 3]) -> Rect {
    rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::flex())
        .spacing(16.)
        .children(
            cells
                .into_iter()
                .zip(CHANGE_COLUMNS)
                .map(|(cell, share)| rect().width(Size::flex(share)).child(cell).into()),
        )
}

fn changes_body(ui: Ui) -> Rect {
    let Some(game) = ui.view.read().clone() else {
        return rect();
    };
    let rows = game.changes.iter().map(|change| {
        let fonts = match change.fonts.is_empty() {
            true => theme::text("the game's list of files", theme::BODY, SECONDARY),
            false => theme::text(change.fonts.join(", "), theme::BODY, theme::TEXT),
        };
        let megabytes = |size: u64| size as f64 / MEGABYTE;
        let size = format!(
            "{:.1} → {:.1} MB",
            megabytes(change.original_size),
            megabytes(change.size)
        );
        rect()
            .width(Size::fill())
            .child(theme::divider())
            .child(
                change_row([
                    theme::text(change.file.clone(), theme::BODY, theme::TEXT)
                        .font_weight(FontWeight::MEDIUM)
                        .into(),
                    fonts.into(),
                    theme::text(size, theme::BODY, SECONDARY).into(),
                ])
                .padding((10., 0.)),
            )
            .into()
    });
    rect()
        .width(Size::fill())
        .spacing(10.)
        .child(theme::text(
            "ufk changed these files in the game folder. It keeps the originals.",
            theme::BODY,
            SECONDARY,
        ))
        .child(change_row(
            ["File", "Fonts", "Size"].map(|title| theme::caption(title).into()),
        ))
        .child(
            ScrollView::new()
                .height(Size::Inner)
                .max_height(Size::px(LIST_HEIGHT))
                .child(rect().width(Size::fill()).children(rows)),
        )
}

fn changes_buttons(ui: Ui) -> Rect {
    rect()
        .horizontal()
        .spacing(8.)
        .child(
            parts::button(Tone::Plain, Some(icons::OPEN_FOLDER), "Open folder")
                .on_press(move |_| open_game_folder(ui)),
        )
        .child(close_button(ui, "Close"))
}

fn open_game_folder(ui: Ui) {
    let Some(game) = ui.view.read().clone() else {
        return;
    };
    let mut dialog = ui.dialog;
    let opened = session::find_data_folder(&game.record)
        .and_then(|folder| open::that_detached(folder).map_err(Into::into));
    if let Err(failure) = opened {
        dialog.set(Dialog::Notice(format!(
            "Cannot open the folder: {failure:#}"
        )));
    }
}

fn has_changes(ui: Ui, record: &session::GameRecord) -> bool {
    ui.statuses
        .read()
        .get(&record.id)
        .is_some_and(|status| *status != GameStatus::Original)
}

fn remove_body(ui: Ui, record: &session::GameRecord) -> Rect {
    let text = match has_changes(ui, record) {
        true => {
            "ufk puts the original game files back, then deletes everything it kept for this game. Files a game update changed stay as they are."
        }
        false => "ufk deletes everything it kept for this game. The game files stay as they are.",
    };
    theme::text(text, theme::BODY, SECONDARY)
}

fn unopened_buttons(ui: Ui, record: session::GameRecord) -> Rect {
    let mut dialog = ui.dialog;
    rect()
        .horizontal()
        .spacing(8.)
        .child(
            parts::button(Tone::Plain, Some(icons::TRASH), "Remove this game…")
                .on_press(move |_| dialog.set(Dialog::RemoveGame(record.clone()))),
        )
        .child(close_button(ui, "Close"))
}

fn restore_buttons(ui: Ui) -> Rect {
    let mut dialog = ui.dialog;
    rect()
        .horizontal()
        .spacing(8.)
        .child(cancel(ui, "Cancel"))
        .child(
            parts::button(Tone::Danger, None, "Restore").on_press(move |_| {
                dialog.set(Dialog::None);
                actions::restore(ui);
            }),
        )
}

fn remove_buttons(ui: Ui, record: session::GameRecord) -> Rect {
    rect()
        .horizontal()
        .spacing(8.)
        .child(cancel(ui, "Cancel"))
        .child(
            parts::button(
                Tone::Danger,
                None,
                match has_changes(ui, &record) {
                    true => "Restore and remove",
                    false => "Remove",
                },
            )
            .on_press(move |_| games::remove_game(ui, &record)),
        )
}

fn listed_row(name: String, action: impl Into<Element>) -> Element {
    rect()
        .width(Size::fill())
        .height(Size::px(40.))
        .horizontal()
        .cross_align(Alignment::Center)
        .content(Content::flex())
        .spacing(12.)
        .child(theme::line(name, theme::BODY, theme::TEXT).width(Size::flex(1.)))
        .child(action)
        .into()
}

fn folders_body(ui: Ui) -> Rect {
    let library = ui.library.read();
    let folders = library.folders.iter().map(|folder| {
        let gone = folder.clone();
        listed_row(
            folder.display().to_string(),
            plain("Remove").on_press(move |_| games::remove_folder(ui, &gone)),
        )
    });
    let found_games = ui.found_games.read();
    let found = found_games.iter().map(|path| {
        let target = path.clone();
        let action: Element = match library.games.iter().any(|game| game.folder == *path) {
            true => theme::text("Added", SMALL, SECONDARY).into(),
            false => plain("Add")
                .on_press(move |_| games::add_to_library(ui, target.clone()))
                .into(),
        };
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        listed_row(name, action)
    });
    rect()
        .width(Size::fill())
        .spacing(16.)
        .child(
            rect()
                .width(Size::fill())
                .child(
                    rect()
                        .width(Size::fill())
                        .horizontal()
                        .cross_align(Alignment::Center)
                        .content(Content::flex())
                        .child(theme::caption("Folders").width(Size::flex(1.)))
                        .child(
                            parts::button(Tone::Plain, Some(icons::ADD_GAME), "Add folder…")
                                .on_press(move |_| games::add_folder(ui)),
                        ),
                )
                .children(folders),
        )
        .child(
            rect()
                .width(Size::fill())
                .child(theme::caption("Games found"))
                .child(
                    ScrollView::new()
                        .height(Size::Inner)
                        .max_height(Size::px(LIST_HEIGHT))
                        .child(rect().width(Size::fill()).children(found)),
                ),
        )
}

fn save_fonts_buttons(ui: Ui) -> Rect {
    let keys = ui.ticked.read().clone();
    let ready = !keys.is_empty();
    rect()
        .horizontal()
        .spacing(8.)
        .child(cancel(ui, "Cancel"))
        .child(parts::ready_button(
            ready,
            primary("Save to folder…").on_press(move |_| actions::save_fonts(ui, keys.clone())),
        ))
}

fn updated_body(files: &[String]) -> Rect {
    let count = files.len();
    let noun = if count == 1 { "file" } else { "files" };
    rect()
        .width(Size::fill())
        .spacing(8.)
        .child(theme::text(
            format!("{count} {noun} changed since your fonts were applied. Use the new files as originals and apply your fonts again?"),
            theme::BODY,
            theme::TEXT,
        ))
        .child(theme::text("Your font choices stay.", SMALL, SECONDARY))
}

fn updated_buttons(ui: Ui) -> Rect {
    let mut dialog = ui.dialog;
    rect()
        .horizontal()
        .spacing(8.)
        .child(cancel(ui, "Not now"))
        .child(primary("Use new files").on_press(move |_| {
            dialog.set(Dialog::None);
            actions::take_update(ui);
        }))
}
