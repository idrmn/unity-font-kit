use freya::prelude::{
    Alignment, Border, BorderAlignment, Button, ButtonColorsThemePartial, ButtonLayoutThemePartial,
    ChildrenExt, Color, Component, ContainerExt, ContainerPositionExt, ContainerSizeExt,
    ContainerWithContentExt, Content, Element, Event, EventHandler, FontWeight, Gaps, Input,
    IntoElement, Label, Menu, MenuItem, Preference, PressEventData, Rect, ScrollView, Size, State,
    StyleExt, TextOverflow, TextStyleExt, Tooltip, TooltipContainer, WritableUtils, label, rect,
    use_state,
};

use super::icons::{self, Icon};
use super::specimen::{self, FaceKey};
use super::status::{self, Kind, Status};
use super::theme::{
    self, ACCENT, ERROR, ERROR_HOVER, FAINT, FRAME, HOVER, OK, SECONDARY, SELECTED, SMALL, TEXT,
    TINY, WARN,
};
use super::ui::Ui;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Primary,
    Danger,
}

const LABEL_WIDTH: f32 = 320.;
pub const TEXT_BUTTON_PADDING: f32 = 4.;
pub const CHOICE_PADDING: f32 = 12.;

#[must_use]
pub fn fit_line(value: impl Into<String>) -> Label {
    label()
        .text(value.into())
        .max_lines(1)
        .max_width(Size::px(LABEL_WIDTH))
        .text_overflow(TextOverflow::Ellipsis)
}

#[must_use]
pub fn button(tone: Tone, icon: Option<Icon>, text: &str) -> Button {
    let color = match tone {
        Tone::Plain => TEXT,
        Tone::Primary | Tone::Danger => Color::WHITE,
    };
    let content = rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(8.)
        .maybe_child(icon.map(|icon| icons::draw(icon, color)))
        .maybe_child((!text.is_empty()).then(|| fit_line(text)));
    let button = Button::new().child(match tone {
        Tone::Plain => content,
        Tone::Primary | Tone::Danger => content.font_weight(FontWeight::MEDIUM),
    });
    match tone {
        Tone::Plain => button,
        Tone::Primary => button.filled(),
        Tone::Danger => button.theme_colors(ButtonColorsThemePartial {
            background: Some(Preference::Specific(ERROR)),
            hover_background: Some(Preference::Specific(ERROR_HOVER)),
            color: Some(Preference::Specific(Color::WHITE)),
            ..Default::default()
        }),
    }
}

#[must_use]
pub fn ready_button(ready: bool, button: Button) -> Rect {
    rect()
        .opacity(if ready { 1. } else { 0.5 })
        .child(button.enabled(ready))
}

#[must_use]
pub fn icon_button(icon: Icon) -> Button {
    button(Tone::Plain, Some(icon), "").theme_layout(ButtonLayoutThemePartial {
        padding: Some(Preference::Specific(Gaps::new_all(0.))),
        width: Some(Preference::Specific(Size::px(theme::CONTROL_HEIGHT))),
        ..Default::default()
    })
}

#[must_use]
pub fn text_button(content: impl Into<Element>) -> Button {
    Button::new()
        .flat()
        .theme_layout(ButtonLayoutThemePartial {
            padding: Some(Preference::Specific(Gaps::new(
                0.,
                TEXT_BUTTON_PADDING,
                0.,
                TEXT_BUTTON_PADDING,
            ))),
            ..Default::default()
        })
        .child(content)
}

#[must_use]
pub fn underlined(text: &str) -> Rect {
    rect()
        .content(Content::fit())
        .child(theme::caption(text))
        .child(
            rect()
                .width(Size::fill_minimum())
                .height(Size::px(1.))
                .background(SECONDARY),
        )
}

#[must_use]
pub fn choice(selected: bool, height: f32) -> Button {
    Button::new()
        .flat()
        .theme_colors(ButtonColorsThemePartial {
            background: Some(Preference::Specific(match selected {
                true => SELECTED,
                false => Color::TRANSPARENT,
            })),
            hover_background: Some(Preference::Specific(match selected {
                true => SELECTED,
                false => HOVER,
            })),
            color: Some(Preference::Specific(TEXT)),
            ..Default::default()
        })
        .theme_layout(ButtonLayoutThemePartial {
            padding: Some(Preference::Specific(Gaps::new(
                0.,
                CHOICE_PADDING,
                0.,
                CHOICE_PADDING,
            ))),
            width: Some(Preference::Specific(Size::fill())),
            height: Some(Preference::Specific(Size::px(height))),
            ..Default::default()
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BarKind {
    Place,
    Tools,
}

#[must_use]
pub fn bar(kind: BarKind) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(56.))
        .horizontal()
        .cross_align(Alignment::Center)
        .content(Content::flex())
        .padding((0., 16.))
        .spacing(8.)
        .background(match kind {
            BarKind::Place => FRAME,
            BarKind::Tools => Color::TRANSPARENT,
        })
}

#[must_use]
pub fn gap() -> Rect {
    rect().width(Size::flex(1.))
}

const MARK_WIDTH: f32 = 16.;

fn draw_mark(kind: Kind) -> Option<Element> {
    let dot = |size: f32| {
        rect()
            .width(Size::px(size))
            .height(Size::px(size))
            .corner_radius(999.)
    };
    let color = color_of(kind);
    match kind {
        Kind::Lacks => Some(icons::draw(icons::MISSING, color).into()),
        Kind::Applied => Some(icons::draw(icons::APPLY, color).into()),
        Kind::Marked => Some(icons::draw(icons::MARK, color).into()),
        Kind::Updated => Some(icons::draw(icons::ALERT, color).into()),
        Kind::Error => Some(icons::draw(icons::CLOSE, color).into()),
        Kind::Pending => Some(dot(8.).background(color).into()),
        Kind::Original => Some(
            dot(8.)
                .border(
                    Border::new()
                        .fill(color)
                        .width(1.5)
                        .alignment(BorderAlignment::Inner),
                )
                .into(),
        ),
        Kind::Complete => None,
    }
}

fn color_of(kind: Kind) -> Color {
    match kind {
        Kind::Lacks | Kind::Updated => WARN,
        Kind::Applied => OK,
        Kind::Pending | Kind::Marked => ACCENT,
        Kind::Error => ERROR,
        Kind::Complete | Kind::Original => SECONDARY,
    }
}

#[must_use]
pub fn status(shown: &Status) -> Element {
    let line = rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(6.)
        .maybe_child(
            draw_mark(shown.kind)
                .map(|mark| rect().width(Size::px(MARK_WIDTH)).center().child(mark)),
        )
        .child(
            fit_line(shown.text.clone())
                .font_size(SMALL)
                .font_weight(FontWeight::MEDIUM)
                .color(color_of(shown.kind)),
        );
    if shown.details.is_empty() {
        return line.into();
    }
    TooltipContainer::new(Tooltip::new(shown.details.clone()))
        .child(line)
        .into()
}

const NOTICE_LINES: usize = 3;

#[must_use]
pub fn notice(kind: Kind, lines: &[String]) -> Rect {
    let color = color_of(kind);
    rect()
        .width(Size::fill())
        .padding((8., 12.))
        .spacing(4.)
        .corner_radius(theme::corners())
        .border(theme::outline(color))
        .children(lines.iter().map(|line| {
            theme::line(capitalize(line), SMALL, color)
                .max_lines(NOTICE_LINES)
                .into()
        }))
}

fn capitalize(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

pub const NAME_WIDTH: f32 = 236.;

#[must_use]
pub fn game_label(name: &str, shown: &Status, engine: String) -> Rect {
    rect()
        .width(Size::px(NAME_WIDTH))
        .padding((4., 0.))
        .spacing(3.)
        .child(
            label()
                .text(name.to_string())
                .max_lines(2)
                .text_overflow(TextOverflow::Ellipsis)
                .width(Size::fill())
                .font_weight(FontWeight::MEDIUM),
        )
        .child(status(shown))
        .child(theme::line(engine, TINY, FAINT))
}

const TILE_HEIGHT: f32 = 66.;

pub fn font_tile(ui: Ui, face: &FaceKey, name: &str, missing: &str, selected: bool) -> Button {
    choice(selected, TILE_HEIGHT).child(
        rect()
            .width(Size::fill())
            .child(specimen::line(ui, face, specimen::Scale::Line))
            .child(name_with_status(
                name,
                status::describe_lacking(missing).as_ref().map(status),
            )),
    )
}

#[must_use]
pub fn name_with_status(name: &str, shown: Option<Element>) -> Rect {
    rect()
        .width(Size::fill())
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(12.)
        .child(
            fit_line(name)
                .font_size(SMALL)
                .font_weight(FontWeight::MEDIUM),
        )
        .maybe_child(shown)
}

const CLEAR_SIZE: f32 = 24.;

#[must_use]
pub fn field(value: State<String>, placeholder: &'static str) -> Input {
    let field = Input::new(value)
        .placeholder(placeholder)
        .width(Size::fill());
    if value.read().is_empty() {
        return field;
    }
    let mut value = value;
    field.trailing(
        Button::new()
            .flat()
            .theme_layout(ButtonLayoutThemePartial {
                padding: Some(Preference::Specific(Gaps::new_all(0.))),
                width: Some(Preference::Specific(Size::px(CLEAR_SIZE))),
                height: Some(Preference::Specific(Size::px(CLEAR_SIZE))),
                ..Default::default()
            })
            .on_pointer_down(move |_| value.set(String::new()))
            .child(icons::draw(icons::CLOSE, SECONDARY)),
    )
}

#[derive(Clone, PartialEq)]
pub struct MenuEntry {
    content: Element,
    selected: bool,
    divided: bool,
    run: EventHandler<()>,
}

impl MenuEntry {
    #[must_use]
    pub fn new(content: impl Into<Element>, run: impl FnMut(()) + 'static) -> Self {
        MenuEntry {
            content: content.into(),
            selected: false,
            divided: false,
            run: EventHandler::new(run),
        }
    }

    #[must_use]
    pub fn with_icon(icon: Icon, text: &str, run: impl FnMut(()) + 'static) -> Self {
        let content = rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(8.)
            .child(icons::draw(icon, TEXT))
            .child(fit_line(text));
        MenuEntry::new(content, run)
    }

    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    #[must_use]
    pub fn divided(mut self) -> Self {
        self.divided = true;
        self
    }
}

#[derive(Clone, PartialEq)]
pub struct MenuButton {
    text: String,
    icon: Option<Icon>,
    listed: Vec<MenuEntry>,
    entries: Vec<MenuEntry>,
}

impl MenuButton {
    #[must_use]
    pub fn new(text: impl Into<String>, icon: Option<Icon>, entries: Vec<MenuEntry>) -> Self {
        MenuButton {
            text: text.into(),
            icon,
            listed: Vec::new(),
            entries,
        }
    }

    #[must_use]
    pub fn listed(mut self, listed: Vec<MenuEntry>) -> Self {
        self.listed = listed;
        self
    }
}

const MENU_PADDING: f32 = 12.;
const LISTED_SHARE: f32 = 60.;

impl Component for MenuButton {
    fn render(&self) -> impl IntoElement {
        let mut open = use_state(|| false);
        let content = rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(8.)
            .maybe_child(self.icon.map(|icon| icons::draw(icon, TEXT)))
            .child(fit_line(self.text.clone()))
            .child(icons::draw(icons::MORE, TEXT));
        let draw = move |entry: MenuEntry| -> Vec<Element> {
            let run = entry.run;
            let item = MenuItem::new()
                .selected(entry.selected)
                .padding((6., MENU_PADDING))
                .on_press(move |_| {
                    open.set_if_modified(false);
                    run.call(());
                })
                .child(entry.content);
            let line = entry.divided.then(|| {
                rect()
                    .width(Size::fill_minimum())
                    .height(Size::px(1.))
                    .margin((4., 0.))
                    .background(theme::LINE)
                    .into()
            });
            line.into_iter().chain([item.into()]).collect()
        };
        let listed = (!self.listed.is_empty()).then(|| {
            let items: Vec<Element> = self.listed.iter().cloned().flat_map(draw).collect();
            ScrollView::new()
                .width(Size::px(NAME_WIDTH + 2. * MENU_PADDING))
                .height(Size::Inner)
                .max_height(Size::window_percent(LISTED_SHARE))
                .child(rect().width(Size::fill()).children(items))
        });
        let items: Vec<Element> = self.entries.iter().cloned().flat_map(draw).collect();
        let menu = Menu::new()
            .on_close(move |()| open.set_if_modified(false))
            .maybe_child(listed)
            .children(items);
        rect()
            .child(
                Button::new()
                    .on_press(move |event: Event<PressEventData>| {
                        event.prevent_default();
                        event.stop_propagation();
                        open.toggle();
                    })
                    .child(content),
            )
            .maybe_child(open().then(|| {
                rect().width(Size::px(0.)).height(Size::px(0.)).child(
                    rect()
                        .width(Size::window_percent(100.))
                        .padding((4., 0., 0., 0.))
                        .child(menu),
                )
            }))
    }
}
