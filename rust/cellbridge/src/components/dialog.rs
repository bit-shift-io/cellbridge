use super::styled_text;
use crate::theme::{self, TextRole};
use iced::widget::{column, container, row, space};
use iced::{Element, Length};

/// A modal card: title, body and a row of actions.
pub fn dialog<'a, M: 'a>(title: &str, body: impl Into<Element<'a, M>>, actions: Vec<Element<'a, M>>) -> Element<'a, M> {
    let palette = theme::active();
    let content = column![
        styled_text(title.to_string(), palette.role(TextRole::HeadlineSmall), palette.on_surface),
        body.into(),
        row![space::horizontal()].extend(actions).spacing(palette.space.sm),
    ].spacing(palette.space.lg);
    container(content).padding(palette.metrics.dialog_padding).width(Length::Fixed(palette.metrics.dialog_width)).max_width(f32::MAX)
        .style(move |_| container::Style { background: Some(palette.surface_container_high.into()), border: iced::border::rounded(palette.radius.xl), ..Default::default() }).into()
}
