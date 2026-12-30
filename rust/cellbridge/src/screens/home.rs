use super::{gap, page_with};
use crate::app::App;
use crate::components::{ButtonVariant, button, icon, icon_button, icon_label_button, styled_text};
use crate::icons;
use crate::message::Message;
use crate::theme::{self, TextRole};
use cellbridge_core::format::{format_bytes, format_mbps};
use cellbridge_core::BridgeState;
use iced::widget::{column, container, row, space};
use iced::{Element, Fill};

pub fn state_label(state: BridgeState) -> &'static str {
    match state {
        BridgeState::Idle => "Idle",
        BridgeState::Connecting => "Connecting",
        BridgeState::Connected => "Connected",
        BridgeState::Error => "Needs attention",
    }
}

impl App {
    pub fn show_get_started(&self) -> bool { self.config.is_none() && self.status.state == BridgeState::Idle }

    pub fn view_home(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let body = if self.show_get_started() { self.get_started() } else { self.home_card() };
        let settings = icon_button(icons::SETTINGS, Message::OpenSettings);
        let _ = palette;
        page_with(self, "CellBridge", false, vec![settings], body, None)
    }

    fn get_started(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let centered = |e: Element<'static, Message>| container(e).center_x(Fill);
        column![
            centered(icon(icons::ROUTER, 64.0, palette.primary)),
            centered(styled_text("Set up your router", palette.role(TextRole::HeadlineSmall), palette.on_surface)),
            centered(super::muted("Join the router’s Wi-Fi, then let this phone set it up. It takes about a minute.")),
            gap(palette.space.sm),
            centered(icon_label_button(icons::ROUTER, "Set up router", ButtonVariant::Filled, Some(Message::StartRouterSetup))),
            centered(button("Other ways to set up", ButtonVariant::Outlined, Message::OpenAdvanced)),
        ].spacing(palette.space.md).padding([palette.space.xxl, 0.0]).into()
    }

    fn stat<'a>(&self, label: &str, value: String) -> Element<'a, Message> {
        let palette = theme::active();
        row![
            styled_text(label.to_string(), palette.role(TextRole::BodyLarge), palette.on_surface),
            space::horizontal(),
            styled_text(value, palette.role(TextRole::TitleMedium), palette.on_surface),
        ].padding([palette.space.sm, 0.0]).into()
    }

    fn home_card(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let mut card = column![].spacing(palette.space.xs);
        let lock = icon(icons::VPN_LOCK, palette.metrics.icon_size, if self.is_on() { palette.primary } else { palette.on_surface_variant });
        card = card.push(row![lock, styled_text(state_label(self.status.state), palette.role(TextRole::TitleLarge), palette.on_surface)]
            .spacing(palette.space.md).align_y(iced::Alignment::Center));
        if let Some(raw) = self.error_text() { card = card.push(self.error_block(raw)); }
        let s = &self.stats;
        card = card
            .push(self.stat("Download", format_bytes(s.rx_bytes)))
            .push(self.stat("Upload", format_bytes(s.tx_bytes)))
            .push(self.stat("Down", format!("{} Mbps", format_mbps(s.rx_bytes_per_sec))))
            .push(self.stat("Up", format!("{} Mbps", format_mbps(s.tx_bytes_per_sec))))
            .push(self.stat("Active flows", s.active_flows.to_string()));
        let (glyph, label, message) = if self.is_on() { (icons::LINK_OFF, "Disconnect", Message::Disconnect) } else { (icons::LINK, "Connect", Message::Connect) };
        card = card.push(gap(palette.space.md)).push(icon_label_button(glyph, label, ButtonVariant::Filled, self.can_toggle().then_some(message)));
        container(card).padding(palette.space.lg).width(Fill).style(move |_| container::Style {
            background: Some(palette.surface_container.into()), border: iced::border::rounded(palette.radius.lg), ..Default::default()
        }).into()
    }

    /// The reason in plain words from the core, with the raw text beneath.
    fn error_block(&self, raw: String) -> Element<'_, Message> {
        let palette = theme::active();
        let help = cellbridge_core::explain_bridge_error(Some(raw.clone()));
        let mut block = column![
            styled_text(help.headline, palette.role(TextRole::TitleSmall), palette.on_error_container),
            styled_text(help.fix, palette.role(TextRole::BodyMedium), palette.on_error_container),
        ].spacing(palette.space.xs);
        if help.action.as_deref() == Some("openWifiSettings") && self.platform.can_open_wifi_settings() {
            block = block.push(button("Open Wi-Fi settings", ButtonVariant::Text, Message::OpenWifiSettings));
        }
        block = block.push(styled_text(raw, palette.role(TextRole::BodySmall), palette.on_error_container));
        container(block).padding(palette.space.md).width(Fill).style(move |_| container::Style {
            background: Some(palette.error_container.into()), border: iced::border::rounded(palette.radius.md), ..Default::default()
        }).into()
    }
}

