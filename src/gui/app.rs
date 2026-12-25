use std::collections::HashMap;
use std::thread;
use std::time::Duration;

use freya::prelude::{
    ChildrenExt, Component, ContainerExt, ContainerPositionExt, ContainerSizeExt,
    ContainerWithContentExt, Content, Event, EventHandlersExt, IntoElement, KeyExt, LaunchConfig,
    Layer, LayerExt, PointerEventData, Position, PressEventData, Rect, Size, StyleExt,
    TextStyleExt, WindowConfig, WritableUtils, launch, rect, spawn, use_hook, use_init_theme,
    use_side_effect,
};

use super::parts::{self, Tone};
use super::status::Kind;
use super::theme::{self, SECONDARY, SHEET, TEXT};
use super::ui::{self, Ui};
use super::{actions, dialogs, font_list, font_page, game_bar, games, icons, specimen, tasks};
use crate::crash;
use crate::session::{self, FontKey, ScanDepth};

pub fn run() {
    launch(
        theme::FONTS
            .iter()
            .fold(LaunchConfig::new(), |config, (name, data)| {
                config.with_font(*name, *data)
            })
            .with_default_font(theme::FONT)
            .with_window(
                add_icon(WindowConfig::new(app))
                    .with_title("ufk")
                    .with_size(1180., 700.)
                    .with_min_size(1180., 560.),
            ),
    )
}

#[cfg(windows)]
fn add_icon(window: WindowConfig) -> WindowConfig {
    use freya::winit::dpi::PhysicalSize;
    use freya::winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
    use freya::winit::window::Icon;

    window.with_window_attributes(|attributes, screens| {
        let scale = screens
            .primary_monitor()
            .map_or(1., |screen| screen.scale_factor());
        let load = |side: f64| {
            let side = (side * scale).round() as u32;
            Icon::from_resource(1, Some(PhysicalSize::new(side, side))).ok()
        };
        attributes
            .with_window_icon(load(16.))
            .with_taskbar_icon(load(32.))
    })
}

#[cfg(not(windows))]
fn add_icon(window: WindowConfig) -> WindowConfig {
    window.with_icon(LaunchConfig::window_icon(include_bytes!(
        "../../assets/icon/ufk.png"
    )))
}

pub fn app() -> impl IntoElement {
    use_hook(crash::install_hook);
    use_init_theme(theme::build);
    let ui = ui::use_ui();
    use_hook(move || games::open_last(ui));
    use_side_effect(move || recheck_letters(ui));
    use_side_effect(move || note_statuses(ui));
    use_side_effect(move || specimen::load_faces(ui));
    use_side_effect(move || {
        let _ = (ui.search.read(), ui.sort.read());
        let mut scroll = ui.list_scroll;
        spawn(async move {
            scroll.scroll_to_y(0);
        });
    });
    rect()
        .expanded()
        .background(SHEET)
        .color(TEXT)
        .font_family(theme::FONT)
        .font_size(theme::BODY)
        .child(screen(ui))
        .child(dialogs::view(ui))
        .child(Blocker { ui })
}

fn screen(ui: Ui) -> Rect {
    let failure = ui.error.read().clone().map(|message| {
        rect()
            .width(Size::fill())
            .padding((12., 16.))
            .child(parts::notice(Kind::Error, &[message]))
    });
    let page = rect().key("main").expanded().content(Content::flex());
    let Some(game) = ui.view.read().clone() else {
        return page
            .child(game_bar::view(ui))
            .maybe_child(failure)
            .maybe_child(ui.busy.read().is_none().then(|| invite(ui)));
    };
    let opened = ui.page.read().clone().and_then(|key| {
        game.plan
            .iter()
            .flat_map(|plan| plan.fonts.iter())
            .find(|entry| FontKey::of(entry) == key)
    });
    if let Some(entry) = opened {
        return font_page::view(ui, &game, entry, failure);
    }
    page.child(game_bar::view(ui))
        .maybe_child(failure)
        .child(font_list::tools(ui, &game))
        .child(match game.plan {
            Some(_) => font_list::view(ui, &game).key("fonts"),
            None => font_list::first_scan(ui).key("first scan"),
        })
}

fn invite(ui: Ui) -> Rect {
    let page = rect()
        .width(Size::fill())
        .height(Size::flex(1.))
        .center()
        .spacing(16.);
    if !ui.library.read().games.is_empty() {
        return page.child(theme::text(
            "Pick another game in the menu above.",
            theme::BODY,
            SECONDARY,
        ));
    }
    page.child(theme::text("Add a game to start.", theme::BODY, SECONDARY))
        .child(
            parts::button(Tone::Primary, Some(icons::ADD_GAME), "Add game…")
                .on_press(move |_| games::add_game(ui)),
        )
}

#[derive(Clone, PartialEq)]
struct Blocker {
    ui: Ui,
}

pub const BLOCKER_LAYER: u8 = 1;

impl Component for Blocker {
    fn render(&self) -> impl IntoElement {
        let busy = self.ui.busy.read().is_some();
        rect()
            .layer(Layer::OverlayLevel(BLOCKER_LAYER))
            .position(Position::new_global().top(0.).left(0.))
            .maybe_child(busy.then(|| {
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .on_pointer_down(|event: Event<PointerEventData>| event.stop_propagation())
                    .on_press(|event: Event<PressEventData>| event.stop_propagation())
            }))
    }
}

fn note_statuses(ui: Ui) {
    let games = ui.library.read().games.clone();
    let open = ui
        .view
        .read()
        .as_ref()
        .map(|view| (view.record.id.clone(), session::status_of(view)));
    let mut statuses = ui.statuses;
    let known = statuses.peek().clone();
    let mut next: HashMap<String, session::GameStatus> = games
        .iter()
        .map(|game| {
            let status = known
                .get(&game.id)
                .copied()
                .unwrap_or_else(|| session::read_status(game));
            (game.id.clone(), status)
        })
        .collect();
    next.extend(open);
    if next != known {
        statuses.set(next);
    }
}

const BUSY_CHECK: Duration = Duration::from_millis(300);

fn recheck_letters(ui: Ui) {
    let typed = (ui.preset.read().clone(), ui.chars.read().clone());
    spawn(async move {
        while ui.busy.peek().is_some() {
            blocking::unblock(move || thread::sleep(BUSY_CHECK)).await;
        }
        let now = (ui.preset.peek().clone(), ui.chars.peek().clone());
        let Some(game) = ui.view.peek().clone() else {
            return;
        };
        let checked = (
            game.letters.preset.clone(),
            session::join_text(&game.letters),
        );
        if now != typed || now == checked || game.plan.is_none() {
            return;
        }
        if !game.rechecks {
            actions::scan(ui, ScanDepth::Fast);
            return;
        }
        let (preset, chars) = now;
        let letters = session::split_text(&chars, &preset);
        let record = game.record.clone();
        let mut view = ui.view;
        tasks::run(
            ui,
            "Checking the letters",
            move |_| session::recheck(&record, &letters),
            move |checked| view.set(Some(checked)),
        );
    });
}
