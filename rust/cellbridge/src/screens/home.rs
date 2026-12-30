use super::page_with;
use crate::app::App;
use crate::components::{ButtonVariant, badge, button, card, empty_state, icon_button, icon_label_button, section_card, stat_row, styled_text};
use crate::icons;
use crate::message::Message;
use crate::theme::{self, TextRole};
use cellbridge_core::format::{format_bytes, format_mbps};
use cellbridge_core::BridgeState;
use iced::widget::{column, container, row};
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
        empty_state(icons::ROUTER, "Set up your router", "Join the router’s Wi-Fi, then let this phone set it up. It takes about a minute.", vec![
            icon_label_button(icons::ROUTER, "Set up router", ButtonVariant::Filled, Some(Message::StartRouterSetup)),
            button("Other ways to set up", ButtonVariant::Outlined, Message::OpenAdvanced),
        ])
    }

    fn home_card(&self) -> Element<'_, Message> {
        let palette = theme::active();
        let mut status = column![row![
            badge(icons::VPN_LOCK),
            column![
                styled_text(state_label(self.status.state), palette.role(TextRole::TitleLarge), palette.on_surface),
                super::muted(if self.is_on() { "Sharing the phone’s mobile data with the router" } else { "Not sharing mobile data" }),
            ].spacing(palette.space.xxs).width(Fill),
        ].spacing(palette.space.md).align_y(iced::Alignment::Center)].spacing(palette.space.md);
        if let Some(raw) = self.error_text() { status = status.push(self.error_block(raw)); }
        let (glyph, label, message) = if self.is_on() { (icons::LINK_OFF, "Disconnect", Message::Disconnect) } else { (icons::LINK, "Connect", Message::Connect) };
        status = status.push(icon_label_button(glyph, label, ButtonVariant::Filled, self.can_toggle().then_some(message)));
        let s = &self.stats;
        column![
            card(status),
            section_card("Traffic", column![
                stat_row(icons::DOWNLOAD, "Download", format_bytes(s.rx_bytes)),
                stat_row(icons::UPLOAD, "Upload", format_bytes(s.tx_bytes)),
                stat_row(icons::ARROW_DOWN, "Down", format!("{} Mbps", format_mbps(s.rx_bytes_per_sec))),
                stat_row(icons::ARROW_UP, "Up", format!("{} Mbps", format_mbps(s.tx_bytes_per_sec))),
                stat_row(icons::SYNC_ALT, "Active flows", s.active_flows.to_string()),
            ].spacing(palette.space.xxs)),
        ].spacing(palette.space.md).into()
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

