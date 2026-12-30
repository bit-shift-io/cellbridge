use super::page;
use crate::app::App;
use crate::components::{icon, styled_text};
use crate::icons;
use crate::message::Message;
use crate::theme::{self, TextRole};
use iced::widget::{button, column, container, row, space};
use iced::{Element, Fill};

impl App {
    pub fn view_settings(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let item = |glyph: char, title: &str, subtitle: String, message: Message| -> Element<'_, Message> {
            button(row![
                icon(glyph, palette.metrics.icon_size, palette.on_surface_variant),
                column![
                    styled_text(title.to_string(), palette.role(TextRole::BodyLarge), palette.on_surface),
                    styled_text(subtitle, palette.role(TextRole::BodyMedium), palette.on_surface_variant),
                ].spacing(palette.space.xxs),
                space::horizontal(),
                icon(icons::CHEVRON_RIGHT, palette.metrics.icon_size, palette.on_surface_variant),
            ].spacing(palette.space.lg).align_y(iced::Alignment::Center))
            .width(Fill).padding(palette.space.lg).style(move |_, status| iced::widget::button::Style {
                background: matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed)
                    .then(|| palette.surface_container.into()),
                text_color: palette.on_surface, ..Default::default()
            }).on_press(message).into()
        };
        let mut list = column![
            item(icons::ROUTER, "Router", self.settings_summary.clone(), Message::StartRouterSetup),
            item(icons::ROUTER, "Phones on this router", "See, rename and reorder phones; repair a slot".into(), Message::OpenPhones),
            item(icons::WIFI, "Home Wi-Fi", "Which networks count as home".into(), Message::OpenHomeWifi),
            item(icons::TUNE, "Advanced", "Keys, endpoint, pasted setup, connection test".into(), Message::OpenAdvanced),
        ];
        if self.platform.diagnostics_json().is_some() {
            list = list.push(item(icons::MONITOR_HEART, "Diagnostics", "For troubleshooting".into(), Message::OpenDiagnostics));
        }
        page(self, "Settings", true, container(list).width(Fill).into(), None)
    }
}
