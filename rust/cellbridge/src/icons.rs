//! Material Icons glyphs the app draws. The font in `assets/` names each glyph
//! `<icon>_baseline`, and its code points are not the usual Material ones, so
//! these come from its own cmap (shared with qlaunch and pige).
pub const FONT: iced::Font = iced::Font::with_name("Material Icons");
pub const ARROW_BACK: char = '\u{e092}';
pub const VISIBILITY: char = '\u{e6bd}';
pub const VISIBILITY_OFF: char = '\u{e6be}';
pub const CHEVRON_RIGHT: char = '\u{e15f}';
pub const SETTINGS: char = '\u{e57f}';
pub const ROUTER: char = '\u{e542}';
pub const WIFI: char = '\u{e6e7}';
pub const TUNE: char = '\u{e683}';
pub const MONITOR_HEART: char = '\u{f053d}';
pub const VPN_LOCK: char = '\u{e6c8}';
pub const LINK: char = '\u{e380}';
pub const LINK_OFF: char = '\u{e381}';
pub const CONTENT_PASTE: char = '\u{e192}';
pub const VPN_KEY: char = '\u{e6c7}';
pub const CONTENT_COPY: char = '\u{e190}';
pub const NETWORK_CHECK: char = '\u{e424}';
pub const RADIO_CHECKED: char = '\u{e503}';
pub const RADIO_UNCHECKED: char = '\u{e504}';
pub const DRAG_HANDLE: char = '\u{e206}';
pub const ARROW_UP: char = '\u{e0a0}';
pub const ARROW_DOWN: char = '\u{e097}';
pub const SMARTPHONE: char = '\u{e5c6}';
pub const EDIT: char = '\u{e21a}';
pub const BUILD: char = '\u{e116}';
pub const SIGNAL_CELLULAR: char = '\u{e5a7}';
pub const ADD_CIRCLE: char = '\u{e04f}';
pub const LOCATION_ON: char = '\u{e3ab}';
pub const BATTERY: char = '\u{e0d1}';
pub const SPEED: char = '\u{e5e0}';
pub const SYNC_ALT: char = '\u{e630}';
pub const DOWNLOAD: char = '\u{e201}';
pub const UPLOAD: char = '\u{e695}';
pub const WARNING: char = '\u{e6cb}';

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glyphs_are_the_ones_the_shared_font_maps() {
        assert_eq!([ARROW_BACK, VISIBILITY, VISIBILITY_OFF, CHEVRON_RIGHT, SETTINGS, ROUTER, WIFI, TUNE, MONITOR_HEART, VPN_LOCK, LINK, LINK_OFF],
            ['\u{e092}', '\u{e6bd}', '\u{e6be}', '\u{e15f}', '\u{e57f}', '\u{e542}', '\u{e6e7}', '\u{e683}', '\u{f053d}', '\u{e6c8}', '\u{e380}', '\u{e381}']);
    }

    #[test]
    fn the_added_glyphs_are_the_ones_the_shared_font_maps() {
        assert_eq!([SMARTPHONE, EDIT, BUILD, SIGNAL_CELLULAR, ADD_CIRCLE, LOCATION_ON, BATTERY, SPEED, SYNC_ALT, DOWNLOAD, UPLOAD, WARNING],
            ['\u{e5c6}', '\u{e21a}', '\u{e116}', '\u{e5a7}', '\u{e04f}', '\u{e3ab}', '\u{e0d1}', '\u{e5e0}', '\u{e630}', '\u{e201}', '\u{e695}', '\u{e6cb}']);
    }
}
