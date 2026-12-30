use super::styled_text;
use crate::theme::{self, Palette, TextRole};
use iced::widget::{button as widget_button, container};
use iced::{Border, Color, Element, Fill};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant { Filled, Tonal, Outlined, Text, Danger }

fn style(palette: Palette, variant: ButtonVariant) -> impl Fn(&iced::Theme, widget_button::Status) -> widget_button::Style {
    move |_, status| {
        let (background, text_color, border): (Option<Color>, Color, Border) = match variant {
            ButtonVariant::Filled => (Some(palette.primary), palette.on_primary, Border::default()),
            ButtonVariant::Tonal => (Some(palette.secondary_container), palette.on_secondary_container, Border::default()),
            ButtonVariant::Danger => (Some(palette.error), palette.on_error, Border::default()),
            ButtonVariant::Outlined => (None, palette.primary, Border { color: palette.outline, width: palette.metrics.border_width, radius: 999.0.into() }),
            ButtonVariant::Text => (None, palette.primary, Border::default()),
        };
        let layer = match status {
            widget_button::Status::Hovered => palette.states.hover,
            widget_button::Status::Pressed => palette.states.pressed,
            _ => 0.0,
        };
        let background = match background {
            Some(c) => Some(c),
            None if layer > 0.0 => Some(Color { a: layer, ..text_color }),
            None => None,
        };
        let disabled = matches!(status, widget_button::Status::Disabled);
        widget_button::Style {
            background: background.map(|c| if disabled { palette.disabled(c) } else { c }.into()),
            text_color: if disabled { palette.disabled(palette.on_surface) } else { text_color },
            border: Border { radius: (palette.metrics.action_height / 2.0).into(), ..border },
            ..Default::default()
        }
    }
}

pub fn button<'a, M: Clone + 'a>(label: impl Into<String>, variant: ButtonVariant, on_press: M) -> Element<'a, M> {
    button_maybe(label, variant, Some(on_press))
}

/// A button that renders disabled when `on_press` is `None`.
pub fn button_maybe<'a, M: Clone + 'a>(label: impl Into<String>, variant: ButtonVariant, on_press: Option<M>) -> Element<'a, M> {
    let palette = theme::active();
    let color = match variant {
        ButtonVariant::Filled => palette.on_primary,
        ButtonVariant::Tonal => palette.on_secondary_container,
        ButtonVariant::Danger => palette.on_error,
        _ => palette.primary,
    };
    widget_button(
        container(styled_text(label, palette.role(TextRole::LabelLarge), color)).padding([0.0, palette.space.lg]).center_y(Fill),
    )
    .height(palette.metrics.action_height)
    .padding(0)
    .style(style(palette, variant))
    .on_press_maybe(on_press)
    .into()
}
