//! The CellBridge app: an iced shell over `cellbridge_core`. The core decides;
//! the screens render and send what the person did.

pub mod app;
pub mod components;
pub mod icons;
pub mod message;
pub mod platform;
pub mod screens;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
pub mod theme;

use app::{App, Screen};
use iced::{Element, Subscription, Theme};
use message::Message;
use std::time::Duration;

// The headless service's JNI entry points live in the core; naming them here keeps
// them in this library's exports.
#[cfg(target_os = "android")]
pub use cellbridge_core::android_jni::*;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: iced_android::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_tag("cellbridge").with_max_level(log::LevelFilter::Info));
    iced_android::init(app);
    if let Err(error) = run() {
        log::error!("iced failed: {error}");
    }
}

impl App {
    pub fn view(&self) -> Element<'_, Message> {
        theme::set_active(theme::palette(true));
        match self.screen() {
            Screen::Home => self.view_home(),
            Screen::Settings => self.view_settings(),
            Screen::HomeWifi => self.view_home_wifi(),
            Screen::Advanced => self.view_advanced(),
            Screen::RouterSetup => self.view_setup(),
            Screen::Phones => self.view_phones(),
            Screen::Diagnostics => self.view_diagnostics(),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::time::every(Duration::from_millis(500)).map(|_| Message::Tick),
            iced_android::insets().map(Message::Insets),
            iced_android::system_scale().map(Message::Scale),
            iced::event::listen_with(|event, _status, _window| match event {
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape | iced::keyboard::key::Named::BrowserBack), .. }) => Some(Message::Back),
                _ => None,
            }),
        ];
        if self.screen() == Screen::RouterSetup && self.setup.is_busy() {
            subs.push(iced::time::every(Duration::from_millis(400)).map(|_| Message::RsPoll));
        }
        if self.screen() == Screen::Phones && self.phones.is_busy() {
            subs.push(iced::time::every(Duration::from_millis(400)).map(|_| Message::PhPoll));
        }
        Subscription::batch(subs)
    }
}

pub fn run() -> iced::Result {
    iced_android::set_system_bars_dark(true);
    let platform = platform::current();
    let mut app = iced::application(move || App::new(platform.clone()), App::update, App::view)
        .title(|_: &App| "CellBridge".to_string())
        .subscription(App::subscription)
        .theme(|_: &App| Theme::Dark)
        .style(|_: &App, _| iced::theme::Style { background_color: theme::palette(true).background, text_color: theme::palette(true).on_surface })
        .scale_factor(|app: &App| app.scale)
        .default_font(iced_android::DEFAULT_FONT);
    #[cfg(target_os = "linux")]
    {
        // The desktop entry's StartWMClass matches this.
        app = app.window(iced::window::Settings {
            platform_specific: iced::window::settings::PlatformSpecific { application_id: "dev.cellbridge.cellbridge".into(), ..Default::default() },
            ..Default::default()
        });
    }
    for font in iced_android::fonts() {
        app = app.font(font);
    }
    app = app.font(include_bytes!("../assets/MaterialIcons-Regular.otf").as_slice());
    app.run()
}
