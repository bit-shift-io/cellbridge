use crate::theme::{self, TextRole};
use iced::Element;

/// A busy marker. Plain text keeps it dependency-free and readable.
pub fn spinner<'a, M: 'a>() -> Element<'a, M> {
    let palette = theme::active();
    super::styled_text("Working…", palette.role(TextRole::BodyMedium), palette.on_surface_variant)
}
