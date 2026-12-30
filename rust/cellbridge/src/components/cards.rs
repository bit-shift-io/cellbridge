//! The surfaces screens are built from: cards, tappable rows with an icon and a
//! description, section headings, stat rows, choice cards and empty states.
//! Screens own layout and state; how these look lives here, once.

use super::{icon, styled_text};
use crate::icons;
use crate::theme::{self, Palette, TextRole};
use iced::widget::{button, column, container, row, space};
use iced::{Border, Element, Fill};

const BADGE: f32 = 44.0;

fn surface(palette: Palette) -> container::Style {
    container::Style { background: Some(palette.surface_container.into()), border: iced::border::rounded(palette.radius.lg), ..Default::default() }
}

/// A raised surface for a group of content.
pub fn card<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let palette = theme::active();
    container(content).padding(palette.space.lg).width(Fill).style(move |_| surface(palette)).into()
}

/// A card whose height is fixed, for rows that sit in a reorderable list.
pub fn row_card<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let palette = theme::active();
    container(content).padding([0.0, palette.space.md]).width(Fill).height(Fill).center_y(Fill)
        .style(move |_| container::Style { border: iced::border::rounded(palette.radius.md), ..surface(palette) }).into()
}

/// A heading above a group of cards.
pub fn section_header<'a, M: 'a>(title: &str) -> Element<'a, M> {
    let palette = theme::active();
    container(styled_text(title.to_string(), palette.role(TextRole::TitleSmall), palette.primary)).padding([0.0, palette.space.xs]).into()
}

/// A glyph on a round tonal badge: what a row is about, at a glance.
pub fn badge<'a, M: 'a>(glyph: char) -> Element<'a, M> {
    let palette = theme::active();
    container(icon(glyph, palette.metrics.icon_size, palette.on_secondary_container)).center(BADGE)
        .style(move |_| container::Style { background: Some(palette.secondary_container.into()), border: iced::border::rounded(BADGE / 2.0), ..Default::default() }).into()
}

fn tappable(palette: Palette, selected: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match status {
            button::Status::Disabled => palette.surface_container,
            button::Status::Hovered | button::Status::Pressed => palette.surface_container_high,
            _ if selected => palette.secondary_container,
            _ => palette.surface_container,
        };
        button::Style {
            background: Some(background.into()),
            text_color: palette.on_surface,
            border: Border { radius: palette.radius.lg.into(), color: palette.primary, width: if selected { palette.metrics.border_width * 2.0 } else { 0.0 } },
            ..Default::default()
        }
    }
}

fn labels<'a, M: 'a>(title: &str, subtitle: String, enabled: bool) -> Element<'a, M> {
    let palette = theme::active();
    let (title_color, subtitle_color) = if enabled { (palette.on_surface, palette.on_surface_variant) } else { (palette.disabled(palette.on_surface), palette.disabled(palette.on_surface_variant)) };
    let mut labels = column![styled_text(title.to_string(), palette.role(TextRole::TitleMedium), title_color)].spacing(palette.space.xxs).width(Fill);
    if !subtitle.is_empty() { labels = labels.push(styled_text(subtitle, palette.role(TextRole::BodyMedium), subtitle_color)); }
    labels.into()
}

/// A tappable card: icon badge, title, a line saying what it does, and a chevron.
pub fn action_card<'a, M: Clone + 'a>(glyph: char, title: &str, subtitle: impl Into<String>, on_press: Option<M>) -> Element<'a, M> {
    let palette = theme::active();
    let enabled = on_press.is_some();
    let content = row![badge(glyph), labels(title, subtitle.into(), enabled), icon(icons::CHEVRON_RIGHT, palette.metrics.icon_size, palette.on_surface_variant)]
        .spacing(palette.space.md).align_y(iced::Alignment::Center).width(Fill);
    button(content).width(Fill).padding(palette.space.lg).style(tappable(palette, false)).on_press_maybe(on_press).into()
}

/// One of several exclusive choices: a radio mark, a title and what choosing it does.
pub fn choice_card<'a, M: Clone + 'a>(selected: bool, title: &str, subtitle: impl Into<String>, on_press: Option<M>) -> Element<'a, M> {
    let palette = theme::active();
    let mark = if selected { icons::RADIO_CHECKED } else { icons::RADIO_UNCHECKED };
    let color = if selected { palette.primary } else { palette.on_surface_variant };
    let content = row![icon(mark, palette.metrics.icon_size, color), labels(title, subtitle.into(), on_press.is_some())]
        .spacing(palette.space.md).align_y(iced::Alignment::Center).width(Fill);
    button(content).width(Fill).padding(palette.space.lg).style(tappable(palette, selected)).on_press_maybe(on_press).into()
}

/// A figure with its label and an icon, for a card of readings.
pub fn stat_row<'a, M: 'a>(glyph: char, label: &str, value: impl Into<String>) -> Element<'a, M> {
    let palette = theme::active();
    row![
        icon(glyph, palette.metrics.icon_size, palette.on_surface_variant),
        styled_text(label.to_string(), palette.role(TextRole::BodyLarge), palette.on_surface),
        space::horizontal(),
        styled_text(value.into(), palette.role(TextRole::TitleMedium), palette.on_surface),
    ].spacing(palette.space.md).align_y(iced::Alignment::Center).padding([palette.space.xs, 0.0]).into()
}

/// A centred icon, headline and explanation with its actions beneath.
pub fn empty_state<'a, M: 'a>(glyph: char, title: &str, body: &str, actions: Vec<Element<'a, M>>) -> Element<'a, M> {
    let palette = theme::active();
    let centered = |e: Element<'a, M>| container(e).center_x(Fill);
    let mut content = column![
        centered(icon(glyph, 64.0, palette.primary)),
        centered(styled_text(title.to_string(), palette.role(TextRole::HeadlineSmall), palette.on_surface)),
        centered(styled_text(body.to_string(), palette.role(TextRole::BodyMedium), palette.on_surface_variant)),
    ].spacing(palette.space.md).padding([palette.space.xxl, 0.0]);
    for action in actions { content = content.push(centered(action)); }
    content.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct Tap;

    #[test]
    fn every_card_builds_enabled_disabled_and_with_empty_or_long_text() {
        let long = "a long description that keeps going well past the width of a phone screen, to be sure it wraps";
        for text in ["", "x", long] {
            let _: Element<Tap> = card(styled_text(text, theme::active().role(TextRole::BodyLarge), theme::active().on_surface));
            let _: Element<Tap> = row_card(styled_text(text, theme::active().role(TextRole::BodyLarge), theme::active().on_surface));
            let _: Element<Tap> = section_header(text);
            for press in [Some(Tap), None] {
                let _: Element<Tap> = action_card(icons::ROUTER, text, text, press.clone());
                let _: Element<Tap> = choice_card(true, text, text, press.clone());
                let _: Element<Tap> = choice_card(false, text, text, press);
            }
            let _: Element<Tap> = stat_row(icons::ROUTER, text, text);
            let _: Element<Tap> = empty_state(icons::ROUTER, text, text, vec![]);
        }
    }
}
