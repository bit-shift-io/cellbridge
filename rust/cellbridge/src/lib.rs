//! The CellBridge app: an iced shell over `cellbridge_core`. The core decides;
//! the screens render and send what the person did.

pub mod components;
pub mod icons;
pub mod theme;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: iced_android::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_tag("cellbridge").with_max_level(log::LevelFilter::Info));
    iced_android::init(app);
    if let Err(error) = run() {
        log::error!("iced failed: {error}");
    }
}

pub fn run() -> iced::Result {
    Ok(())
}
