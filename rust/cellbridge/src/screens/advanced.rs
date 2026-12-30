use super::{gap, muted, page};
use crate::app::{App, Screen, blocking};
use crate::icons;
use crate::components::{ButtonVariant, action_card, button, card, dialog, footer_row, icon_label_button, modal, notice, password_field, section_card, section_header, supporting_text, text_field};
use crate::message::{Field, Message};
use crate::theme;
use cellbridge_core::settings::*;
use cellbridge_core::setup_payload::{self, SetupPayload};
use cellbridge_core::{BridgeConfig, BridgeState};
use iced::widget::column;
use iced::{Element, Task};

const HINT_EMPTY: &str = "Generate or paste a private key to show its public key.";
const HINT_INVALID: &str = "Enter a valid private key to see its public key.";
const HINT_READY: &str = "Add this as the peer on your router.";

#[derive(Default)]
pub struct Advanced {
    pub private_key: String,
    pub address: String,
    pub peer_key: String,
    pub preshared_key: String,
    pub endpoint: String,
    pub mtu: String,
    pub revealed: bool,
    pub public_key: String,
    pub hint: String,
    /// Errors show once Save has been pressed.
    pub show_errors: bool,
    pub testing: bool,
    /// A field changed while the test ran: its answer is about an older form.
    pub edited_during_test: bool,
    pub test_result: Option<String>,
    /// The paste box, while open.
    pub paste: Option<String>,
    /// Pasted text held while the person decides to overwrite the phone keys.
    pub confirm_overwrite: Option<String>,
    pub note: Option<String>,
}

impl Advanced {
    pub fn from_config(config: Option<&BridgeConfig>) -> Self {
        let mut form = Self { mtu: "1420".into(), hint: HINT_EMPTY.into(), ..Default::default() };
        if let Some(c) = config {
            form.private_key = c.private_key.clone();
            form.address = c.address.clone();
            form.peer_key = c.peer_public_key.clone();
            form.preshared_key = c.preshared_key.clone().unwrap_or_default();
            form.endpoint = c.endpoint.clone();
            form.mtu = c.mtu.to_string();
            form.derive();
        }
        form
    }

    /// The core derives the public key; this only shows it.
    pub fn derive(&mut self) {
        let key = self.private_key.trim().to_string();
        if key.is_empty() { self.public_key.clear(); self.hint = HINT_EMPTY.into(); return; }
        if validate_private_key(&key).is_some() { self.public_key.clear(); self.hint = HINT_INVALID.into(); return; }
        match cellbridge_core::derive_public_key(key) {
            Ok(public) => { self.public_key = public; self.hint = HINT_READY.into(); }
            Err(_) => { self.public_key.clear(); self.hint = HINT_INVALID.into(); }
        }
    }

    /// The first problem for each field, in form order.
    pub fn errors(&self) -> [Option<String>; 6] {
        [
            validate_private_key(&self.private_key),
            validate_address(&self.address),
            validate_peer_public_key(&self.peer_key),
            validate_preshared_key(&self.preshared_key),
            validate_endpoint(&self.endpoint),
            validate_mtu(&self.mtu),
        ]
    }

    pub fn config(&self) -> Option<BridgeConfig> {
        if self.errors().iter().any(Option::is_some) { return None; }
        let psk = self.preshared_key.trim();
        Some(BridgeConfig {
            private_key: self.private_key.trim().into(), address: self.address.trim().into(),
            peer_public_key: self.peer_key.trim().into(), preshared_key: (!psk.is_empty()).then(|| psk.into()),
            endpoint: self.endpoint.trim().into(), mtu: self.mtu.trim().parse().ok()?,
        })
    }

    /// The form changed: an earlier test result no longer describes it.
    pub fn touched(&mut self) {
        self.test_result = None;
        if self.testing { self.edited_during_test = true; }
    }

    fn apply(&mut self, payload: &SetupPayload) {
        self.touched();
        self.address = payload.address.clone();
        self.peer_key = payload.peer_public_key.clone();
        self.preshared_key = payload.preshared_key.clone().unwrap_or_default();
        self.endpoint = payload.endpoint.clone();
        self.mtu = payload.mtu.to_string();
    }
}

impl App {
    pub fn open_advanced(&mut self) {
        self.advanced = Advanced::from_config(self.config.as_ref());
        self.push(Screen::Advanced);
    }

    pub fn update_advanced(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::AdvInput(field, text) => {
                let a = &mut self.advanced;
                a.touched();
                match field {
                    Field::PrivateKey => { a.private_key = text; a.derive(); }
                    Field::Address => a.address = text,
                    Field::PeerKey => a.peer_key = text,
                    Field::PresharedKey => a.preshared_key = text,
                    Field::Endpoint => a.endpoint = text,
                    Field::Mtu => a.mtu = text,
                }
                Task::none()
            }
            Message::ToggleReveal => { self.advanced.revealed = !self.advanced.revealed; Task::none() }
            Message::Generate => {
                self.advanced.touched();
                let pair = cellbridge_core::generate_keypair();
                self.advanced.private_key = pair.private_key;
                self.advanced.derive();
                Task::none()
            }
            Message::CopyPublicKey => {
                let key = self.advanced.public_key.clone();
                if key.is_empty() { return Task::none(); }
                Task::batch([iced::clipboard::write(key), self.say("Phone public key copied.")])
            }
            Message::SaveAdvanced => self.save_advanced(),
            Message::TestConnection => {
                if self.status.state != BridgeState::Idle { return self.say("Disconnect the bridge before testing the connection."); }
                self.advanced.show_errors = true;
                let Some(config) = self.advanced.config() else { return Task::none() };
                self.advanced.testing = true;
                self.advanced.edited_during_test = false;
                self.advanced.test_result = None;
                let platform = self.platform.clone();
                blocking(move || platform.test_connection(&config), Message::TestDone)
            }
            Message::TestDone(result) => {
                self.advanced.testing = false;
                // An answer about a form that has since changed is dropped.
                if std::mem::take(&mut self.advanced.edited_during_test) { return Task::none(); }
                self.advanced.test_result = Some(match result {
                    Ok(()) => "Authenticated WireGuard handshake succeeded over Wi-Fi.".into(),
                    Err(_) => "Wi-Fi connection test failed. Check Wi-Fi, endpoint and paired keys.".into(),
                });
                Task::none()
            }
            Message::PasteOpen => { self.advanced.paste = Some(String::new()); Task::none() }
            Message::PasteInput(text) => { if self.advanced.paste.is_some() { self.advanced.paste = Some(text); } Task::none() }
            Message::PasteCancel => { self.advanced.paste = None; Task::none() }
            Message::PasteUse => {
                let Some(text) = self.advanced.paste.take() else { return Task::none() };
                self.use_pasted(&text, false)
            }
            Message::OverwriteKeys(yes) => {
                let Some(text) = self.advanced.confirm_overwrite.take() else { return Task::none() };
                if yes { self.use_pasted(&text, true) } else { Task::none() }
            }
            _ => Task::none(),
        }
    }

    /// Loads router settings from pasted setup text. The core parses it.
    fn use_pasted(&mut self, text: &str, overwrite_confirmed: bool) -> Task<Message> {
        let Ok(payload) = setup_payload::parse(text) else { return self.say("That is not a CellBridge setup code.") };
        if let Some(private) = payload.phone_private_key.clone() {
            let matches = payload.phone_public_key.as_deref()
                .is_some_and(|public| cellbridge_core::derive_public_key(private.clone()).is_ok_and(|d| d == public));
            if !matches { return self.say("That is not a CellBridge setup code."); }
            let current = self.advanced.private_key.trim();
            if !overwrite_confirmed && !current.is_empty() && current != private {
                self.advanced.confirm_overwrite = Some(text.to_string());
                return Task::none();
            }
            self.advanced.private_key = private;
            self.advanced.apply(&payload);
            self.advanced.derive();
            return self.say("Router settings and phone keys loaded. Review, then Save.");
        }
        self.advanced.apply(&payload);
        self.advanced.derive();
        let own = self.advanced.public_key.clone();
        let text = match (&payload.phone_public_key, own.is_empty()) {
            (_, true) | (None, _) => "Router settings loaded. Generate a key pair and re-run router setup with its public key.",
            (Some(expected), false) if *expected != own => "Router settings loaded, but this router expects a different phone key. Re-run router setup with the public key shown above.",
            _ => "Router settings loaded. Review, then Save.",
        };
        self.say(text)
    }

    fn save_advanced(&mut self) -> Task<Message> {
        if self.status.state != BridgeState::Idle { return self.say("Disconnect the bridge before editing the configuration."); }
        self.advanced.show_errors = true;
        let Some(config) = self.advanced.config() else { return Task::none() };
        match self.platform.save_config(&config) {
            Ok(()) => { self.config = Some(config); self.screens.pop(); self.say("Configuration saved.") }
            Err(_) => self.say("Could not save configuration. Please try again."),
        }
    }

    pub fn view_advanced(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let a = &self.advanced;
        let errors = a.errors();
        let err = |i: usize| -> Element<'_, Message> {
            match (&errors[i], a.show_errors) {
                (Some(e), true) => notice(e.clone(), true),
                _ => gap(0.0),
            }
        };
        let gap = palette.space.md;
        let mut form = column![
            section_header("Set up from a router"),
            action_card(icons::ROUTER, "Set up router over Wi-Fi", "Let this phone configure the router for you", Some(Message::StartRouterSetup)),
            action_card(icons::CONTENT_PASTE, "Paste router setup", "Use the line cellbridge-setup.sh prints", Some(Message::PasteOpen)),
            section_card("Phone keys", column![
                password_field("Private key", &a.private_key, a.revealed, Message::ToggleReveal, |t| Message::AdvInput(Field::PrivateKey, t)),
                err(0),
                text_field("Phone public key", &a.public_key, |_| Message::Tick),
                supporting_text(a.hint.clone()),
                footer_row(vec![icon_label_button(icons::VPN_KEY, "Generate key pair", ButtonVariant::Tonal, Some(Message::Generate))],
                    vec![icon_label_button(icons::CONTENT_COPY, "Copy public key", ButtonVariant::Outlined, (!a.public_key.is_empty()).then_some(Message::CopyPublicKey))]),
            ].spacing(gap)),
            section_card("Router connection", column![
                text_field("Address (CIDR, e.g. 10.7.0.2/24)", &a.address, |t| Message::AdvInput(Field::Address, t)),
                err(1),
                text_field("Peer public key", &a.peer_key, |t| Message::AdvInput(Field::PeerKey, t)),
                err(2),
                text_field("Preshared key (optional)", &a.preshared_key, |t| Message::AdvInput(Field::PresharedKey, t)),
                err(3),
                text_field("Endpoint (host:port)", &a.endpoint, |t| Message::AdvInput(Field::Endpoint, t)),
                err(4),
                text_field(&format!("MTU ({MIN_MTU} to {MAX_MTU})"), &a.mtu, |t| Message::AdvInput(Field::Mtu, t)),
                err(5),
            ].spacing(gap)),
        ].spacing(gap);
        if self.platform.can_test_connection() {
            let mut test = column![
                action_card(icons::NETWORK_CHECK, if a.testing { "Testing Wi-Fi connection…" } else { "Test Wi-Fi connection" },
                    "Tests the WireGuard handshake only. No SIM or mobile data required. Does not save changes.", (!a.testing).then_some(Message::TestConnection)),
            ].spacing(gap);
            if let Some(result) = &a.test_result { test = test.push(card(muted(result.clone()))); }
            form = form.push(section_header("Test")).push(test);
        }
        let footer = footer_row(vec![button("Cancel", ButtonVariant::Text, Message::Back)], vec![button("Save", ButtonVariant::Filled, Message::SaveAdvanced)]);
        let base = page(self, "Advanced", true, form.into(), Some(footer));
        if a.confirm_overwrite.is_some() {
            modal(base, dialog("Overwrite phone keys?", muted("This setup contains a different phone key pair. Overwrite the phone keys in this configuration?"),
                vec![button("No", ButtonVariant::Text, Message::OverwriteKeys(false)), button("Yes", ButtonVariant::Text, Message::OverwriteKeys(true))]))
        } else if let Some(text) = &a.paste {
            modal(base, dialog("Paste router setup",
                column![text_field("CELLBRIDGE1:{…}", text, Message::PasteInput), muted("The line cellbridge-setup.sh prints with its QR")].spacing(palette.space.sm),
                vec![button("Cancel", ButtonVariant::Text, Message::PasteCancel), button("Use", ButtonVariant::Filled, Message::PasteUse)]))
        } else { base }
    }
}
