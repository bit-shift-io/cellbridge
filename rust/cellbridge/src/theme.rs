//! Shared Material 3 tokens: colours, spacing, radii, metrics and typography.
//!
//! Every colour, radius, spacing value and text style the UI draws comes from
//! [`Palette`]. Components read the active palette through [`active`] and never
//! branch on light/dark or invent their own tokens.
//!
//! Adapted from pige's and qlaunch's `theme.rs` (bitshift, MIT).

use std::cell::Cell;

use iced::font::Weight;
use iced::widget::{scrollable, text_input};
use iced::{Color, Font};

/// The palette every component draws with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Whether this is the dark scheme.
    pub dark: bool,
    /// The window/page colour behind panes.
    pub background: Color,
    /// The default pane colour.
    pub surface: Color,
    /// The lowest elevated container (navigation, list background).
    pub surface_container: Color,
    /// A raised container (search fields, bars).
    pub surface_container_high: Color,
    /// The most elevated container (hovered cards).
    pub surface_container_highest: Color,
    /// Primary text and icons.
    pub on_surface: Color,
    /// Secondary text and icons.
    pub on_surface_variant: Color,
    /// Strong outlines and icons.
    pub outline: Color,
    /// Hairlines and dividers.
    pub outline_variant: Color,
    /// Accent colour.
    pub primary: Color,
    /// Text and icons on `primary`.
    pub on_primary: Color,
    /// A soft accent container.
    pub primary_container: Color,
    /// Text and icons on `primary_container`.
    pub on_primary_container: Color,
    /// Selected rows and tonal surfaces.
    pub secondary_container: Color,
    /// Text and icons on `secondary_container`.
    pub on_secondary_container: Color,
    /// Destructive accent.
    pub error: Color,
    /// Text and icons on `error`.
    pub on_error: Color,
    /// A soft destructive container.
    pub error_container: Color,
    /// Text and icons on `error_container`.
    pub on_error_container: Color,
    /// Material's inverse surface. Retained as part of the scheme but no longer
    /// used by the message channel, which is now the shared toast.
    pub inverse_surface: Color,
    /// Text on [`Self::inverse_surface`].
    pub on_inverse_surface: Color,
    /// Dark text for a light filled surface (avatars, badges).
    pub on_light: Color,
    /// Light text for a dark filled surface (avatars, badges).
    pub on_dark: Color,
    /// The modal scrim.
    pub scrim: Color,
    /// The elevation shadow colour.
    pub shadow: Color,
    /// The spacing scale.
    pub space: Space,
    /// The corner-radius scale.
    pub radius: Radii,
    /// Interaction state-layer opacities.
    pub states: States,
    /// Fixed component metrics.
    pub metrics: Metrics,
    /// The font used for all chrome text.
    pub font: Font,
}

/// The spacing scale, in logical points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
    pub xxs: f32,
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub xxl: f32,
}

/// Interaction state-layer opacities.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct States {
    pub hover: f32,
    pub pressed: f32,
    pub disabled: f32,
    pub selection: f32,
    pub track: f32,
}

/// The corner-radius scale, in logical points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Radii {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub full: f32,
}

/// Fixed geometry shared by the components.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub app_bar_height: f32,
    pub field_height: f32,
    pub action_height: f32,
    pub touch_target: f32,
    pub icon_size: f32,
    pub small_icon_size: f32,
    pub toast_max_width: f32,
    pub toast_radius: f32,
    pub toast_margin: f32,
    pub empty_icon_size: f32,
    pub border_width: f32,
    pub focus_width: f32,
    pub scrollbar_width: f32,
    pub dialog_width: f32,
    pub dialog_padding: f32,
    pub dialog_shadow_blur: f32,
    pub dialog_shadow_y: f32,
}

/// The Material 3 text styles the UI draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRole {
    HeadlineSmall,
    TitleLarge,
    TitleMedium,
    TitleSmall,
    BodyLarge,
    BodyMedium,
    BodySmall,
    LabelLarge,
    LabelMedium,
    LabelSmall,
}

/// One resolved text style: size, line height and the font to shape it with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typography {
    pub size: f32,
    pub line_height: f32,
    pub font: Font,
}

impl Typography {
    /// The same size in a monospace face, for script output.
    pub fn mono(self) -> Self { Self { font: Font::MONOSPACE, ..self } }


    pub fn line_height(&self) -> iced::widget::text::LineHeight {
        iced::widget::text::LineHeight::Absolute(iced::Pixels(self.line_height))
    }
}

impl Palette {
    /// Resolve a Material 3 text role against this palette's font.
    pub fn role(&self, role: TextRole) -> Typography {
        let (size, line_height, weight) = match role {
            TextRole::HeadlineSmall => (24.0, 32.0, Weight::Normal),
            TextRole::TitleLarge => (22.0, 28.0, Weight::Normal),
            TextRole::TitleMedium => (16.0, 24.0, Weight::Medium),
            TextRole::TitleSmall => (14.0, 20.0, Weight::Medium),
            TextRole::BodyLarge => (16.0, 24.0, Weight::Normal),
            TextRole::BodyMedium => (14.0, 20.0, Weight::Normal),
            TextRole::BodySmall => (12.0, 16.0, Weight::Normal),
            TextRole::LabelLarge => (14.0, 20.0, Weight::Medium),
            TextRole::LabelMedium => (12.0, 16.0, Weight::Medium),
            TextRole::LabelSmall => (11.0, 16.0, Weight::Medium),
        };
        Typography {
            size,
            line_height,
            font: Font {
                weight,
                ..self.font
            },
        }
    }

    /// A readable text colour for the given background, using the palette's
    /// own light/dark text tokens.
    pub fn on_color(&self, background: Color) -> Color {
        let luminance = 0.299 * background.r + 0.587 * background.g + 0.114 * background.b;
        if luminance > 0.55 {
            Color::from_rgb8(0x1d, 0x1b, 0x20)
        } else {
            Color::from_rgb8(0xff, 0xff, 0xff)
        }
    }

    /// Apply the disabled state opacity to a colour.
    pub fn disabled(&self, color: Color) -> Color {
        Color {
            a: self.states.disabled,
            ..color
        }
    }

    /// The underline text-input style used by form and search fields.
    pub fn text_input(
        &self,
    ) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style + 'static {
        let palette = *self;
        move |_, _| text_input::Style {
            background: Color::TRANSPARENT.into(),
            border: iced::Border::default(),
            icon: palette.on_surface_variant,
            placeholder: palette.on_surface_variant,
            value: palette.on_surface,
            selection: Color {
                a: palette.states.selection,
                ..palette.primary
            },
        }
    }

    /// A scrollbar that stays out of the way until the user scrolls.
    pub fn scrollable(
        &self,
    ) -> impl Fn(&iced::Theme, scrollable::Status) -> scrollable::Style + 'static {
        let palette = *self;
        move |theme, status| {
            use iced::widget::scrollable::{Rail, Scroller};
            let mut style = scrollable::default(theme, status);
            let rail = Rail {
                background: None,
                border: iced::border::rounded(palette.metrics.scrollbar_width / 2.0),
                scroller: Scroller {
                    background: Color {
                        a: 0.55,
                        ..palette.on_surface
                    }
                    .into(),
                    border: iced::border::rounded(palette.metrics.scrollbar_width / 2.0),
                },
            };
            style.vertical_rail = rail;
            style.horizontal_rail = rail;
            style
        }
    }
}

/// The two complete Material 3 schemes.
const LIGHT: Palette = Palette {
    dark: false,
    background: Color::from_rgb8(0xf7, 0xf2, 0xfa),
    surface: Color::from_rgb8(0xfe, 0xf7, 0xff),
    surface_container: Color::from_rgb8(0xf3, 0xed, 0xf7),
    surface_container_high: Color::from_rgb8(0xec, 0xe6, 0xf0),
    surface_container_highest: Color::from_rgb8(0xe6, 0xe0, 0xe9),
    on_surface: Color::from_rgb8(0x1d, 0x1b, 0x20),
    on_surface_variant: Color::from_rgb8(0x49, 0x45, 0x4f),
    outline: Color::from_rgb8(0x79, 0x74, 0x7e),
    outline_variant: Color::from_rgb8(0xca, 0xc4, 0xd0),
    primary: Color::from_rgb8(0x67, 0x50, 0xa4),
    on_primary: Color::from_rgb8(0xff, 0xff, 0xff),
    primary_container: Color::from_rgb8(0xea, 0xdd, 0xff),
    on_primary_container: Color::from_rgb8(0x21, 0x00, 0x5d),
    secondary_container: Color::from_rgb8(0xe8, 0xde, 0xf8),
    on_secondary_container: Color::from_rgb8(0x1d, 0x19, 0x2b),
    error: Color::from_rgb8(0xb3, 0x26, 0x1e),
    on_error: Color::from_rgb8(0xff, 0xff, 0xff),
    error_container: Color::from_rgb8(0xf9, 0xde, 0xdc),
    on_error_container: Color::from_rgb8(0x41, 0x0e, 0x0b),
    inverse_surface: Color::from_rgb8(0x32, 0x2f, 0x35),
    on_inverse_surface: Color::from_rgb8(0xf5, 0xef, 0xf7),
    on_light: Color::from_rgb8(0x1d, 0x1b, 0x20),
    on_dark: Color::from_rgb8(0xff, 0xff, 0xff),
    scrim: Color::from_rgba(0.0, 0.0, 0.0, 0.32),
    shadow: Color::from_rgba(0.0, 0.0, 0.0, 0.16),
    space: Space {
        xxs: 2.0,
        xs: 4.0,
        sm: 8.0,
        md: 12.0,
        lg: 16.0,
        xl: 24.0,
        xxl: 32.0,
    },
    radius: Radii {
        xs: 4.0,
        sm: 8.0,
        md: 12.0,
        lg: 16.0,
        xl: 28.0,
        full: 999.0,
    },
    states: STATES,
    metrics: METRICS,
    font: iced_android::DEFAULT_FONT,
};

const DARK: Palette = Palette {
    dark: true,
    background: Color::from_rgb8(0x14, 0x12, 0x18),
    surface: Color::from_rgb8(0x1d, 0x1b, 0x20),
    surface_container: Color::from_rgb8(0x21, 0x1f, 0x26),
    surface_container_high: Color::from_rgb8(0x2b, 0x29, 0x30),
    surface_container_highest: Color::from_rgb8(0x36, 0x34, 0x3b),
    on_surface: Color::from_rgb8(0xe6, 0xe0, 0xe9),
    on_surface_variant: Color::from_rgb8(0xca, 0xc4, 0xd0),
    outline: Color::from_rgb8(0x93, 0x8f, 0x99),
    outline_variant: Color::from_rgb8(0x49, 0x45, 0x4f),
    primary: Color::from_rgb8(0xd0, 0xbc, 0xff),
    on_primary: Color::from_rgb8(0x38, 0x1e, 0x72),
    primary_container: Color::from_rgb8(0x4f, 0x37, 0x8b),
    on_primary_container: Color::from_rgb8(0xea, 0xdd, 0xff),
    secondary_container: Color::from_rgb8(0x4a, 0x44, 0x58),
    on_secondary_container: Color::from_rgb8(0xe8, 0xde, 0xf8),
    error: Color::from_rgb8(0xf2, 0xb8, 0xb5),
    on_error: Color::from_rgb8(0x60, 0x14, 0x10),
    error_container: Color::from_rgb8(0x8c, 0x1d, 0x18),
    on_error_container: Color::from_rgb8(0xf9, 0xde, 0xdc),
    inverse_surface: Color::from_rgb8(0xe6, 0xe0, 0xe9),
    on_inverse_surface: Color::from_rgb8(0x32, 0x2f, 0x35),
    on_light: Color::from_rgb8(0x1d, 0x1b, 0x20),
    on_dark: Color::from_rgb8(0xff, 0xff, 0xff),
    scrim: Color::from_rgba(0.0, 0.0, 0.0, 0.54),
    shadow: Color::from_rgba(0.0, 0.0, 0.0, 0.30),
    space: Space {
        xxs: 2.0,
        xs: 4.0,
        sm: 8.0,
        md: 12.0,
        lg: 16.0,
        xl: 24.0,
        xxl: 32.0,
    },
    radius: Radii {
        xs: 4.0,
        sm: 8.0,
        md: 12.0,
        lg: 16.0,
        xl: 28.0,
        full: 999.0,
    },
    states: STATES,
    metrics: METRICS,
    font: iced_android::DEFAULT_FONT,
};

const STATES: States = States {
    hover: 0.08,
    pressed: 0.12,
    disabled: 0.38,
    selection: 0.35,
    track: 0.35,
};

const METRICS: Metrics = Metrics {
    app_bar_height: 64.0,
    field_height: 56.0,
    action_height: 40.0,
    touch_target: 48.0,
    icon_size: 24.0,
    small_icon_size: 16.0,
    toast_max_width: 480.0,
    toast_radius: 8.0,
    toast_margin: 16.0,
    empty_icon_size: 48.0,
    border_width: 1.0,
    focus_width: 2.0,
    scrollbar_width: 6.0,
    dialog_width: 480.0,
    dialog_padding: 24.0,
    dialog_shadow_blur: 16.0,
    dialog_shadow_y: 6.0,
};

/// Resolves either complete Material 3 scheme.
pub const fn palette(dark: bool) -> Palette {
    if dark { DARK } else { LIGHT }
}

thread_local! {
    /// The palette components draw with. The shell sets it once at the start of
    /// each view; tests and standalone builders get the dark default.
    static ACTIVE: Cell<Palette> = const { Cell::new(palette(true)) };
    /// Whether scrollbars are currently shown. The shell sets it once per view
    /// from the recent-scroll flag; idle content stays clean.
    static SCROLLBARS: Cell<bool> = const { Cell::new(false) };
}

/// The palette components currently draw with.
pub fn active() -> Palette {
    ACTIVE.with(Cell::get)
}

/// Swaps the active palette. The shell calls this once per view; no widget is
/// reimplemented for light or dark.
pub fn set_active(palette: Palette) {
    ACTIVE.with(|active| active.set(palette));
}

/// Whether scrollbars should be drawn this frame.
pub fn scrollbars_visible() -> bool {
    SCROLLBARS.with(Cell::get)
}

/// Sets the scrollbar visibility for the frame being built.
pub fn set_scrollbars_visible(visible: bool) {
    SCROLLBARS.with(|active| active.set(visible));
}

/// The vertical scrollbar config for a [`scrollable`]: a slim pill while the
/// user is scrolling, and a zero-width bar (which draws nothing) when idle.
/// Shared so every scroller in the app matches.
pub fn vertical_scrollbar(visible: bool) -> iced::widget::scrollable::Direction {
    use iced::widget::scrollable::{Direction, Scrollbar};
    let width = active().metrics.scrollbar_width;
    Direction::Vertical(if visible {
        Scrollbar::new()
            .width(width)
            .scroller_width(width)
            .margin(2.0)
    } else {
        Scrollbar::hidden()
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color) -> f32 {
        let f = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn text_is_readable_on_its_surfaces_in_both_schemes() {
        for dark in [false, true] {
            let p = palette(dark);
            assert!(contrast(p.on_surface, p.surface) >= 7.0, "body text, dark={dark}");
            assert!(contrast(p.on_surface_variant, p.surface) >= 4.5, "secondary text, dark={dark}");
            assert!(contrast(p.on_primary, p.primary) >= 4.5, "filled button, dark={dark}");
            assert!(contrast(p.on_error_container, p.error_container) >= 4.5, "error card, dark={dark}");
            assert!(contrast(p.on_secondary_container, p.secondary_container) >= 4.5, "tonal, dark={dark}");
        }
    }

    #[test]
    fn the_active_palette_can_be_swapped() {
        set_active(palette(false));
        assert!(!active().dark);
        set_active(palette(true));
        assert!(active().dark);
    }
}
