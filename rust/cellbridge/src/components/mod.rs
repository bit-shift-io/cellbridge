//! CellBridge's own component kit, adapted from pige's. Builders are generic
//! over the message type so screens own only layout and state.

mod buttons;
mod cards;
mod chrome;
mod dialog;
mod fields;
mod forms;
pub mod reorder_list;
mod spinner;

pub use buttons::{ButtonVariant, button, button_maybe, icon_button, icon_button_maybe, icon_label_button};
pub use cards::{action_card, badge, card, choice_card, empty_state, row_card, section_header, stat_row};
pub use chrome::{app_bar, toast};
pub use dialog::{dialog, modal};
pub use fields::{password_field, text_field};
pub use reorder_list::{Entry, Metrics, ReorderList};
pub use forms::{footer_row, notice, section_card, setting, supporting_text, title_text};
pub use spinner::spinner;

use crate::theme::Typography;
use iced::widget::text;
use iced::{Color, Element};

/// Text in a role's size, line height and font.
pub fn styled_text<'a, M: 'a>(content: impl Into<String>, role: Typography, color: Color) -> Element<'a, M> {
    text(content.into()).size(role.size).line_height(role.line_height()).font(role.font).color(color).into()
}

/// A Material icon glyph.
pub fn icon<'a, M: 'a>(glyph: char, size: f32, color: Color) -> Element<'a, M> {
    text(glyph.to_string()).font(crate::icons::FONT).size(size).color(color).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone)]
    #[allow(dead_code)]
    enum M { Tap, Input(String) }

    const LONG: &str = "a very long label that keeps going well past any reasonable width for a phone screen";

    #[test]
    fn every_builder_constructs_for_empty_and_long_text() {
        for text in ["", LONG] {
            for variant in [ButtonVariant::Filled, ButtonVariant::Tonal, ButtonVariant::Outlined, ButtonVariant::Text, ButtonVariant::Danger] {
                let _: Element<M> = button(text, variant, M::Tap);
                let _: Element<M> = button_maybe(text, variant, None);
            }
            let _: Element<M> = text_field(text, text, M::Input);
            let _: Element<M> = password_field(text, text, true, M::Tap, M::Input);
            let _: Element<M> = password_field(text, text, false, M::Tap, M::Input);
            let _: Element<M> = section_card(text, spinner());
            let _: Element<M> = setting(button(text, ButtonVariant::Text, M::Tap), text);
            let _: Element<M> = footer_row(vec![button(text, ButtonVariant::Text, M::Tap)], vec![]);
            let _: Element<M> = app_bar(text, Some(M::Tap), vec![button("x", ButtonVariant::Text, M::Tap)]);
            let _: Element<M> = app_bar(text, None, vec![]);
            let _: Element<M> = toast(text);
            let _: Element<M> = notice(text, true);
            let _: Element<M> = supporting_text(text);
            let _: Element<M> = title_text(text);
            let _: Element<M> = dialog(text, supporting_text(text), vec![button("OK", ButtonVariant::Text, M::Tap)]);
        }
    }
}
