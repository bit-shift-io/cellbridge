//! Turns the raw reason a bridge stopped into words a person can act on.
//! The skin shows these as given; it never decides what an error means.

/// What to tell the user about a bridge error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorHelp {
    /// One short line: what is wrong.
    pub headline: String,
    /// One sentence: what to do about it.
    pub fix: String,
    /// A button the platform may offer, if any: `openWifiSettings`.
    pub action: Option<String>,
    /// The original text, for people who want the technical reason.
    pub detail: String,
}

pub fn explain(raw: Option<&str>) -> ErrorHelp {
    let detail = raw.unwrap_or_default().trim().to_string();
    let lower = detail.to_lowercase();
    let (headline, fix, action) = if lower.contains("home wi-fi") {
        ("Waiting for your home Wi-Fi",
         "Join your router's Wi-Fi on this phone. If the hotspot is on, turn it off first.",
         Some("openWifiSettings"))
    } else if lower.contains("handshake") {
        ("Can't reach the router",
         "Check the router is on and set up for this phone, and that you are on its Wi-Fi.",
         None)
    } else if lower.contains("no configuration") {
        ("Not set up yet", "Set up your router from the home screen first.", None)
    } else {
        ("Needs attention", "Try again. If it keeps happening, check the detail below.", None)
    };
    ErrorHelp { headline: headline.into(), fix: fix.into(), action: action.map(Into::into), detail }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_for_home_wifi_asks_to_join_the_home_network() {
        let help = explain(Some("Waiting for home Wi-Fi"));
        assert_eq!(help.headline, "Waiting for your home Wi-Fi");
        assert_eq!(help.action.as_deref(), Some("openWifiSettings"));
        assert!(help.fix.to_lowercase().contains("hotspot"), "{}", help.fix);
        assert_eq!(help.detail, "Waiting for home Wi-Fi");
    }

    #[test]
    fn a_handshake_timeout_points_at_the_router() {
        let help = explain(Some("No WireGuard handshake within 10s"));
        assert_eq!(help.headline, "Can't reach the router");
        assert!(help.fix.to_lowercase().contains("router"), "{}", help.fix);
        assert_eq!(help.action, None);
    }

    #[test]
    fn no_configuration_asks_to_set_up() {
        let help = explain(Some("No configuration saved yet."));
        assert_eq!(help.headline, "Not set up yet");
        assert_eq!(help.action, None);
    }

    #[test]
    fn unknown_text_needs_attention_and_keeps_the_detail() {
        let help = explain(Some("  boom "));
        assert_eq!(help.headline, "Needs attention");
        assert_eq!(help.detail, "boom");
    }

    #[test]
    fn none_and_empty_need_attention() {
        for raw in [None, Some(""), Some("   ")] {
            let help = explain(raw);
            assert_eq!(help.headline, "Needs attention");
            assert_eq!(help.detail, "");
            assert!(!help.fix.is_empty());
        }
    }
}
