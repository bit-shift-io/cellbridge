use super::{icon, styled_text};
use crate::icons;
use crate::theme::{self, TextRole};
use iced::widget::{button, container, row, space};
use iced::{Element, Fill};

/// A title bar with an optional back button and actions at the end.
pub fn app_bar<'a, M: Clone + 'a>(title: &str, back: Option<M>, actions: Vec<Element<'a, M>>) -> Element<'a, M> {
    let palette = theme::active();
    let mut bar = row![].align_y(iced::Alignment::Center).spacing(palette.space.sm);
    if let Some(back) = back {
        bar = bar.push(button(icon(icons::ARROW_BACK, palette.metrics.icon_size, palette.on_surface)).padding(palette.space.sm)
            .style(|_, _| button::Style::default()).on_press(back));
    }
    bar = bar.push(styled_text(title.to_string(), palette.role(TextRole::TitleLarge), palette.on_surface));
    bar = bar.push(space::horizontal()).extend(actions);
    container(bar).height(palette.metrics.app_bar_height).width(Fill).padding([0.0, palette.space.sm]).center_y(palette.metrics.app_bar_height).into()
}

/// A short message pill.
pub fn toast<'a, M: 'a>(text: &str) -> Element<'a, M> {
    let palette = theme::active();
    container(styled_text(text.to_string(), palette.role(TextRole::BodyMedium), palette.on_inverse_surface))
        .padding([palette.space.sm, palette.space.lg]).max_width(palette.metrics.toast_max_width)
        .style(move |_| container::Style { background: Some(palette.inverse_surface.into()), border: iced::border::rounded(palette.metrics.toast_radius), ..Default::default() }).into()
}
