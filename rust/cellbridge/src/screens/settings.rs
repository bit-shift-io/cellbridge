use super::page;
use crate::app::App;
use crate::components::{action_card, section_header};
use crate::icons;
use crate::message::Message;
use crate::theme;
use iced::widget::column;
use iced::{Element, Fill};

impl App {
    pub fn view_settings(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let mut body = column![
            section_header("Router"),
            action_card(icons::ROUTER, "Router", self.settings_summary.clone(), Some(Message::StartRouterSetup)),
            action_card(icons::SMARTPHONE, "Phones on this router", "See, rename and reorder phones; repair a slot", Some(Message::OpenPhones)),
            section_header("This phone"),
            action_card(icons::WIFI, "Home Wi-Fi", "Which networks count as home", Some(Message::OpenHomeWifi)),
            section_header("More"),
            action_card(icons::TUNE, "Advanced", "Keys, endpoint, pasted setup, connection test", Some(Message::OpenAdvanced)),
        ].spacing(palette.space.md).width(Fill);
        if self.platform.diagnostics_json().is_some() {
            body = body.push(action_card(icons::MONITOR_HEART, "Diagnostics", "Cellular check, permissions and the connection report", Some(Message::OpenDiagnostics)));
        }
        page(self, "Settings", true, body.into(), None)
    }
}
