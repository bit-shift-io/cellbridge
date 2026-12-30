use crate::message::Message;
use crate::platform::Platform;
use crate::screens::{advanced::Advanced, diagnostics::Diagnostics, home_wifi::HomeWifi, router_setup::Setup};
use cellbridge_core::{BridgeConfig, BridgeState, BridgeStatus, Stats};
use iced::Task;
use iced_android::Insets;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen { Home, Settings, HomeWifi, Advanced, RouterSetup, Phones, Diagnostics }

/// A short message, optionally with one button.
#[derive(Clone)]
pub struct Toast { pub text: String, pub action: Option<(String, Message)> }

pub struct App {
    pub platform: Arc<dyn Platform>,
    /// The screens, last is the one showing.
    pub screens: Vec<Screen>,
    pub config: Option<BridgeConfig>,
    pub status: BridgeStatus,
    pub stats: Stats,
    pub busy: bool,
    pub action_error: Option<String>,
    pub toast: Option<Toast>,
    pub toast_generation: u64,
    pub insets: Insets,
    pub scale: f32,
    /// Ticks spent waiting for the person to answer the permission prompt.
    pub permission_wait: Option<u32>,
    /// The screen to open once the Wi-Fi permission is granted.
    pub permission_target: Screen,
    pub phones: crate::screens::phones::Phones,
    pub settings_summary: String,
    pub home_wifi: HomeWifi,
    pub advanced: Advanced,
    pub setup: Setup,
    pub diagnostics: Diagnostics,
}

/// How long to keep checking for the permission answer: 50 ticks of 500 ms.
const PERMISSION_TICKS: u32 = 50;

/// Runs `work` off the UI thread and turns its result into a message.
pub fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, then: impl Fn(T) -> Message + Send + 'static) -> Task<Message> {
    Task::perform(async move { tokio::task::spawn_blocking(work).await }, move |result| match result {
        Ok(value) => then(value),
        Err(_) => Message::Tick,
    })
}

impl App {
    pub fn new(platform: Arc<dyn Platform>) -> (Self, Task<Message>) {
        let (config, load_error) = match platform.load_config() {
            Ok(config) => (config, None),
            // Start with no configuration rather than pretend one exists.
            Err(error) => { log::warn!("could not load saved settings: {error}"); (None, Some("Could not load saved settings.".to_string())) }
        };
        let (status, stats) = platform.bridge_state();
        let mut app = Self {
            platform, screens: vec![Screen::Home], config, status, stats, busy: false, action_error: None,
            toast: None, toast_generation: 0, insets: Insets::default(), scale: 1.0, permission_wait: None, permission_target: Screen::RouterSetup, phones: Default::default(),
            settings_summary: String::new(), home_wifi: HomeWifi::default(), advanced: Advanced::default(),
            setup: Setup::default(), diagnostics: Diagnostics::default(),
        };
        let task = match load_error { Some(text) => app.say(text), None => Task::none() };
        (app, task)
    }

    pub fn screen(&self) -> Screen { *self.screens.last().unwrap_or(&Screen::Home) }
    pub fn is_on(&self) -> bool { matches!(self.status.state, BridgeState::Connected | BridgeState::Error) }
    pub fn error_text(&self) -> Option<String> { self.status.error.clone().or_else(|| self.action_error.clone()) }
    pub fn can_toggle(&self) -> bool { !self.busy && self.status.state != BridgeState::Connecting }

    /// Shows a toast for a few seconds.
    pub fn say(&mut self, text: impl Into<String>) -> Task<Message> { self.say_with(text, None) }

    pub fn say_with(&mut self, text: impl Into<String>, action: Option<(String, Message)>) -> Task<Message> {
        self.toast = Some(Toast { text: text.into(), action });
        self.toast_generation += 1;
        let generation = self.toast_generation;
        Task::perform(async move { tokio::time::sleep(Duration::from_secs(5)).await; generation }, Message::ToastExpired)
    }

    pub fn push(&mut self, screen: Screen) { self.permission_wait = None; self.screens.push(screen); }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => self.tick(),
            Message::Insets(insets) => { self.insets = insets; Task::none() }
            Message::Scale(scale) => { self.scale = scale; Task::none() }
            Message::ToastExpired(generation) => {
                if generation == self.toast_generation { self.toast = None; }
                Task::none()
            }
            Message::Back => self.back(),
            Message::OpenSettings => { self.settings_summary = self.router_summary(); self.push(Screen::Settings); Task::none() }
            Message::OpenHomeWifi => self.open_home_wifi(),
            Message::OpenAdvanced => { self.open_advanced(); Task::none() }
            Message::OpenDiagnostics => { self.diagnostics = Diagnostics::default(); self.push(Screen::Diagnostics); Task::none() }
            Message::StartRouterSetup => self.start_router_setup(),
            Message::OpenPhones => self.start_gated(Screen::Phones),
            Message::Connect => self.connect(),
            Message::Disconnect => self.disconnect(),
            Message::BridgeDone(connecting, result) => self.bridge_done(connecting, result),
            Message::OpenWifiSettings => { self.platform.open_wifi_settings(); Task::none() }
            Message::OpenAppSettings => { self.platform.open_app_settings(); Task::none() }
            Message::Saved(config) => { self.config = Some(*config); Task::none() }
            other => self.update_screens(other),
        }
    }

    fn update_screens(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::HomeWifiInput(_) | Message::SaveHomeWifi | Message::RequestWifiPermission => self.update_home_wifi(message),
            Message::AdvInput(..) | Message::ToggleReveal | Message::Generate | Message::CopyPublicKey | Message::SaveAdvanced
            | Message::TestConnection | Message::TestDone(_) | Message::PasteOpen | Message::PasteInput(_) | Message::PasteUse
            | Message::PasteCancel | Message::OverwriteKeys(_) => self.update_advanced(message),
            Message::CheckCellular | Message::CellularDone(_) | Message::BatterySettings => self.update_diagnostics(message),
            Message::PhLogin(..) | Message::PhReveal | Message::PhLoad | Message::PhStarted(..) | Message::PhPoll | Message::PhSnapshot(..)
            | Message::PhTrust(_) | Message::PhEdit(_) | Message::PhName(_) | Message::PhMove(..) | Message::PhDrop(..) | Message::PhEditCancel
            | Message::PhSave | Message::PhRepair(_) | Message::PhAddThisDevice => self.update_phones(message),
            _ => self.update_setup(message),
        }
    }

    /// The Settings list shows the saved router and home networks: recompute when it is shown again.
    pub fn refresh_settings_summary(&mut self) {
        if self.screen() == Screen::Settings { self.settings_summary = self.router_summary(); }
    }

    fn router_summary(&self) -> String {
        let Some(config) = &self.config else { return "Not set up".into() };
        let host = config.endpoint.rsplit_once(':').map_or(config.endpoint.as_str(), |(h, _)| h);
        let names = self.platform.home_wifi().unwrap_or_default();
        if names.is_empty() { format!("Set up · {host}") } else { format!("Set up · {host} · home: {names}") }
    }

    fn tick(&mut self) -> Task<Message> {
        let (status, stats) = self.platform.bridge_state();
        // A start or stop in flight owns the state; do not fight it.
        if !self.busy { self.status = status; }
        self.stats = stats;
        if let Some(waited) = self.permission_wait {
            match self.platform.wifi_permission().as_deref() {
                None | Some("ready") => { self.permission_wait = None; self.open_gated_screen(); }
                Some(missing) if waited + 1 >= PERMISSION_TICKS => {
                    self.permission_wait = None;
                    let missing = missing.to_string();
                    return self.say_with(missing, Some(("Open app settings".into(), Message::OpenAppSettings)));
                }
                Some(_) => self.permission_wait = Some(waited + 1),
            }
        }
        if self.screen() == Screen::Diagnostics { self.diagnostics.refresh(self.platform.as_ref()); }
        Task::none()
    }

    fn back(&mut self) -> Task<Message> {
        // Leaving cancels a pending wait for the Wi-Fi permission.
        self.permission_wait = None;
        match self.screen() {
            Screen::Home => { iced_android::move_to_background(); Task::none() }
            Screen::RouterSetup => self.leave_setup(),
            Screen::Phones => self.leave_phones(),
            Screen::Advanced if self.advanced.paste.is_some() || self.advanced.confirm_overwrite.is_some() => {
                self.advanced.paste = None; self.advanced.confirm_overwrite = None; Task::none()
            }
            _ => { self.screens.pop(); self.refresh_settings_summary(); Task::none() }
        }
    }

    fn connect(&mut self) -> Task<Message> {
        let Some(config) = self.config.clone() else {
            self.action_error = Some("No configuration saved yet.".into());
            return Task::none();
        };
        self.busy = true;
        self.action_error = None;
        self.status = BridgeStatus { state: BridgeState::Connecting, error: None };
        let platform = self.platform.clone();
        blocking(move || platform.bridge_start(&config), |r| Message::BridgeDone(true, r))
    }

    fn disconnect(&mut self) -> Task<Message> {
        self.busy = true;
        self.action_error = None;
        let platform = self.platform.clone();
        blocking(move || platform.bridge_stop(), |r| Message::BridgeDone(false, r))
    }

    fn bridge_done(&mut self, connecting: bool, result: Result<(), String>) -> Task<Message> {
        self.busy = false;
        if let Err(error) = result {
            self.action_error = Some(format!("Could not {}: {error}", if connecting { "connect" } else { "disconnect" }));
        }
        let (status, stats) = self.platform.bridge_state();
        self.status = status;
        self.stats = stats;
        Task::none()
    }

    /// Opens what the person asked for once the router's Wi-Fi may be used.
    fn open_gated_screen(&mut self) {
        match self.permission_target { Screen::Phones => self.open_phones_screen(), _ => self.open_setup_screen() }
    }

    fn start_router_setup(&mut self) -> Task<Message> { self.start_gated(Screen::RouterSetup) }

    pub fn start_gated(&mut self, target: Screen) -> Task<Message> {
        self.permission_target = target;
        if self.status.state != BridgeState::Idle {
            return self.say(if target == Screen::Phones { "Disconnect the bridge before managing router phones." } else { "Disconnect the bridge before router setup." });
        }
        match self.platform.wifi_permission().as_deref() {
            None | Some("ready") => { self.open_gated_screen(); Task::none() }
            Some(_) => { self.platform.request_wifi_permission(); self.permission_wait = Some(0); Task::none() }
        }
    }
}
