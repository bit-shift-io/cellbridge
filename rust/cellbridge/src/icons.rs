//! Material Icons glyphs the app draws. The font in `assets/` names each glyph
//! `<icon>_baseline`, and its code points are not the usual Material ones, so
//! these come from its own cmap (shared with qlaunch and pige).
pub const FONT: iced::Font = iced::Font::with_name("Material Icons");
pub const ARROW_BACK: char = '\u{e092}';
pub const VISIBILITY: char = '\u{e6bd}';
pub const VISIBILITY_OFF: char = '\u{e6be}';
pub const CHEVRON_RIGHT: char = '\u{e15f}';

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glyphs_are_the_ones_the_shared_font_maps() {
        assert_eq!([ARROW_BACK, VISIBILITY, VISIBILITY_OFF, CHEVRON_RIGHT], ['\u{e092}', '\u{e6bd}', '\u{e6be}', '\u{e15f}']);
    }
}
