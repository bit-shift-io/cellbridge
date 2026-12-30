pub mod advanced;
pub mod diagnostics;
pub mod home;
pub mod home_wifi;
pub mod phones;
pub mod router_setup;
pub mod settings;

use crate::app::App;
use crate::components::{ButtonVariant, app_bar, button, styled_text, toast};
use crate::message::Message;
use crate::theme::{self, TextRole};
use iced::widget::{column, container, row, scrollable};
use iced::{Element, Fill};

/// A screen: title bar, scrolling body, optional footer, and the toast.
pub fn page<'a>(app: &'a App, title: &str, back: bool, body: Element<'a, Message>, footer: Option<Element<'a, Message>>) -> Element<'a, Message> {
    page_with(app, title, back, Vec::new(), body, footer)
}

pub fn page_with<'a>(app: &'a App, title: &str, back: bool, actions: Vec<Element<'a, Message>>, body: Element<'a, Message>, footer: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let palette = theme::active();
    let scroll = scrollable(container(body).padding(palette.space.lg).width(Fill))
        .style(palette.scrollable()).height(Fill).width(Fill);
    let mut page = column![app_bar(title, back.then_some(Message::Back), actions), scroll];
    if let Some(footer) = footer {
        page = page.push(container(footer).padding(palette.space.lg).width(Fill));
    }
    if let Some(t) = &app.toast {
        let mut line = row![toast(&t.text)].spacing(palette.space.sm).align_y(iced::Alignment::Center);
        if let Some((label, message)) = &t.action {
            line = line.push(button(label.clone(), ButtonVariant::Text, message.clone()));
        }
        page = page.push(container(line).padding(palette.space.md).center_x(Fill));
    }
    container(page).padding(app.insets).width(Fill).height(Fill).into()
}

pub fn muted<'a>(text: impl Into<String>) -> Element<'a, Message> {
    let palette = theme::active();
    styled_text(text, palette.role(TextRole::BodyMedium), palette.on_surface_variant)
}

pub fn gap<'a>(height: f32) -> Element<'a, Message> { iced::widget::space::vertical().height(height).into() }
