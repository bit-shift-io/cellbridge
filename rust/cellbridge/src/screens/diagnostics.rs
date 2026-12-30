use super::{gap, muted, page};
use crate::app::{App, blocking};
use crate::components::{ButtonVariant, button, button_maybe};
use crate::message::Message;
use crate::theme;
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
            button_maybe("Check cellular public IPv4", ButtonVariant::Filled, (!d.busy).then_some(Message::CheckCellular)),
        ].spacing(palette.space.md);
        if let Some(control) = &d.control { body = body.push(muted(format!("Direct cellular control: {control}"))); }
        body = body
            .push(button("Allow home Wi-Fi detection", ButtonVariant::Text, Message::RequestWifiPermission))
            .push(button("Battery optimisation settings", ButtonVariant::Text, Message::BatterySettings))
            .push(gap(palette.space.sm))
            .push(muted(d.report.clone()));
        page(self, "Diagnostics", true, body.into(), None)
    }
}
