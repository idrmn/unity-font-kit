use freya::prelude::{
    Border, BorderAlignment, ButtonColorsThemePreference, ButtonLayoutThemePreference,
    CheckboxThemePreference, ChildrenExt, Color, ColorsSheet, ContainerSizeExt, CornerRadius,
    FontWeight, Gaps, InputColorsThemePreference, InputLayoutThemePreference, Label,
    MenuContainerThemePreference, MenuItemThemePreference, PopupThemePreference, Preference,
    ProgressBarThemePreference, Rect, ScrollBarThemePreference, Shadow, Size, StyleExt,
    SwitchColorsThemePreference, TextOverflow, TextStyleExt, Theme, TooltipThemePreference, label,
    light_theme, rect,
};

pub const FONT: &str = "IBM Plex Sans";
pub const FONTS: [(&str, &[u8]); 3] = [
    (FONT, crate::fonts::numbers::LETTERS),
    (
        FONT,
        include_bytes!("../../assets/fonts/IBMPlexSans-Medium.otf"),
    ),
    (
        FONT,
        include_bytes!("../../assets/fonts/IBMPlexSans-SemiBold.otf"),
    ),
];

pub const SHEET: Color = Color::from_rgb(255, 255, 255);
pub const FRAME: Color = Color::from_rgb(241, 243, 246);
pub const SELECTED: Color = Color::from_rgb(227, 232, 240);
pub const CONTROL: Color = Color::from_rgb(230, 233, 237);
pub const CONTROL_HOVER: Color = Color::from_rgb(217, 221, 227);
pub const HOVER: Color = Color::from_argb(20, 20, 24, 28);
pub const LINE: Color = Color::from_rgb(221, 225, 230);

pub const TEXT: Color = Color::from_rgb(20, 24, 28);
pub const SECONDARY: Color = Color::from_rgb(87, 95, 104);
pub const FAINT: Color = Color::from_rgb(134, 142, 151);

pub const ACCENT: Color = Color::from_rgb(11, 80, 208);
pub const ACCENT_HOVER: Color = Color::from_rgb(9, 69, 181);
pub const OK: Color = Color::from_rgb(23, 105, 58);
pub const WARN: Color = Color::from_rgb(131, 84, 0);
pub const ERROR: Color = Color::from_rgb(184, 29, 40);
pub const ERROR_HOVER: Color = Color::from_rgb(158, 24, 34);

pub const TITLE: f32 = 20.;
pub const BODY: f32 = 15.;
pub const SMALL: f32 = 13.;
pub const TINY: f32 = 11.;

pub const RADIUS: f32 = 6.;
pub const CONTROL_HEIGHT: f32 = 32.;
const SMOOTHING: f32 = 0.6;

#[must_use]
pub fn corners() -> CornerRadius {
    CornerRadius::new_all(RADIUS).with_smoothing(SMOOTHING)
}

#[must_use]
pub fn outline(color: Color) -> Border {
    Border::new()
        .fill(color)
        .width(1.)
        .alignment(BorderAlignment::Inner)
}

fn shadow(y: f32, blur: f32, alpha: u8) -> Shadow {
    Shadow::new()
        .y(y)
        .blur(blur)
        .color(Color::from_argb(alpha, 20, 24, 28))
}

#[must_use]
pub fn modal(card: Rect) -> Rect {
    card.background(SHEET)
        .corner_radius(corners())
        .border(outline(LINE))
        .shadow(shadow(8., 24., 31))
        .shadow(shadow(24., 60., 46))
}

#[must_use]
pub fn text(value: impl Into<String>, size: f32, color: Color) -> Rect {
    rect().font_size(size).color(color).child(value.into())
}

#[must_use]
pub fn caption(value: impl Into<String>) -> Rect {
    text(value, SMALL, SECONDARY).font_weight(FontWeight::MEDIUM)
}

#[must_use]
pub fn divider() -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(1.))
        .background(LINE)
}

#[must_use]
pub fn line(value: impl Into<String>, size: f32, color: Color) -> Label {
    label()
        .text(value.into())
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
        .width(Size::fill())
        .font_size(size)
        .color(color)
}

#[must_use]
pub fn build() -> Theme {
    let mut theme = light_theme();
    theme.colors = palette(theme.colors);
    set_buttons(&mut theme);
    set_controls(&mut theme);
    theme
}

fn palette(base: ColorsSheet) -> ColorsSheet {
    ColorsSheet {
        primary: ACCENT,
        secondary: SHEET,
        tertiary: ACCENT_HOVER,
        success: OK,
        warning: WARN,
        error: ERROR,
        background: SHEET,
        surface_primary: SELECTED,
        surface_secondary: SHEET,
        surface_tertiary: SHEET,
        surface_inverse: SECONDARY,
        surface_inverse_secondary: SECONDARY,
        surface_inverse_tertiary: TEXT,
        border: LINE,
        border_focus: ACCENT,
        border_disabled: LINE,
        text_primary: TEXT,
        text_secondary: SECONDARY,
        text_placeholder: SECONDARY,
        text_inverse: Color::WHITE,
        text_highlight: ACCENT,
        focus: SELECTED,
        active: SELECTED,
        disabled: CONTROL,
        shadow: Color::from_argb(26, 20, 24, 28),
        ..base
    }
}

fn set_buttons(theme: &mut Theme) {
    let layout = |padding: Gaps, width: Size| ButtonLayoutThemePreference {
        padding: Preference::Specific(padding),
        margin: Preference::Specific(Gaps::new_all(0.)),
        corner_radius: Preference::Specific(corners()),
        width: Preference::Specific(width),
        height: Preference::Specific(Size::px(CONTROL_HEIGHT)),
    };
    theme.set(
        "button_layout",
        layout(Gaps::new(0., 12., 0., 12.), Size::Inner),
    );
    theme.set(
        "compact_button_layout",
        layout(Gaps::new(0., 12., 0., 12.), Size::Inner),
    );
    theme.set(
        "expanded_button_layout",
        layout(Gaps::new(0., 12., 0., 12.), Size::fill()),
    );
    theme.set(
        "button",
        ButtonColorsThemePreference {
            background: Preference::Specific(CONTROL),
            hover_background: Preference::Specific(CONTROL_HOVER),
            border_fill: Preference::Specific(Color::TRANSPARENT),
            focus_border_fill: Preference::Specific(ACCENT),
            color: Preference::Specific(TEXT),
        },
    );
    theme.set(
        "flat_button",
        ButtonColorsThemePreference {
            background: Preference::Specific(Color::TRANSPARENT),
            hover_background: Preference::Specific(CONTROL),
            border_fill: Preference::Specific(Color::TRANSPARENT),
            focus_border_fill: Preference::Specific(ACCENT),
            color: Preference::Specific(SECONDARY),
        },
    );
}

fn set_controls(theme: &mut Theme) {
    for (name, margin) in [
        ("input_layout", Gaps::new(6., 12., 6., 12.)),
        ("compact_input_layout", Gaps::new(4., 8., 4., 8.)),
        ("expanded_input_layout", Gaps::new(10., 12., 10., 12.)),
    ] {
        theme.set(
            name,
            InputLayoutThemePreference {
                corner_radius: Preference::Specific(corners()),
                inner_margin: Preference::Specific(margin),
            },
        );
    }
    theme.set(
        "input",
        InputColorsThemePreference {
            background: Preference::Specific(SHEET),
            focus_background: Preference::Specific(SHEET),
            color: Preference::Specific(TEXT),
            placeholder_color: Preference::Specific(SECONDARY),
            border_fill: Preference::Specific(LINE),
            focus_border_fill: Preference::Specific(ACCENT),
        },
    );
    theme.set(
        "checkbox",
        CheckboxThemePreference {
            unselected_fill: Preference::Specific(SECONDARY),
            selected_fill: Preference::Specific(ACCENT),
            selected_icon_fill: Preference::Specific(Color::WHITE),
            border_fill: Preference::Specific(ACCENT),
        },
    );
    theme.set(
        "switch",
        SwitchColorsThemePreference {
            background: Preference::Specific(CONTROL_HOVER),
            thumb_background: Preference::Specific(SHEET),
            toggled_background: Preference::Specific(ACCENT),
            toggled_thumb_background: Preference::Specific(Color::WHITE),
            focus_border_fill: Preference::Specific(ACCENT),
        },
    );
    theme.set(
        "menu_item",
        MenuItemThemePreference {
            background: Preference::Specific(Color::TRANSPARENT),
            hover_background: Preference::Specific(HOVER),
            select_background: Preference::Specific(SELECTED),
            border_fill: Preference::Specific(Color::TRANSPARENT),
            select_border_fill: Preference::Specific(ACCENT),
            corner_radius: Preference::Specific(corners()),
            color: Preference::Specific(TEXT),
        },
    );
    theme.set(
        "menu_container",
        MenuContainerThemePreference {
            background: Preference::Specific(SHEET),
            padding: Preference::Specific(Gaps::new_all(4.)),
            shadow: Preference::Specific(Color::from_argb(31, 18, 22, 25)),
            border_fill: Preference::Specific(LINE),
            corner_radius: Preference::Specific(corners()),
        },
    );
    theme.set(
        "tooltip",
        TooltipThemePreference {
            background: Preference::Specific(TEXT),
            color: Preference::Specific(SHEET),
            border_fill: Preference::Specific(Color::TRANSPARENT),
            font_size: Preference::Specific(SMALL),
        },
    );
    theme.set(
        "scrollbar",
        ScrollBarThemePreference {
            background: Preference::Specific(FRAME),
            thumb_background: Preference::Specific(CONTROL_HOVER),
            hover_thumb_background: Preference::Specific(SECONDARY),
            active_thumb_background: Preference::Specific(SECONDARY),
            size: Preference::Specific(10.),
        },
    );
    theme.set(
        "progressbar",
        ProgressBarThemePreference {
            color: Preference::Specific(Color::TRANSPARENT),
            background: Preference::Specific(CONTROL),
            progress_background: Preference::Specific(ACCENT),
            height: Preference::Specific(8.),
        },
    );
    theme.set(
        "popup",
        PopupThemePreference {
            background: Preference::Specific(Color::TRANSPARENT),
            color: Preference::Specific(TEXT),
            width: Preference::Specific(Size::px(500.)),
            height: Preference::Specific(Size::auto()),
            padding: Preference::Specific(Gaps::new_all(0.)),
            spacing: Preference::Specific(0.),
        },
    );
}
