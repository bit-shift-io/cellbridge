use super::{muted, page};
use crate::app::{App, blocking};
use crate::components::{action_card, card, section_header, styled_text};
use crate::icons;
use crate::message::Message;
use crate::theme::{self, TextRole};
use iced::widget::column;
use iced::{Element, Task};

#[derive(Default)]
pub struct Diagnostics {
    pub control: Option<String>,
    pub busy: bool,
    pub report: String,
}

impl Diagnostics {
    pub fn refresh(&mut self, platform: &dyn crate::platform::Platform) {
        if let Some(json) = platform.diagnostics_json() { self.report = pretty(&json); }
    }
}

fn pretty(json: &str) -> String {
    serde_json::from_str::<serde_json::Value>(json).and_then(|v| serde_json::to_string_pretty(&v)).unwrap_or_else(|_| json.to_string())
}

impl App {
    pub fn update_diagnostics(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::CheckCellular => {
                self.diagnostics.busy = true;
                let platform = self.platform.clone();
                blocking(move || platform.cellular_control(), Message::CellularDone)
            }
            Message::CellularDone(text) => { self.diagnostics.busy = false; self.diagnostics.control = Some(text); Task::none() }
            Message::BatterySettings => { self.platform.battery_settings(); Task::none() }
            _ => Task::none(),
        }
    }

    pub fn view_diagnostics(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let d = &self.diagnostics;
        let mut body = column![
            section_header("Checks"),
            action_card(icons::SIGNAL_CELLULAR, if d.busy { "Checking…" } else { "Check cellular public IPv4" }, "Tests whether mobile data gives this phone a public address", (!d.busy).then_some(Message::CheckCellular)),
        ].spacing(palette.space.md);
        if let Some(control) = &d.control { body = body.push(card(muted(format!("Direct cellular control: {control}")))); }
        body = body
            .push(section_header("Permissions"))
            .push(action_card(icons::LOCATION_ON, "Allow home Wi-Fi detection", "Needed to tell when the phone is on a home network", Some(Message::RequestWifiPermission)))
            .push(action_card(icons::BATTERY, "Battery optimisation settings", "Keep the bridge running with the screen off", Some(Message::BatterySettings)))
            .push(section_header("Report"))
            .push(card(styled_text(d.report.clone(), palette.role(TextRole::BodySmall).mono(), palette.on_surface)));
        page(self, "Diagnostics", true, body.into(), None)
    }
}
