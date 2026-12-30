//! Router setup: the person gives the router's login, the core does the work
//! over SSH, and this screen shows what the core reports.

use super::{gap, muted, page};
use crate::app::{App, Screen, blocking};
use crate::icons;
use crate::components::{ButtonVariant, icon_label_button, button, button_maybe, dialog, notice, password_field, spinner, styled_text, text_field};
use crate::message::{LoginField, Message, Started};
use crate::theme::{self, TextRole};
use cellbridge_core::setup_payload::{self, SETUP_PREFIX};
use cellbridge_core::{BridgeConfig, BridgeState};
use iced::widget::{column, container, pick_list, row};
use iced::{Element, Fill, Task};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct PhoneOption {
    pub choice: String,
    pub label: String,
    pub enabled: bool,
    pub priority: Option<i64>,
    pub suggested_priority: Option<i64>,
    /// What this choice can take; the person picks one after choosing.
    pub priorities: Vec<u8>,
    pub age_seconds: Option<i64>,
    /// An unfinished slot from an interrupted setup.
    pub stale: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer { pub options: Vec<PhoneOption>, pub full: bool, pub limit: Option<i64>, pub default_choice: String }

#[derive(Default)]
pub struct Setup {
    pub host: String,
    pub port: String,
    pub username: String,
    pub password: String,
    pub revealed: bool,
    pub priority: u8,
    /// The name to show on the router; starts as this device's own name.
    pub name: String,
    pub stage: String,
    pub error: Option<String>,
    pub logs: Vec<String>,
    pub private_key: Option<String>,
    pub public_key: Option<String>,
    pub saved: Option<BridgeConfig>,
    pub starting: bool,
    pub polling: bool,
    pub generation: u64,
    pub offer: Option<Offer>,
    pub choice: String,
    pub fingerprint: Option<String>,
    pub data_use_mb: u32,
    pub show_errors: bool,
}

const BUSY: [&str; 5] = ["connecting", "uploading", "checkingInternet", "listingPhones", "registering"];

impl Setup {
    pub fn is_busy(&self) -> bool { self.starting || BUSY.contains(&self.stage.as_str()) }
    fn clear_login(&mut self) { self.username = "root".into(); self.password.clear(); self.show_errors = false; }

    pub fn errors(&self) -> [Option<&'static str>; 5] {
        let port = self.port.trim().parse::<u32>().ok().filter(|p| (1..=65535).contains(p));
        [
            (self.host.trim().is_empty() || self.host.contains(char::is_whitespace)).then_some("Enter the router address"),
            port.is_none().then_some("Enter a port from 1 to 65535"),
            self.username.trim().is_empty().then_some("Enter the SSH username"),
            self.password.is_empty().then_some("Enter the SSH password"),
            (!self.name.trim().is_empty() && !cellbridge_core::provisioning::valid_name(self.name.trim())).then_some("A name can use letters, digits, dot, dash and underscore"),
        ]
    }

    fn select(&mut self, choice: &str) {
        self.choice = choice.to_string();
        if let Some(p) = self.offer.as_ref().and_then(|o| o.options.iter().find(|x| x.choice == choice)).and_then(|o| o.suggested_priority) {
            self.priority = p.clamp(1, 10) as u8;
        }
    }
}

/// What starting a setup needs.
pub struct BeginInput {
    /// What this phone is called on the router; already a name the router accepts.
    pub name: Option<String>,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub priority: u8,
    /// The person's pick when the router offered one; the core remembers it for retries.
    pub choice: Option<String>,
    /// The phone's key so far: this setup's, else the saved config's.
    pub existing_key: Option<String>,
}

/// Makes sure the phone has a key (kept across retries), saves it before the
/// router is touched, and starts the job. The address travels apart from the request.
pub fn begin(platform: &dyn crate::platform::Platform, input: BeginInput) -> Result<Started, String> {
    let private_key = input.existing_key.filter(|k| !k.is_empty()).or_else(|| platform.identity().filter(|k| !k.is_empty()))
        .unwrap_or_else(|| cellbridge_core::generate_keypair().private_key);
    let public_key = cellbridge_core::derive_public_key(private_key.clone())?;
    // Durable before the router is changed: a retry after a restart uses the same peer.
    platform.save_identity(&private_key)?;
    let pin = platform.host_pin(&format!("{}:{}", input.host, input.port));
    let request = serde_json::json!({
        "username": input.username, "password": input.password, "priority": input.priority,
        "phonePublicKey": public_key, "expectedFingerprint": pin, "phoneChoice": input.choice,
        "phoneName": input.name,
    });
    platform.router_setup_start(&input.host, input.port, &request.to_string())?;
    Ok(Started { private_key, public_key })
}

pub fn parse_offer(value: &Value) -> Offer {
    let options = value["options"].as_array().map(|list| list.iter().map(|o| PhoneOption {
        choice: o["choice"].as_str().unwrap_or("new").into(),
        label: o["label"].as_str().unwrap_or_default().into(),
        enabled: o["enabled"].as_bool().unwrap_or(false),
        priority: o["priority"].as_i64(),
        suggested_priority: o["suggestedPriority"].as_i64(),
        priorities: o["priorities"].as_array().map(|l| l.iter().filter_map(|v| v.as_u64().map(|v| v as u8)).collect()).unwrap_or_default(),
        age_seconds: o["handshakeAgeSeconds"].as_i64(),
        stale: o["stale"].as_bool().unwrap_or(false),
    }).collect()).unwrap_or_default();
    Offer { options, full: value["full"].as_bool().unwrap_or(false), limit: value["limit"].as_i64(),
        default_choice: value["defaultChoice"].as_str().unwrap_or("new").into() }
}

pub fn last_seen(seconds: Option<i64>) -> String {
    match seconds {
        None => "never connected".into(),
        Some(s) if s < 60 => "connected just now".into(),
        Some(s) if s < 3600 => format!("last connected {} min ago", s / 60),
        Some(s) if s < 86400 => format!("last connected {} h ago", s / 3600),
        Some(s) => { let d = s / 86400; format!("last connected {d} {}", if d == 1 { "day ago" } else { "days ago" }) }
    }
}

fn stage_text(setup: &Setup) -> &'static str {
    match setup.stage.as_str() {
        "connecting" => "Connecting over SSH…",
        "uploading" => "Uploading router scripts…",
        "checkingInternet" => "Checking router internet…",
        "listingPhones" => "Checking the router’s phones…",
        "choosePhone" => "Choose how to add this phone",
        "registering" => "Configuring this phone…",
        "waitingForInternet" => "Waiting for router internet",
        "success" if setup.saved.is_none() => "Saving settings…",
        "success" => "Router configured. Settings saved.",
        "error" => "Setup needs attention",
        _ => "Set up CellBridge on your router",
    }
}

impl App {
    /// Opens the screen with what the platform knows: the router's address and the data-use notice.
    pub fn open_setup_screen(&mut self) {
        let host = cellbridge_core::router_default_address(self.platform.router_gateway());
        self.setup = Setup {
            host, port: "22".into(), username: "root".into(), priority: 1,
            name: self.platform.device_name().and_then(|n| cellbridge_core::provisioning::sanitize_name(&n)).unwrap_or_default(), stage: "idle".into(), choice: "new".into(),
            data_use_mb: cellbridge_core::router_setup_data_use_mb(), ..Default::default()
        };
        self.push(Screen::RouterSetup);
    }

    /// Leaving the screen ends the job and forgets the login.
    pub fn leave_setup(&mut self) -> Task<Message> {
        self.setup.generation += 1;
        self.platform.router_setup_cancel();
        self.setup.clear_login();
        let saved = self.setup.saved.take();
        self.screens.retain(|s| *s != Screen::RouterSetup);
        self.permission_wait = None;
        match saved {
            Some(config) => {
                // Started from Advanced: its form shows the new settings.
                if self.screen() == Screen::Advanced { self.advanced = crate::screens::advanced::Advanced::from_config(Some(&config)); }
                self.config = Some(config);
                self.refresh_settings_summary();
                self.say("Router set up")
            }
            None => { self.refresh_settings_summary(); Task::none() }
        }
    }

    pub fn update_setup(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Login(field, text) => {
                let s = &mut self.setup;
                if s.is_busy() || s.saved.is_some() || s.stage == "choosePhone" { return Task::none(); }
                match field { LoginField::Host => s.host = text, LoginField::Port => s.port = text, LoginField::Username => s.username = text, LoginField::Password => s.password = text, LoginField::Name => s.name = text }
                Task::none()
            }
            Message::Priority(p) => { self.setup.priority = p; Task::none() }
            Message::RsReveal => { self.setup.revealed = !self.setup.revealed; Task::none() }
            Message::RsStart => self.attempt(None),
            Message::RsContinue => { let choice = self.setup.choice.clone(); self.attempt(Some(choice)) }
            Message::RsChoice(choice) => { self.setup.select(&choice); Task::none() }
            Message::RsStarted(generation, result) => self.started(generation, result),
            Message::RsPoll => self.poll(),
            Message::RsSnapshot(generation, text) => self.snapshot(generation, &text),
            Message::RsTrust(yes) => self.trust(yes),
            Message::RsFinish => self.leave_setup(),
            Message::RsCopyLogs => iced::clipboard::write(self.setup.logs.join("\n")),
            _ => Task::none(),
        }
    }

    fn fail(&mut self, text: &str) {
        self.setup.stage = "error".into();
        self.setup.error = Some(text.into());
        self.setup.clear_login();
        self.platform.router_setup_cancel();
    }

    /// `choice` is the person's pick when the router offered one.
    fn attempt(&mut self, choice: Option<String>) -> Task<Message> {
        self.setup.show_errors = true;
        if self.setup.starting || self.setup.is_busy() || self.setup.errors().iter().any(Option::is_some) { return Task::none(); }
        if self.status.state != BridgeState::Idle {
            self.setup.error = Some("Disconnect the bridge before router setup.".into());
            return Task::none();
        }
        let s = &mut self.setup;
        s.generation += 1;
        s.starting = true;
        s.stage = "connecting".into();
        s.error = None;
        let generation = s.generation;
        let (host, port, username, password, priority) = (s.host.trim().to_string(), s.port.trim().parse::<u16>().unwrap_or(22), s.username.trim().to_string(), s.password.clone(), s.priority);
        let existing = s.private_key.clone().or_else(|| self.config.as_ref().map(|c| c.private_key.clone()));
        let platform = self.platform.clone();
        let name = Some(self.setup.name.trim().to_string()).filter(|n| !n.is_empty());
        let input = BeginInput { name, host, port, username, password, priority, choice, existing_key: existing };
        blocking(move || begin(platform.as_ref(), input), move |r| Message::RsStarted(generation, r))
    }

    fn started(&mut self, generation: u64, result: Result<Started, String>) -> Task<Message> {
        if generation != self.setup.generation { return Task::none(); }
        self.setup.starting = false;
        match result {
            Ok(keys) => { self.setup.private_key = Some(keys.private_key); self.setup.public_key = Some(keys.public_key); self.poll() }
            Err(_) => { self.fail("Could not start SSH setup. Check Wi-Fi, router address and port, and disconnect the bridge."); Task::none() }
        }
    }

    pub fn poll(&mut self) -> Task<Message> {
        if self.setup.starting || self.setup.polling || self.screen() != Screen::RouterSetup { return Task::none(); }
        self.setup.polling = true;
        let generation = self.setup.generation;
        let platform = self.platform.clone();
        blocking(move || platform.router_setup_snapshot(), move |text| Message::RsSnapshot(generation, text))
    }

    fn snapshot(&mut self, generation: u64, text: &str) -> Task<Message> {
        self.setup.polling = false;
        if generation != self.setup.generation { return Task::none(); }
        let Ok(value) = serde_json::from_str::<Value>(text) else { self.fail("Could not complete setup or save the returned settings. Copy the output for troubleshooting; retry reuses this phone."); return Task::none() };
        let state = value["state"].as_str().unwrap_or("error").to_string();
        let was = std::mem::replace(&mut self.setup.stage, state.clone());
        self.setup.logs = value["logs"].as_array().map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
        self.setup.error = value["error"].as_str().map(str::to_string);
        match state.as_str() {
            "choosePhone" if was != "choosePhone" => {
                let offer = parse_offer(&value["phoneOptions"]);
                let default = offer.default_choice.clone();
                self.setup.offer = Some(offer);
                self.setup.select(&default);
            }
            "hostKey" => match value["fingerprint"].as_str() {
                Some(fp) => self.setup.fingerprint = Some(fp.to_string()),
                None => self.fail("Could not complete setup or save the returned settings. Copy the output for troubleshooting; retry reuses this phone."),
            },
            "success" if self.setup.saved.is_none() => self.finish(&value["result"]),
            "error" => { self.setup.clear_login(); self.platform.router_setup_cancel(); }
            _ => {}
        }
        Task::none()
    }

    /// The router's answer becomes the saved configuration, after checking it names this phone.
    fn finish(&mut self, result: &Value) {
        let parsed = setup_payload::parse(&format!("{SETUP_PREFIX}{result}")).ok();
        let (Some(payload), Some(private)) = (parsed, self.setup.private_key.clone()) else { return self.fail("Could not complete setup or save the returned settings. Copy the output for troubleshooting; retry reuses this phone.") };
        if payload.phone_public_key != self.setup.public_key || payload.phone_private_key.is_some() || self.status.state != BridgeState::Idle {
            return self.fail("Could not complete setup or save the returned settings. Copy the output for troubleshooting; retry reuses this phone.");
        }
        let config = setup_payload::to_config(&payload, &private);
        match self.platform.save_config(&config) {
            Ok(()) => { self.setup.clear_login(); self.setup.saved = Some(config); }
            Err(_) => self.fail("Could not complete setup or save the returned settings. Copy the output for troubleshooting; retry reuses this phone."),
        }
    }

    fn trust(&mut self, yes: bool) -> Task<Message> {
        let Some(fingerprint) = self.setup.fingerprint.take() else { return Task::none() };
        if !yes {
            self.platform.router_setup_cancel();
            self.setup.clear_login();
            self.setup.stage = "idle".into();
            return Task::none();
        }
        let endpoint = format!("{}:{}", self.setup.host.trim(), self.setup.port.trim());
        if self.platform.save_host_pin(&endpoint, &fingerprint).is_err() {
            self.fail("Could not save the router's identity.");
            return Task::none();
        }
        self.setup.stage = "idle".into();
        self.attempt(None)
    }

    pub fn view_setup(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let s = &self.setup;
        let locked = s.is_busy() || s.saved.is_some() || s.stage == "choosePhone" || s.fingerprint.is_some();
        let errors = s.errors();
        let err = |i: usize| -> Element<'_, Message> {
            match (errors[i], s.show_errors) { (Some(e), true) => notice(e, true), _ => gap(0.0) }
        };
        let mut body = column![
            muted("Join the router’s Wi-Fi. Enter its SSH login for this setup only; the username and password are not saved."),
            muted(format!("If the router has no internet, setup downloads its packages through this phone’s mobile data: up to about {} MB.", s.data_use_mb)),
            text_field("Router address", &s.host, |t| Message::Login(LoginField::Host, t)),
            err(0),
            text_field("SSH port", &s.port, |t| Message::Login(LoginField::Port, t)),
            err(1),
            text_field("SSH username", &s.username, |t| Message::Login(LoginField::Username, t)),
            err(2),
            password_field("SSH password", &s.password, s.revealed, Message::RsReveal, |t| Message::Login(LoginField::Password, t)),
            err(3),
            text_field("Phone name (shown on the router)", &s.name, |t| Message::Login(LoginField::Name, t)),
            err(4),
        ].spacing(palette.space.md);
        body = body.push(styled_text(stage_text(s), palette.role(TextRole::TitleMedium), palette.on_surface));
        if s.is_busy() { body = body.push(spinner()); }
        if s.stage == "choosePhone" { body = body.push(self.choices()); }
        if let Some(e) = &s.error { body = body.push(notice(e.clone(), true)); }
        if s.stage == "waitingForInternet" {
            body = body.push(muted("Restore the router’s internet connection, then tap Retry. No registration is performed while it is offline."));
        }
        if !s.logs.is_empty() {
            body = body.push(muted("Script output")).push(
                container(styled_text(s.logs.join("\n"), palette.role(TextRole::BodySmall).mono(), palette.on_surface)).padding(palette.space.md).width(Fill)
                    .style(move |_| container::Style { background: Some(palette.surface_container_highest.into()), border: iced::border::rounded(palette.radius.sm), ..Default::default() }))
                .push(icon_label_button(icons::CONTENT_COPY, "Copy output", ButtonVariant::Text, Some(Message::RsCopyLogs)));
        }
        let choosing = s.stage == "choosePhone";
        let main: Option<Element<'_, Message>> = if s.saved.is_some() { None } else {
            let (label, message) = if choosing { ("Continue", Some(Message::RsContinue)) } else {
                (if matches!(s.stage.as_str(), "waitingForInternet" | "error") { "Retry" } else { "Set up this phone" }, (!locked).then_some(Message::RsStart))
            };
            Some(button_maybe(label, ButtonVariant::Filled, message))
        };
        let mut footer = row![button(if s.saved.is_none() { "Cancel" } else { "Done" }, ButtonVariant::Text, Message::RsFinish), iced::widget::space::horizontal()];
        if let Some(main) = main { footer = footer.push(main); }
        let base = page(self, "Set up router", true, body.into(), Some(footer.into()));
        match &s.fingerprint {
            Some(fp) if s.stage == "hostKey" => iced::widget::stack![base, container(container(dialog(
                "Connect to this router?",
                muted(format!("SSH host fingerprint:\n\n{fp}\n\nThis identifies the router before your password is sent.")),
                vec![button("Cancel", ButtonVariant::Text, Message::RsTrust(false)), button("Connect", ButtonVariant::Filled, Message::RsTrust(true))],
            )).padding(palette.space.lg)).center(Fill).style(move |_| container::Style { background: Some(palette.scrim.into()), ..Default::default() })].into(),
            _ => base,
        }
    }

    fn choices(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let s = &self.setup;
        let Some(offer) = &s.offer else { return gap(0.0) };
        let mut list = column![].spacing(palette.space.sm);
        if offer.full {
            list = list.push(muted(format!("The router has {} phones. Replace one to add this phone.", offer.limit.unwrap_or(0))));
        }
        for o in &offer.options {
            let title = if o.choice == "new" { "Add as a new phone".to_string() }
                else if o.stale { format!("Repair {} and add", o.choice.trim_start_matches("repair-")) }
                else { format!("Replace {}{}", o.choice, if o.label.is_empty() { String::new() } else { format!(" ({})", o.label) }) };
            let detail = if o.choice == "new" { if offer.full { String::new() } else { "Keeps the phones already on the router".into() } }
                else if o.stale { "An earlier setup was cut short and left this slot half-made. It is removed, then this phone is added.".into() }
                else { format!("Priority {} · {}", o.priority.map_or("?".to_string(), |p| p.to_string()), last_seen(o.age_seconds)) };
            let mark = if s.choice == o.choice { icons::RADIO_CHECKED } else { icons::RADIO_UNCHECKED };
            let variant = if s.choice == o.choice { ButtonVariant::Tonal } else { ButtonVariant::Outlined };
            list = list.push(column![
                icon_label_button(mark, title, variant, o.enabled.then(|| Message::RsChoice(o.choice.clone()))),
                muted(detail),
            ].spacing(palette.space.xxs));
        }
        // The priority is chosen here, where the taken ones are known.
        let allowed: Vec<u8> = offer.options.iter().find(|o| o.choice == s.choice).map(|o| o.priorities.clone()).filter(|p| !p.is_empty())
            .unwrap_or_else(|| (1..=8).collect());
        list = list.push(row![muted("Priority (1 is used first)"), pick_list(allowed, Some(s.priority), Message::Priority)]
            .spacing(palette.space.md).align_y(iced::Alignment::Center));
        list.push(muted("Replacing a phone removes its access to the router.")).into()
    }
}
