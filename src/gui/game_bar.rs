use freya::prelude::{
    Alignment, ChildrenExt, ContainerExt, ContainerWithContentExt, Element, KeyExt, Layer,
    LayerExt, ProgressBar, Rect, Size, TextStyleExt, Tooltip, TooltipContainer, WritableUtils,
    rect,
};

use super::app::BLOCKER_LAYER;
use super::parts::{self, BarKind, MenuButton, MenuEntry, Tone};
use super::theme::{self, SECONDARY, SMALL};
use super::ui::{Dialog, Ui};
use super::{actions, games, icons, status, tasks};
use crate::progress::Progress;
use crate::session::{self, GameRecord, GameState, GameStatus, GameView};

pub fn view(ui: Ui) -> Rect {
    let game = ui.view.read().clone();
    let running = ui.busy.read().clone().filter(|_| *ui.slow.read());
    let bar = parts::bar(BarKind::Place).child(menu(ui, game.as_ref()));
    if let Some(progress) = running {
        return bar.key("progress").children(draw_progress(ui, &progress));
    }
    let Some(game) = game else {
        return bar;
    };
    let shown = status::describe_game(session::status_of(&game));
    let message = match game.numbers.is_empty() {
        _ if game.unfinished && game.state == GameState::Applied => {
            Some("The last Apply did not finish. Apply again or restore.".to_string())
        }
        true => ui.done.read().clone(),
        false => Some("Start the game to see the numbers.".to_string()),
    };
    bar.child(
        rect()
            .padding((0., 0., 0., 8.))
            .child(parts::status(&shown)),
    )
    .child(
        parts::gap()
            .padding((0., 8., 0., 4.))
            .maybe_child(message.map(|text| theme::line(text, SMALL, SECONDARY))),
    )
    .children(list_actions(ui, &game))
}

fn menu(ui: Ui, open: Option<&GameView>) -> MenuButton {
    let mut dialog = ui.dialog;
    let library = ui.library.read();
    let statuses = ui.statuses.read();
    let listed = library.games.iter().map(|game| {
        let id = game.id.clone();
        let status = statuses
            .get(&game.id)
            .copied()
            .unwrap_or(GameStatus::Original);
        MenuEntry::new(label_game(game, status), move |()| {
            games::open_game(ui, &id)
        })
        .selected(open.is_some_and(|view| view.record.id == game.id))
    });
    let add = MenuEntry::with_icon(icons::ADD_GAME, "Add game…", move |()| {
        games::add_game(ui)
    });
    let add = match library.games.is_empty() {
        true => add,
        false => add.divided(),
    };
    let find = MenuEntry::with_icon(icons::FIND_GAMES, "Find games…", move |()| {
        games::open_find_games(ui);
    });
    let remove = open.map(|view| {
        let record = view.record.clone();
        MenuEntry::with_icon(icons::TRASH, "Remove this game…", move |()| {
            dialog.set(Dialog::RemoveGame(record.clone()));
        })
        .divided()
    });
    let name = open.map_or("Games", |view| view.record.name.as_str());
    let entries: Vec<MenuEntry> = [add, find].into_iter().chain(remove).collect();
    MenuButton::new(name, None, entries).listed(listed.collect())
}

fn label_game(game: &GameRecord, status: GameStatus) -> Rect {
    let engine = format!("Unity {}, {}", game.unity_version, game.backend);
    parts::game_label(&game.name, &status::describe_game(status), engine)
}

fn list_actions(ui: Ui, game: &GameView) -> Vec<Element> {
    let mut dialog = ui.dialog;
    let discard = game.discardable.then(|| {
        let button = parts::button(Tone::Plain, Some(icons::CLOSE), "Discard")
            .on_press(move |_| actions::discard_changes(ui));
        TooltipContainer::new(Tooltip::new(
            "Forgets the changes you have not applied. The game files stay as they are.",
        ))
        .child(button)
        .into()
    });
    if let GameState::Updated { files } = &game.state {
        let files = files.clone();
        let take = parts::button(Tone::Primary, None, "Use new game files…")
            .on_press(move |_| dialog.set(Dialog::Updated(files.clone())));
        return discard.into_iter().chain([take.into()]).collect();
    }
    let marked = !game.numbers.is_empty();
    let changed = (!game.changes.is_empty()).then(|| {
        parts::button(Tone::Plain, Some(icons::CHANGES), "Changed files…")
            .on_press(move |_| dialog.set(Dialog::ChangedFiles))
            .into()
    });
    let restore = (game.state == GameState::Applied && (!marked || game.unfinished)).then(|| {
        parts::button(Tone::Plain, Some(icons::RESTORE), "Restore…")
            .on_press(move |_| dialog.set(Dialog::Restore))
            .into()
    });
    let export = session::can_export(game).then(|| {
        parts::button(Tone::Plain, Some(icons::EXPORT), "Export patch…")
            .on_press(move |_| actions::export_patch(ui))
            .into()
    });
    let changes = status::count_changes(game);
    let apply = (changes > 0).then(|| {
        let tone = match marked && !game.unfinished {
            true => Tone::Plain,
            false => Tone::Primary,
        };
        let label = format!("Apply {}", status::count_of(changes, "change"));
        parts::button(tone, Some(icons::APPLY), &label)
            .on_press(move |_| actions::apply(ui))
            .into()
    });
    let unmark = (marked && !game.unfinished).then(|| {
        parts::button(Tone::Primary, Some(icons::UNMARK), "Unmark")
            .on_press(move |_| actions::unmark(ui))
            .into()
    });
    [changed, restore, export, discard, apply, unmark]
        .into_iter()
        .flatten()
        .collect()
}

const PROGRESS_WIDTH: f32 = 160.;

fn draw_progress(ui: Ui, progress: &Progress) -> Vec<Element> {
    let share = match progress.total {
        0 => 0.,
        total => progress.done as f32 / total as f32 * 100.,
    };
    let step = parts::gap()
        .main_align(Alignment::End)
        .horizontal()
        .padding((0., 8.))
        .child(
            parts::fit_line(progress.step.clone())
                .font_size(SMALL)
                .color(SECONDARY),
        );
    let stop = ui.stoppable.read().then(|| {
        rect()
            .layer(Layer::OverlayLevel(BLOCKER_LAYER + 1))
            .child(
                parts::button(Tone::Plain, Some(icons::STOP), "Stop").on_press(|_| tasks::stop()),
            )
            .into()
    });
    [
        step.into(),
        ProgressBar::new(share)
            .width(Size::px(PROGRESS_WIDTH))
            .into(),
    ]
    .into_iter()
    .chain(stop)
    .collect()
}
