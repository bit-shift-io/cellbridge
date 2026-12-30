use super::{icon, styled_text};
use crate::icons;
use crate::theme::{self, TextRole};
use iced::widget::{button, column, container, row, text_input};
use iced::{Element, Fill};

fn input<'a, M: Clone + 'a>(value: &'a str, secure: bool, on_input: impl Fn(String) -> M + 'a) -> text_input::TextInput<'a, M> {
    let palette = theme::active();
    let role = palette.role(TextRole::BodyLarge);
    text_input("", value).on_input(on_input).secure(secure).size(role.size).font(role.font)
        .padding([palette.space.sm, 0.0]).style(palette.text_input())
}

fn field<'a, M: Clone + 'a>(label: &str, body: Element<'a, M>) -> Element<'a, M> {
    let palette = theme::active();
    column![
        styled_text(label.to_string(), palette.role(TextRole::LabelMedium), palette.on_surface_variant),
        body,
        container("").width(Fill).height(palette.metrics.border_width).style(move |_| container::Style { background: Some(palette.outline.into()), ..Default::default() }),
    ].spacing(palette.space.xs).into()
}

/// A labelled field with an underline.
pub fn text_field<'a, M: Clone + 'a>(label: &str, value: &'a str, on_input: impl Fn(String) -> M + 'a) -> Element<'a, M> {
    field(label, input(value, false, on_input).into())
}

/// A masked field with an eye button; `on_toggle` flips `revealed`.
pub fn password_field<'a, M: Clone + 'a>(label: &str, value: &'a str, revealed: bool, on_toggle: M, on_input: impl Fn(String) -> M + 'a) -> Element<'a, M> {
    let palette = theme::active();
    let glyph = if revealed { icons::VISIBILITY_OFF } else { icons::VISIBILITY };
    let eye = button(icon(glyph, palette.metrics.icon_size, palette.on_surface_variant)).padding(palette.space.xs)
        .style(|_, _| button::Style::default()).on_press(on_toggle);
    field(label, row![input(value, !revealed, on_input).width(Fill), eye].align_y(iced::Alignment::Center).into())
}
