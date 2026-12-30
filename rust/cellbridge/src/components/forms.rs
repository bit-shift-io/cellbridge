use super::styled_text;
use crate::theme::{self, TextRole};
use iced::widget::{column, container, row, space};
use iced::{Element, Fill};

/// A raised card with a title and content.
pub fn section_card<'a, M: 'a>(title: &str, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let palette = theme::active();
    let body = column![styled_text(title.to_string(), palette.role(TextRole::TitleSmall), palette.primary), content.into()].spacing(palette.space.md);
    container(body).padding(palette.space.lg).width(Fill).style(move |_| container::Style {
        background: Some(palette.surface_container.into()),
        border: iced::border::rounded(palette.radius.lg),
        ..Default::default()
    }).into()
}

/// A control with its help line beneath it.
pub fn setting<'a, M: 'a>(control: impl Into<Element<'a, M>>, help: impl Into<String>) -> Element<'a, M> {
    let palette = theme::active();
    column![control.into(), supporting_text(help)].spacing(palette.space.xs).width(Fill).into()
}

/// The bottom bar of a form: secondary actions at the start, primary ones at the end.
pub fn footer_row<'a, M: 'a>(start: Vec<Element<'a, M>>, end: Vec<Element<'a, M>>) -> Element<'a, M> {
    let palette = theme::active();
    row![].extend(start).push(space::horizontal()).extend(end).spacing(palette.space.sm).align_y(iced::Alignment::Center).into()
}

/// The small explanatory line under a control or group.
pub fn supporting_text<'a, M: 'a>(text: impl Into<String>) -> Element<'a, M> {
    let palette = theme::active();
    styled_text(text, palette.role(TextRole::BodyMedium), palette.on_surface_variant)
}

pub fn title_text<'a, M: 'a>(text: impl Into<String>) -> Element<'a, M> {
    let palette = theme::active();
    styled_text(text, palette.role(TextRole::HeadlineSmall), palette.on_surface)
}

/// A notice on the error container; `error` picks the destructive colours.
pub fn notice<'a, M: 'a>(text: impl Into<String>, error: bool) -> Element<'a, M> {
    let palette = theme::active();
    let (bg, fg) = if error { (palette.error_container, palette.on_error_container) } else { (palette.secondary_container, palette.on_secondary_container) };
    container(styled_text(text, palette.role(TextRole::BodyMedium), fg)).padding(palette.space.md).width(Fill)
        .style(move |_| container::Style { background: Some(bg.into()), border: iced::border::rounded(palette.radius.md), ..Default::default() }).into()
}

