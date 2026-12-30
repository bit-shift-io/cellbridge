//! Phones on this router: see them, rename them, change their priority, and
//! repair an unfinished slot. The core does the SSH and every check; this
//! screen shows what it reports.

use super::{gap, muted, page};
use crate::app::{App, Screen, blocking};
use crate::icons;
use crate::components::{ButtonVariant, Entry, Metrics, ReorderList, icon, button, button_maybe, icon_label_button, dialog, notice, password_field, spinner, styled_text, text_field};
use crate::message::{LoginField, Message};
use crate::screens::router_setup::last_seen;
use crate::theme::{self, TextRole};
use iced::widget::{column, container, row};
use iced::{Element, Fill, Task};
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq)]
pub struct PhoneRow { pub interface: String, pub priority: u32, pub label: String, pub age_seconds: Option<i64>, pub current: bool }

#[derive(Clone, Debug, PartialEq)]
pub struct Editing { pub interface: String, pub name: String }

#[derive(Default)]
pub struct Phones {
    pub host: String,
    pub port: String,
    pub username: String,
    pub password: String,
    pub revealed: bool,
    pub show_errors: bool,
    pub stage: String,
    pub error: Option<String>,
    pub generation: u64,
    pub starting: bool,
    pub polling: bool,
    pub fingerprint: Option<String>,
    pub loaded: bool,
    pub phones: Vec<PhoneRow>,
    pub stale: Vec<String>,
    pub editing: Option<Editing>,
}

const BUSY: [&str; 6] = ["connecting", "uploading", "checkingInternet", "listingPhones", "registering", "updating"];

impl Phones {
    pub fn is_busy(&self) -> bool { self.starting || BUSY.contains(&self.stage.as_str()) }
    fn forget_login(&mut self) { self.username = "root".into(); self.password.clear(); self.show_errors = false; }
    fn missing(&self) -> Option<&'static str> {
        if self.host.trim().is_empty() || self.host.contains(char::is_whitespace) { return Some("Enter the router address"); }
        if self.port.trim().parse::<u32>().ok().filter(|p| (1..=65535).contains(p)).is_none() { return Some("Enter a port from 1 to 65535"); }
        if self.username.trim().is_empty() { return Some("Enter the SSH username"); }
        if self.password.is_empty() { return Some("Enter the SSH password"); }
        None
    }
}

/// The phones in their new order after moving one a place up (-1) or down (+1); the list order is the priority.
const ROW_HEIGHT: f32 = 72.0;
const ROW_GAP: f32 = 8.0;
const ROW_GRIP: f32 = 56.0;

pub fn moved_order(rows: &[PhoneRow], interface: &str, delta: i8) -> Option<Vec<String>> {
    let mut order: Vec<String> = rows.iter().map(|r| r.interface.clone()).collect();
    let at = order.iter().position(|i| i == interface)?;
    let to = at as i64 + i64::from(delta);
    if to < 0 || to >= order.len() as i64 { return None; }
    order.swap(at, to as usize);
    Some(order)
}

fn parse_view(value: &Value) -> (Vec<PhoneRow>, Vec<String>) {
    let phones = value["phones"].as_array().map(|l| l.iter().map(|p| PhoneRow {
        interface: p["interface"].as_str().unwrap_or_default().into(),
        priority: p["priority"].as_u64().unwrap_or(0) as u32,
        label: p["label"].as_str().unwrap_or_default().into(),
        age_seconds: p["handshakeAgeSeconds"].as_i64(),
        current: p["current"].as_bool().unwrap_or(false),
    }).collect()).unwrap_or_default();
    let mut phones: Vec<PhoneRow> = phones;
    // The list order is the priority order.
    phones.sort_by(|a, b| a.priority.cmp(&b.priority).then_with(|| a.interface.cmp(&b.interface)));
    let stale = value["stale"].as_array().map(|l| l.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default();
    (phones, stale)
}

impl App {
    pub fn open_phones_screen(&mut self) {
        let host = cellbridge_core::router_default_address(self.platform.router_gateway());
        self.phones = Phones { host, port: "22".into(), username: "root".into(), stage: "idle".into(), ..Default::default() };
        self.push(Screen::Phones);
    }

    pub fn leave_phones(&mut self) -> Task<Message> {
        self.phones.generation += 1;
        self.platform.router_setup_cancel();
        self.phones.forget_login();
        self.screens.retain(|s| *s != Screen::Phones);
        Task::none()
    }

    fn fail_phones(&mut self, text: &str) {
        self.phones.stage = "error".into();
        self.phones.error = Some(text.into());
        self.phones.loaded = false;
        self.phones.editing = None;
        self.phones.forget_login();
        self.platform.router_setup_cancel();
    }

    /// Starts the core's job, with one change when `edit` is given.
    fn run_phones(&mut self, edit: Option<Value>) -> Task<Message> {
        let p = &mut self.phones;
        p.show_errors = true;
        if p.is_busy() || p.missing().is_some() { return Task::none(); }
        p.generation += 1;
        p.starting = true;
        p.stage = "connecting".into();
        p.error = None;
        let generation = p.generation;
        let (host, port) = (p.host.trim().to_string(), p.port.trim().parse::<u16>().unwrap_or(22));
        let pin = self.platform.host_pin(&format!("{host}:{port}"));
        // This device's own key, so the router can say which phone it is.
        let own_key = self.config.as_ref().map(|c| c.private_key.clone()).or_else(|| self.platform.identity())
            .filter(|k| !k.is_empty()).and_then(|k| cellbridge_core::derive_public_key(k).ok());
        let request = json!({
            "username": p.username.trim(), "password": p.password, "mode": "phones",
            "expectedFingerprint": pin, "edit": edit, "phonePublicKey": own_key,
        }).to_string();
        let platform = self.platform.clone();
        blocking(move || platform.router_setup_start(&host, port, &request), move |r| Message::PhStarted(generation, r))
    }

    pub fn poll_phones(&mut self) -> Task<Message> {
        if self.phones.starting || self.phones.polling || self.screen() != Screen::Phones { return Task::none(); }
        self.phones.polling = true;
        let generation = self.phones.generation;
        let platform = self.platform.clone();
        blocking(move || platform.router_setup_snapshot(), move |text| Message::PhSnapshot(generation, text))
    }

    fn phones_snapshot(&mut self, generation: u64, text: &str) -> Task<Message> {
        self.phones.polling = false;
        if generation != self.phones.generation { return Task::none(); }
        let Ok(value) = serde_json::from_str::<Value>(text) else { self.fail_phones("Could not read the router's answer. Try again."); return Task::none() };
        let state = value["state"].as_str().unwrap_or("error").to_string();
        self.phones.stage = state.clone();
        match state.as_str() {
            "phones" => {
                let (phones, stale) = parse_view(&value["phones"]);
                self.phones.phones = phones;
                self.phones.stale = stale;
                self.phones.loaded = true;
                self.phones.editing = None;
                self.phones.error = None;
                // The job is over: the router login is not needed until the next change.
                self.platform.router_setup_cancel();
            }
            "hostKey" => match value["fingerprint"].as_str() {
                Some(fp) => self.phones.fingerprint = Some(fp.to_string()),
                None => self.fail_phones("Could not confirm the router's identity."),
            },
            "error" => {
                let message = value["error"].as_str().unwrap_or("The router did not accept the change.").to_string();
                self.fail_phones(&message);
            }
            "waitingForInternet" => self.fail_phones("The router has no internet; nothing was changed."),
            _ => {}
        }
        Task::none()
    }

    pub fn update_phones(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PhLogin(field, text) => {
                let p = &mut self.phones;
                if p.is_busy() || p.loaded { return Task::none(); }
                match field { LoginField::Host => p.host = text, LoginField::Port => p.port = text, LoginField::Username => p.username = text, LoginField::Password => p.password = text, LoginField::Name => {} }
                Task::none()
            }
            Message::PhReveal => { self.phones.revealed = !self.phones.revealed; Task::none() }
            Message::PhLoad => self.run_phones(None),
            Message::PhStarted(generation, result) => {
                if generation != self.phones.generation { return Task::none(); }
                self.phones.starting = false;
                match result {
                    Ok(()) => self.poll_phones(),
                    Err(_) => { self.fail_phones("Could not start. Check Wi-Fi and the router address, and disconnect the bridge."); Task::none() }
                }
            }
            Message::PhPoll => self.poll_phones(),
            Message::PhSnapshot(generation, text) => self.phones_snapshot(generation, &text),
            Message::PhTrust(yes) => {
                let Some(fingerprint) = self.phones.fingerprint.take() else { return Task::none() };
                if !yes { self.platform.router_setup_cancel(); self.phones.forget_login(); self.phones.stage = "idle".into(); return Task::none(); }
                let endpoint = format!("{}:{}", self.phones.host.trim(), self.phones.port.trim());
                if self.platform.save_host_pin(&endpoint, &fingerprint).is_err() { self.fail_phones("Could not save the router's identity."); return Task::none(); }
                self.phones.stage = "idle".into();
                self.run_phones(None)
            }
            Message::PhEdit(interface) => {
                if let Some(row) = self.phones.phones.iter().find(|r| r.interface == interface) {
                    self.phones.editing = Some(Editing { interface, name: row.label.clone() });
                }
                Task::none()
            }
            Message::PhName(text) => { if let Some(e) = &mut self.phones.editing { e.name = text; } Task::none() }
            Message::PhMove(interface, delta) => match moved_order(&self.phones.phones, &interface, delta) {
                Some(order) => self.run_phones(Some(json!({ "kind": "reorder", "order": order }))),
                None => Task::none(),
            },
            Message::PhDrop(interface, to) => {
                let from = self.phones.phones.iter().position(|r| r.interface == interface);
                if from == Some(to) { return Task::none(); }
                match from.and_then(|f| moved_order(&self.phones.phones, &interface, to as i8 - f as i8)) {
                    Some(_) => {
                        let mut order: Vec<String> = self.phones.phones.iter().map(|r| r.interface.clone()).collect();
                        let moved = order.remove(from.unwrap());
                        order.insert(to.min(order.len()), moved);
                        self.run_phones(Some(json!({ "kind": "reorder", "order": order })))
                    }
                    None => Task::none(),
                }
            }
            Message::PhEditCancel => { self.phones.editing = None; Task::none() }
            Message::PhSave => {
                let Some(e) = self.phones.editing.clone() else { return Task::none() };
                if !cellbridge_core::provisioning::valid_name(&e.name) {
                    return self.say("A name can use letters, digits, dot, dash and underscore.");
                }
                let priority = self.phones.phones.iter().find(|r| r.interface == e.interface).map_or(1, |r| r.priority.clamp(1, 10));
                self.run_phones(Some(json!({ "kind": "update", "interface": e.interface, "priority": priority, "name": e.name })))
            }
            Message::PhAddThisDevice => {
                let (host, port) = (self.phones.host.clone(), self.phones.port.clone());
                let _ = self.leave_phones();
                let task = self.start_gated(Screen::RouterSetup);
                // Carry the router address over, so it is not typed twice.
                if self.screen() == Screen::RouterSetup { self.setup.host = host; self.setup.port = port; }
                task
            }
            Message::PhRepair(interface) => self.run_phones(Some(json!({ "kind": "repair", "interface": interface }))),
            _ => Task::none(),
        }
    }

    pub fn view_phones(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let p = &self.phones;
        let mut body = column![].spacing(palette.space.md);
        if !p.loaded {
            body = body.push(muted("Join the router’s Wi-Fi and sign in to see its phones. The login is used for this visit only and is not saved."))
                .push(text_field("Router address", &p.host, |t| Message::PhLogin(LoginField::Host, t)))
                .push(text_field("SSH port", &p.port, |t| Message::PhLogin(LoginField::Port, t)))
                .push(text_field("SSH username", &p.username, |t| Message::PhLogin(LoginField::Username, t)))
                .push(password_field("SSH password", &p.password, p.revealed, Message::PhReveal, |t| Message::PhLogin(LoginField::Password, t)));
            if let (true, Some(e)) = (p.show_errors, p.missing()) { body = body.push(notice(e, true)); }
        } else {
            body = body.push(muted("The phone at the top is used first. Drag a phone by its handle to change the order."));
            let idle = !p.is_busy();
            let mut rows: Vec<Entry<'_, Message>> = Vec::new();
            for (place, row_data) in p.phones.iter().enumerate() {
                let name = if row_data.label.is_empty() { "Unnamed phone".to_string() } else { row_data.label.clone() };
                let content: Element<'_, Message> = if let Some(e) = p.editing.as_ref().filter(|e| e.interface == row_data.interface) {
                    container(column![
                        styled_text(format!("{} · editing", row_data.interface), palette.role(TextRole::TitleMedium), palette.on_surface),
                        text_field("Name", &e.name, Message::PhName),
                        row![button("Cancel", ButtonVariant::Text, Message::PhEditCancel), button_maybe("Save", ButtonVariant::Filled, idle.then_some(Message::PhSave))].spacing(palette.space.sm),
                    ].spacing(palette.space.md)).padding(palette.space.md).width(Fill)
                        .style(move |_| container::Style { background: Some(palette.surface_container.into()), border: iced::border::rounded(palette.radius.md), ..Default::default() }).into()
                } else {
                    let this = if row_data.current { " · this device" } else { "" };
                    row![
                        container(icon(icons::DRAG_HANDLE, palette.metrics.icon_size, palette.on_surface_variant)).width(ROW_GRIP).center_x(ROW_GRIP),
                        column![
                            styled_text(format!("{}. {name}{this}", place + 1), palette.role(TextRole::BodyLarge), palette.on_surface),
                            muted(format!("{} · {}", row_data.interface, last_seen(row_data.age_seconds))),
                        ].spacing(palette.space.xxs).width(Fill),
                        button_maybe("Edit", ButtonVariant::Tonal, idle.then(|| Message::PhEdit(row_data.interface.clone()))),
                    ].align_y(iced::Alignment::Center).spacing(palette.space.md).height(ROW_HEIGHT).into()
                };
                rows.push(Entry { id: row_data.interface.clone(), content });
            }
            if p.editing.is_some() || !idle {
                // Dragging waits until the edit is done or the router has answered.
                body = body.push(column(rows.into_iter().map(|e| e.content)).spacing(ROW_GAP));
            } else {
                let metrics = Metrics { row_height: ROW_HEIGHT, gap: ROW_GAP, grip_width: ROW_GRIP, scrollable_top: palette.metrics.app_bar_height };
                body = body.push(ReorderList::new(rows, metrics, Message::PhDrop));
            }
            for slot in &p.stale {
                body = body.push(row![
                    column![
                        styled_text(format!("{slot} · unfinished setup"), palette.role(TextRole::BodyLarge), palette.on_surface),
                        muted("An earlier setup was cut short. Repair removes the half-made slot so a phone can be added."),
                    ].spacing(palette.space.xxs).width(Fill),
                    button_maybe("Repair", ButtonVariant::Outlined, (!p.is_busy()).then(|| Message::PhRepair(slot.clone()))),
                ].align_y(iced::Alignment::Center).spacing(palette.space.md));
            }
            if p.phones.is_empty() && p.stale.is_empty() { body = body.push(muted("No phones are registered on this router yet.")); }
            // This device is not on the router: setup is one tap away.
            if !p.phones.iter().any(|r| r.current) && p.phones.len() < 8 {
                body = body.push(gap(palette.space.sm)).push(muted("This device is not on the router yet."))
                    .push(icon_label_button(icons::ROUTER, "Add this device", ButtonVariant::Filled, (!p.is_busy()).then_some(Message::PhAddThisDevice)));
            }
        }
        if p.is_busy() { body = body.push(spinner()); }
        if let Some(e) = &p.error { body = body.push(notice(e.clone(), true)); }
        let footer: Option<Element<'_, Message>> = (!p.loaded).then(|| row![
            iced::widget::space::horizontal(),
            button_maybe("Show phones", ButtonVariant::Filled, (!p.is_busy() && p.fingerprint.is_none()).then_some(Message::PhLoad)),
        ].into());
        let base = page(self, "Phones on this router", true, body.into(), footer);
        match &p.fingerprint {
            Some(fp) if p.stage == "hostKey" => iced::widget::stack![base, container(container(dialog(
                "Connect to this router?",
                muted(format!("SSH host fingerprint:\n\n{fp}\n\nThis identifies the router before your password is sent.")),
                vec![button("Cancel", ButtonVariant::Text, Message::PhTrust(false)), button("Connect", ButtonVariant::Filled, Message::PhTrust(true))],
            )).padding(palette.space.lg)).center(Fill).style(move |_| container::Style { background: Some(palette.scrim.into()), ..Default::default() })].into(),
            _ => base,
        }
    }
}
