use super::{muted, page};
use crate::app::App;
use crate::components::{ButtonVariant, action_card, button_maybe, card, footer_row, section_card, section_header, setting, text_field};
use crate::icons;
use crate::message::Message;
use crate::theme;
use iced::widget::column;
use iced::{Element, Task};

#[derive(Default)]
pub struct HomeWifi {
    pub names: String,
    pub loaded: bool,
    pub saving: bool,
    pub permission: Option<String>,
}

impl App {
    pub fn open_home_wifi(&mut self) -> Task<Message> {
        self.home_wifi = Default::default();
        self.push(crate::app::Screen::HomeWifi);
        match self.platform.home_wifi() {
            Ok(names) => { self.home_wifi.names = names; self.home_wifi.loaded = true; Task::none() }
            Err(_) => self.say("Could not load home Wi-Fi names."),
        }
    }

    pub fn update_home_wifi(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::HomeWifiInput(text) => { self.home_wifi.names = text; Task::none() }
            Message::RequestWifiPermission => {
                self.platform.request_wifi_permission();
                self.home_wifi.permission = self.platform.wifi_permission();
                Task::none()
            }
            Message::SaveHomeWifi => {
                self.home_wifi.saving = true;
                match self.platform.save_home_wifi(&self.home_wifi.names) {
                    Ok(()) => { self.screens.pop(); Task::none() }
                    Err(_) => { self.home_wifi.saving = false; self.say("Could not save home Wi-Fi names.") }
                }
            }
            _ => Task::none(),
        }
    }

    pub fn view_home_wifi(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let h = &self.home_wifi;
        let mut body = column![section_card("Home networks", setting(
            text_field("Home Wi-Fi names", &h.names, Message::HomeWifiInput),
            "Comma-separated names; * matches any characters. Example: spud*, cabin. Blank allows no networks.",
        ))].spacing(palette.space.md);
        if self.platform.wifi_permission().is_some() {
            body = body.push(section_header("Detection")).push(card(muted("Android requires location permission and Location enabled to read Wi-Fi names. Choose precise location and “Allow all the time” for automatic reconnection. No GPS tracking.")))
                .push(action_card(icons::LOCATION_ON, "Allow home Wi-Fi detection", "Ask Android for the location permission", Some(Message::RequestWifiPermission)));
            if let Some(status) = self.platform.wifi_permission().filter(|s| s != "ready") {
                body = body.push(card(muted(status)))
                    .push(action_card(icons::SETTINGS, "Open app settings", "Change the permission in Android", Some(Message::OpenAppSettings)));
            }
        }
        let save = footer_row(vec![], vec![button_maybe("Save", ButtonVariant::Filled, (h.loaded && !h.saving).then_some(Message::SaveHomeWifi))]);
        page(self, "Home Wi-Fi", true, body.into(), Some(save))
    }
}
