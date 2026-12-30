//! `update` tests against a scripted platform.

use crate::app::{App, Screen};
use crate::message::{Field, LoginField, Message, Started};
use crate::screens::home::state_label;
use crate::platform::Platform;
use crate::test_support::{Fake, KEY, PEER};
use cellbridge_core::BridgeState;
use std::sync::Arc;

fn app(fake: Fake) -> (App, Arc<Fake>) {
    let fake = Arc::new(fake);
    let (app, _) = App::new(fake.clone());
    (app, fake)
}

fn run(app: &mut App, message: Message) { let _ = app.update(message); }

#[test]
fn starts_on_get_started_without_a_config_and_on_the_card_with_one() {
    let (a, _) = app(Fake::new());
    assert!(a.show_get_started());
    let (a, _) = app(Fake::with_config());
    assert!(!a.show_get_started());
}

#[test]
fn the_error_state_reads_needs_attention() {
    assert_eq!(state_label(BridgeState::Error), "Needs attention");
    assert_eq!(state_label(BridgeState::Idle), "Idle");
}

#[test]
fn connect_shows_connecting_and_blocks_a_second_press() {
    let (mut a, _) = app(Fake::with_config());
    run(&mut a, Message::Connect);
    assert_eq!(a.status.state, BridgeState::Connecting);
    assert!(a.busy && !a.can_toggle());
}

#[test]
fn a_failed_start_keeps_the_reason() {
    let (mut a, _) = app(Fake::with_config());
    run(&mut a, Message::Connect);
    run(&mut a, Message::BridgeDone(true, Err("boom".into())));
    assert!(!a.busy);
    assert_eq!(a.error_text().as_deref(), Some("Could not connect: boom"));
}

#[test]
fn connecting_with_nothing_saved_says_so() {
    let (mut a, _) = app(Fake::new());
    run(&mut a, Message::Connect);
    assert_eq!(a.error_text().as_deref(), Some("No configuration saved yet."));
}

#[test]
fn a_wifi_error_gets_plain_words_and_the_raw_text_is_kept() {
    let help = cellbridge_core::explain_bridge_error(Some("Waiting for home Wi-Fi".into()));
    assert_eq!(help.action.as_deref(), Some("openWifiSettings"));
    assert_eq!(help.detail, "Waiting for home Wi-Fi");
    // Unknown and empty text still produce something to show.
    for raw in [Some("zzz unknown".to_string()), Some(String::new()), None] {
        assert!(!cellbridge_core::explain_bridge_error(raw).headline.is_empty());
    }
}

#[test]
fn view_builds_for_every_screen_and_error_state() {
    let (mut a, fake) = app(Fake::with_config());
    fake.set_state(BridgeState::Error, Some("weird unknown failure"));
    run(&mut a, Message::Tick);
    let _ = a.view();
    for screen in [Screen::Settings, Screen::HomeWifi, Screen::Advanced, Screen::Diagnostics] {
        a.screens = vec![Screen::Home, screen];
        let _ = a.view();
    }
    run(&mut a, Message::OpenAdvanced);
    let _ = a.view();
}

#[test]
fn the_tick_follows_the_service() {
    let (mut a, fake) = app(Fake::with_config());
    fake.set_state(BridgeState::Connected, None);
    run(&mut a, Message::Tick);
    assert!(a.is_on());
}

#[test]
fn settings_hides_diagnostics_without_a_platform_report() {
    let (mut a, fake) = app(Fake::with_config());
    assert!(fake.diagnostics_json_for_test().is_none());
    run(&mut a, Message::OpenSettings);
    assert_eq!(a.screen(), Screen::Settings);
    assert!(a.settings_summary.starts_with("Set up · 192.168.1.1"));
    assert!(a.settings_summary.contains("home: spud*"));
    let _ = a.view();
}

#[test]
fn the_router_row_says_not_set_up_without_a_config() {
    let (mut a, _) = app(Fake::new());
    run(&mut a, Message::OpenSettings);
    assert_eq!(a.settings_summary, "Not set up");
}

#[test]
fn saving_home_wifi_leaves_the_config_alone_and_an_empty_value_is_allowed() {
    let (mut a, fake) = app(Fake::with_config());
    run(&mut a, Message::OpenHomeWifi);
    run(&mut a, Message::HomeWifiInput(String::new()));
    run(&mut a, Message::SaveHomeWifi);
    assert!(fake.called("save_home_wifi:"));
    assert!(!fake.called("save_config"));
    assert_eq!(a.screen(), Screen::Home);
}

#[test]
fn the_permission_block_is_absent_on_desktop() {
    let (mut a, fake) = app(Fake::with_config());
    assert!(fake.wifi_permission_for_test().is_none());
    run(&mut a, Message::OpenHomeWifi);
    let _ = a.view();
}

#[test]
fn router_setup_asks_for_the_permission_then_opens_when_it_is_granted() {
    let fake = Fake::with_config();
    *fake.permission.lock().unwrap() = Some("Grant precise location".into());
    let (mut a, fake) = app(fake);
    run(&mut a, Message::StartRouterSetup);
    assert!(fake.called("request_wifi_permission") && a.permission_wait.is_some());
    assert_eq!(a.screen(), Screen::Home);
    *fake.permission.lock().unwrap() = Some("ready".into());
    run(&mut a, Message::Tick);
    assert_eq!(a.screen(), Screen::RouterSetup);
    assert_eq!(a.setup.host, "192.168.8.1", "the platform's gateway fills the address");
}

#[test]
fn router_setup_refuses_while_the_bridge_runs() {
    let (mut a, fake) = app(Fake::with_config());
    fake.set_state(BridgeState::Connected, None);
    run(&mut a, Message::Tick);
    run(&mut a, Message::StartRouterSetup);
    assert_eq!(a.screen(), Screen::Home);
    assert_eq!(a.toast.as_ref().unwrap().text, "Disconnect the bridge before router setup.");
}

#[test]
fn advanced_rejects_invalid_fields_with_the_core_messages_and_saves_nothing() {
    let (mut a, fake) = app(Fake::new());
    run(&mut a, Message::OpenAdvanced);
    run(&mut a, Message::SaveAdvanced);
    assert!(!fake.called("save_config"));
    assert_eq!(a.advanced.errors()[0].as_deref(), Some("Private key is required."));
    assert_eq!(a.screen(), Screen::Advanced);
}

#[test]
fn generate_fills_the_private_and_public_keys() {
    let (mut a, _) = app(Fake::new());
    run(&mut a, Message::OpenAdvanced);
    run(&mut a, Message::Generate);
    assert_eq!(a.advanced.private_key.len(), 44);
    assert_eq!(a.advanced.public_key.len(), 44);
}

#[test]
fn a_valid_form_saves_and_leaves_the_home_wifi_names_to_the_store() {
    let (mut a, fake) = app(Fake::new());
    run(&mut a, Message::OpenAdvanced);
    for (field, text) in [(Field::PrivateKey, KEY), (Field::Address, "10.7.0.2/24"), (Field::PeerKey, PEER), (Field::Endpoint, "192.168.1.1:51820")] {
        run(&mut a, Message::AdvInput(field, text.into()));
    }
    run(&mut a, Message::SaveAdvanced);
    assert!(fake.called("save_config"));
    assert!(!fake.called("save_home_wifi"));
    assert!(a.config.is_some());
}

const SETUP: &str = r#"CELLBRIDGE1:{"address":"10.10.10.2/24","peerPublicKey":"BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=","endpoint":"192.168.8.1:51820","mtu":1420,"phonePublicKey":"DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD="}"#;

#[test]
fn pasted_setup_fills_the_form_and_warns_about_a_different_phone_key() {
    let (mut a, _) = app(Fake::with_config());
    run(&mut a, Message::OpenAdvanced);
    run(&mut a, Message::PasteOpen);
    run(&mut a, Message::PasteInput(SETUP.into()));
    run(&mut a, Message::PasteUse);
    assert_eq!(a.advanced.endpoint, "192.168.8.1:51820");
    assert!(a.toast.as_ref().unwrap().text.contains("different phone key"));
}

#[test]
fn pasting_something_else_is_refused_without_changes() {
    let (mut a, _) = app(Fake::with_config());
    run(&mut a, Message::OpenAdvanced);
    run(&mut a, Message::PasteOpen);
    run(&mut a, Message::PasteInput("hello".into()));
    run(&mut a, Message::PasteUse);
    assert_eq!(a.advanced.endpoint, "192.168.1.1:51820");
    assert_eq!(a.toast.as_ref().unwrap().text, "That is not a CellBridge setup code.");
}

fn setup_screen(fake: Fake) -> (App, Arc<Fake>) {
    let (mut a, fake) = app(fake);
    run(&mut a, Message::StartRouterSetup);
    assert_eq!(a.screen(), Screen::RouterSetup);
    run(&mut a, Message::Login(LoginField::Password, "pw".into()));
    (a, fake)
}

fn snapshot(a: &mut App, fake: &Fake, json: &str) {
    *fake.snapshot.lock().unwrap() = json.into();
    let generation = a.setup.generation;
    run(a, Message::RsSnapshot(generation, json.into()));
}

#[test]
fn the_login_is_checked_before_anything_starts() {
    let (mut a, fake) = app(Fake::with_config());
    run(&mut a, Message::StartRouterSetup);
    run(&mut a, Message::RsStart);
    assert!(a.setup.show_errors && !a.setup.starting);
    assert!(!fake.called("router_setup_start"));
}

#[test]
fn a_host_key_is_shown_and_pinned_before_the_password_is_sent() {
    let (mut a, fake) = setup_screen(Fake::with_config());
    a.setup.stage = "connecting".into();
    snapshot(&mut a, &fake, r#"{"state":"hostKey","logs":[],"fingerprint":"SHA256:abc"}"#);
    assert_eq!(a.setup.fingerprint.as_deref(), Some("SHA256:abc"));
    run(&mut a, Message::RsTrust(true));
    assert_eq!(fake.pins.lock().unwrap().first().unwrap().1, "SHA256:abc");
    assert!(a.setup.starting, "trusting retries the setup");
}

#[test]
fn refusing_the_host_key_cancels_and_clears_the_login() {
    let (mut a, fake) = setup_screen(Fake::with_config());
    a.setup.stage = "connecting".into();
    snapshot(&mut a, &fake, r#"{"state":"hostKey","logs":[],"fingerprint":"SHA256:abc"}"#);
    run(&mut a, Message::RsTrust(false));
    assert!(fake.called("router_setup_cancel"));
    assert!(a.setup.password.is_empty());
    assert_eq!(a.setup.stage, "idle");
}

const OFFER: &str = r#"{"state":"choosePhone","logs":[],"phoneOptions":{"defaultChoice":"wg1","full":false,"limit":8,"options":[
 {"choice":"new","label":"","enabled":true,"suggestedPriority":2},
 {"choice":"wg1","label":"Pixel","enabled":true,"priority":1,"suggestedPriority":1,"handshakeAgeSeconds":7200}]}}"#;

#[test]
fn choosing_a_phone_takes_the_cores_default_and_priority() {
    let (mut a, fake) = setup_screen(Fake::with_config());
    a.setup.stage = "listingPhones".into();
    snapshot(&mut a, &fake, OFFER);
    assert_eq!(a.setup.choice, "wg1");
    assert_eq!(a.setup.offer.as_ref().unwrap().options.len(), 2);
    run(&mut a, Message::RsChoice("new".into()));
    assert_eq!(a.setup.priority, 2);
    let _ = a.view();
}

#[test]
fn last_seen_reads_in_plain_words() {
    use crate::screens::router_setup::last_seen;
    assert_eq!(last_seen(None), "never connected");
    assert_eq!(last_seen(Some(30)), "connected just now");
    assert_eq!(last_seen(Some(7200)), "last connected 2 h ago");
    assert_eq!(last_seen(Some(86400)), "last connected 1 day ago");
    assert_eq!(last_seen(Some(172800)), "last connected 2 days ago");
}

fn started(a: &mut App, public: &str) {
    let generation = a.setup.generation;
    run(a, Message::RsStarted(generation, Ok(Started { private_key: KEY.into(), public_key: public.into() })));
}

#[test]
fn success_saves_the_config_and_returns_home_with_a_message() {
    let (mut a, fake) = setup_screen(Fake::new());
    a.setup.generation += 1;
    started(&mut a, "DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD=");
    let result = r#"{"address":"10.10.10.2/24","peerPublicKey":"BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=","endpoint":"192.168.8.1:51820","mtu":1420,"phonePublicKey":"DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD="}"#;
    snapshot(&mut a, &fake, &format!(r#"{{"state":"success","logs":[],"result":{result}}}"#));
    assert!(fake.called("save_config"));
    assert!(a.setup.saved.is_some() && a.setup.password.is_empty());
    run(&mut a, Message::RsFinish);
    assert_eq!(a.screen(), Screen::Home);
    assert!(a.config.is_some());
    assert_eq!(a.toast.as_ref().unwrap().text, "Router set up");
}

#[test]
fn a_result_for_a_different_phone_is_refused() {
    let (mut a, fake) = setup_screen(Fake::new());
    started(&mut a, "EEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEE=");
    let result = r#"{"address":"10.10.10.2/24","peerPublicKey":"BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=","endpoint":"192.168.8.1:51820","mtu":1420,"phonePublicKey":"DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD="}"#;
    snapshot(&mut a, &fake, &format!(r#"{{"state":"success","logs":[],"result":{result}}}"#));
    assert!(!fake.called("save_config"));
    assert_eq!(a.setup.stage, "error");
}

#[test]
fn an_error_clears_the_password_and_unknown_text_still_renders() {
    let (mut a, fake) = setup_screen(Fake::with_config());
    a.setup.stage = "connecting".into();
    snapshot(&mut a, &fake, r#"{"state":"error","logs":["x"],"error":"some new failure"}"#);
    assert!(a.setup.password.is_empty());
    let _ = a.view();
    snapshot(&mut a, &fake, "not json at all");
    assert_eq!(a.setup.stage, "error");
    let _ = a.view();
}

#[test]
fn a_stale_snapshot_from_an_earlier_attempt_is_ignored() {
    let (mut a, _) = setup_screen(Fake::with_config());
    let old = a.setup.generation;
    a.setup.generation += 1;
    run(&mut a, Message::RsSnapshot(old, r#"{"state":"error","logs":[]}"#.into()));
    assert_ne!(a.setup.stage, "error");
}

#[test]
fn leaving_setup_cancels_the_job() {
    let (mut a, fake) = setup_screen(Fake::with_config());
    run(&mut a, Message::Back);
    assert!(fake.called("router_setup_cancel"));
    assert_eq!(a.screen(), Screen::Home);
    assert!(a.setup.password.is_empty());
}

#[test]
fn toasts_clear_only_when_their_own_timer_fires() {
    let (mut a, _) = app(Fake::with_config());
    let _ = a.say("one");
    let first = a.toast_generation;
    let _ = a.say("two");
    run(&mut a, Message::ToastExpired(first));
    assert!(a.toast.is_some());
    let latest = a.toast_generation;
    run(&mut a, Message::ToastExpired(latest));
    assert!(a.toast.is_none());
}

#[test]
fn a_denied_permission_stops_before_setup_opens_and_offers_app_settings() {
    let fake = Fake::with_config();
    *fake.permission.lock().unwrap() = Some("Grant precise location permission".into());
    let (mut a, _) = app(fake);
    run(&mut a, Message::StartRouterSetup);
    for _ in 0..60 { run(&mut a, Message::Tick); }
    assert_eq!(a.screen(), Screen::Home);
    assert!(a.permission_wait.is_none());
    let toast = a.toast.as_ref().unwrap();
    assert_eq!(toast.text, "Grant precise location permission");
    assert_eq!(toast.action.as_ref().unwrap().0, "Open app settings");
}

#[test]
fn router_setup_from_advanced_also_needs_the_permission_and_refreshes_the_form() {
    let fake = Fake::with_config();
    *fake.permission.lock().unwrap() = Some("missing".into());
    let (mut a, fake) = app(fake);
    run(&mut a, Message::OpenAdvanced);
    run(&mut a, Message::StartRouterSetup);
    assert_eq!(a.screen(), Screen::Advanced, "not opened until allowed");
    *fake.permission.lock().unwrap() = Some("ready".into());
    run(&mut a, Message::Tick);
    assert_eq!(a.screen(), Screen::RouterSetup);
    a.setup.saved = Some(crate::test_support::config());
    a.setup.private_key = Some(KEY.into());
    run(&mut a, Message::RsFinish);
    assert_eq!(a.screen(), Screen::Advanced);
    assert_eq!(a.advanced.endpoint, "192.168.1.1:51820");
}

#[test]
fn cancelling_setup_with_nothing_saved_leaves_the_get_started_view() {
    let (mut a, _) = app(Fake::new());
    run(&mut a, Message::StartRouterSetup);
    run(&mut a, Message::RsFinish);
    assert_eq!(a.screen(), Screen::Home);
    assert!(a.show_get_started());
}

#[test]
fn the_form_refuses_to_save_while_the_bridge_runs() {
    let (mut a, fake) = app(Fake::with_config());
    run(&mut a, Message::OpenAdvanced);
    fake.set_state(BridgeState::Connected, None);
    run(&mut a, Message::Tick);
    run(&mut a, Message::SaveAdvanced);
    assert!(!fake.called("save_config"));
    assert_eq!(a.toast.as_ref().unwrap().text, "Disconnect the bridge before editing the configuration.");
}

#[test]
fn a_test_result_for_an_older_form_is_dropped_and_a_new_edit_clears_a_shown_one() {
    let (mut a, _) = app(Fake::with_config());
    run(&mut a, Message::OpenAdvanced);
    run(&mut a, Message::TestConnection);
    assert!(a.advanced.testing);
    run(&mut a, Message::AdvInput(Field::Endpoint, "10.0.0.1:51820".into()));
    run(&mut a, Message::TestDone(Ok(())));
    assert!(a.advanced.test_result.is_none() && !a.advanced.testing);
    run(&mut a, Message::TestConnection);
    run(&mut a, Message::TestDone(Ok(())));
    assert!(a.advanced.test_result.as_deref().unwrap().starts_with("Authenticated"));
    run(&mut a, Message::AdvInput(Field::Mtu, "1400".into()));
    assert!(a.advanced.test_result.is_none());
}

#[test]
fn a_malformed_private_key_gets_a_neutral_hint_and_a_good_one_derives_the_public_key() {
    let (mut a, _) = app(Fake::new());
    run(&mut a, Message::OpenAdvanced);
    run(&mut a, Message::AdvInput(Field::PrivateKey, "junk".into()));
    assert_eq!(a.advanced.hint, "Enter a valid private key to see its public key.");
    assert!(a.advanced.public_key.is_empty());
    // RFC 7748 test vector: this private key has a well-known public key.
    run(&mut a, Message::AdvInput(Field::PrivateKey, "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=".into()));
    assert_eq!(a.advanced.public_key, "hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo=");
    assert_eq!(a.advanced.hint, "Add this as the peer on your router.");
}

fn pasted_with_private(private: &str, public: &str) -> String {
    format!(r#"CELLBRIDGE1:{{"address":"10.10.10.2/24","peerPublicKey":"{PEER}","endpoint":"192.168.8.1:51820","mtu":1420,"phonePublicKey":"{public}","phonePrivateKey":"{private}"}}"#)
}

#[test]
fn pasted_setup_with_a_phone_key_fills_it_asks_before_replacing_a_different_one_and_not_for_the_same() {
    let pair = cellbridge_core::generate_keypair();
    let text = pasted_with_private(&pair.private_key, &pair.public_key);
    // No key yet: loaded straight in.
    let (mut a, _) = app(Fake::new());
    run(&mut a, Message::OpenAdvanced);
    run(&mut a, Message::PasteOpen);
    run(&mut a, Message::PasteInput(text.clone()));
    run(&mut a, Message::PasteUse);
    assert_eq!(a.advanced.private_key, pair.private_key);
    assert_eq!(a.advanced.public_key, pair.public_key);
    // The same key again: no question.
    run(&mut a, Message::PasteOpen);
    run(&mut a, Message::PasteInput(text.clone()));
    run(&mut a, Message::PasteUse);
    assert!(a.advanced.confirm_overwrite.is_none());
    // A different key: asks, and No keeps the current one.
    a.advanced.private_key = KEY.into();
    run(&mut a, Message::PasteOpen);
    run(&mut a, Message::PasteInput(text));
    run(&mut a, Message::PasteUse);
    assert!(a.advanced.confirm_overwrite.is_some());
    run(&mut a, Message::OverwriteKeys(false));
    assert_eq!(a.advanced.private_key, KEY);
    let _ = a.view();
}

#[test]
fn a_pair_that_does_not_match_is_refused() {
    let pair = cellbridge_core::generate_keypair();
    let other = cellbridge_core::generate_keypair();
    let (mut a, _) = app(Fake::new());
    run(&mut a, Message::OpenAdvanced);
    run(&mut a, Message::PasteOpen);
    run(&mut a, Message::PasteInput(pasted_with_private(&pair.private_key, &other.public_key)));
    run(&mut a, Message::PasteUse);
    assert!(a.advanced.private_key.is_empty());
    assert_eq!(a.toast.as_ref().unwrap().text, "That is not a CellBridge setup code.");
}

#[test]
fn begin_keeps_the_same_identity_on_retry_and_sends_the_address_apart_from_the_request() {
    use crate::screens::router_setup::{BeginInput, begin};
    let fake = Fake::new();
    let input = |existing: Option<String>, choice: Option<&str>| BeginInput {
        host: "192.168.8.1".into(), port: 22, username: "root".into(), password: "pw".into(), priority: 3,
        choice: choice.map(str::to_string), existing_key: existing,
    };
    let first = begin(&fake, input(None, None)).unwrap();
    assert_eq!(fake.identity().unwrap(), first.private_key, "saved before the router is touched");
    let again = begin(&fake, input(Some(first.private_key.clone()), None)).unwrap();
    assert_eq!(again.public_key, first.public_key, "a retry reuses this phone");
    // The identity saved earlier is reused even with no key in hand (an app restart).
    let restarted = begin(&fake, input(None, Some("wg1"))).unwrap();
    assert_eq!(restarted.public_key, first.public_key);
    let call = fake.calls.lock().unwrap().iter().rev().find(|c| c.starts_with("router_setup_start")).unwrap().clone();
    assert!(call.contains("\"phoneName\":\"Pixel-8\""), "the device name goes to the router in a form it accepts: {call}");
    let (head, json) = call.split_once(":22:").unwrap();
    assert_eq!(head, "router_setup_start:192.168.8.1");
    let request: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(request["phoneChoice"], "wg1");
    assert_eq!(request["priority"], 3);
    assert!(request.get("host").is_none() && request.get("port").is_none());
}

#[test]
fn a_known_host_key_pin_is_sent_with_the_request() {
    use crate::screens::router_setup::{BeginInput, begin};
    let fake = Fake::new();
    fake.save_host_pin("192.168.8.1:22", "SHA256:abc").unwrap();
    begin(&fake, BeginInput { host: "192.168.8.1".into(), port: 22, username: "root".into(), password: "pw".into(), priority: 1, choice: None, existing_key: None }).unwrap();
    let call = fake.calls.lock().unwrap().last().unwrap().clone();
    assert!(call.contains("\"expectedFingerprint\":\"SHA256:abc\""), "{call}");
}

#[test]
fn the_username_resets_to_root_and_the_password_clears_after_a_failure() {
    let (mut a, fake) = setup_screen(Fake::with_config());
    run(&mut a, Message::Login(LoginField::Username, "admin".into()));
    a.setup.stage = "connecting".into();
    snapshot(&mut a, &fake, r#"{"state":"error","logs":[],"error":"bad"}"#);
    assert_eq!(a.setup.username, "root");
    assert!(a.setup.password.is_empty());
}

#[test]
fn a_full_router_disables_add_and_says_so() {
    let (mut a, fake) = setup_screen(Fake::with_config());
    a.setup.stage = "listingPhones".into();
    let full = r#"{"state":"choosePhone","logs":[],"phoneOptions":{"defaultChoice":"wg1","full":true,"limit":8,"options":[
      {"choice":"new","label":"","enabled":false},{"choice":"wg1","label":"Pixel","enabled":true,"priority":1,"suggestedPriority":1,"handshakeAgeSeconds":null}]}}"#;
    snapshot(&mut a, &fake, full);
    let offer = a.setup.offer.as_ref().unwrap();
    assert!(offer.full && !offer.options[0].enabled);
    assert_eq!(a.setup.choice, "wg1");
    let _ = a.view();
}

#[test]
fn the_data_use_notice_is_what_the_core_says() {
    let (a, _) = setup_screen(Fake::with_config());
    assert_eq!(a.setup.data_use_mb, cellbridge_core::router_setup_data_use_mb());
    assert!(a.setup.data_use_mb > 0);
}

#[test]
fn after_a_dropped_connection_the_cleared_password_is_not_flagged_as_a_mistake() {
    let (mut a, fake) = setup_screen(Fake::with_config());
    a.setup.show_errors = true;
    a.setup.stage = "connecting".into();
    snapshot(&mut a, &fake, r#"{"state":"error","logs":["Installing"],"error":"SSH connection ended before the script reported an exit status; retry reuses this phone"}"#);
    assert!(a.setup.password.is_empty());
    assert!(!a.setup.show_errors, "the form should not scold an empty field the app cleared itself");
    assert!(a.setup.error.as_deref().unwrap().starts_with("SSH connection ended"));
}

#[test]
fn going_back_cancels_a_pending_permission_wait() {
    let fake = Fake::with_config();
    *fake.permission.lock().unwrap() = Some("missing".into());
    let (mut a, fake) = app(fake);
    run(&mut a, Message::OpenSettings);
    run(&mut a, Message::StartRouterSetup);
    assert!(a.permission_wait.is_some());
    run(&mut a, Message::Back);
    *fake.permission.lock().unwrap() = Some("ready".into());
    run(&mut a, Message::Tick);
    assert_eq!(a.screen(), Screen::Home, "no setup screen opens after the person left");
}

#[test]
fn settings_shows_the_current_router_summary_after_returning_to_it() {
    let (mut a, fake) = app(Fake::with_config());
    run(&mut a, Message::OpenSettings);
    let before = a.settings_summary.clone();
    run(&mut a, Message::OpenHomeWifi);
    *fake.home_wifi.lock().unwrap() = "newnet".into();
    run(&mut a, Message::Back);
    assert_ne!(a.settings_summary, before);
    assert!(a.settings_summary.contains("newnet"));
}

#[test]
fn an_unfinished_slot_is_offered_as_a_repair_and_choosing_it_sends_the_repair_choice() {
    let (mut a, fake) = setup_screen(Fake::with_config());
    a.setup.stage = "listingPhones".into();
    let offer = r#"{"state":"choosePhone","logs":[],"phoneOptions":{"defaultChoice":"new","full":false,"limit":8,"options":[
      {"choice":"new","label":"","enabled":true,"suggestedPriority":2},
      {"choice":"wg0","label":"Pixel-8","enabled":true,"priority":1,"suggestedPriority":1,"handshakeAgeSeconds":30},
      {"choice":"repair-wg1","label":"","enabled":true,"stale":true,"suggestedPriority":2}]}}"#;
    snapshot(&mut a, &fake, offer);
    let stale = a.setup.offer.as_ref().unwrap().options.iter().find(|o| o.stale).unwrap();
    assert_eq!(stale.choice, "repair-wg1");
    run(&mut a, Message::RsChoice("repair-wg1".into()));
    assert_eq!(a.setup.choice, "repair-wg1");
    let _ = a.view();
    // Continue starts the job with the chosen slot, which the core understands.
    use crate::screens::router_setup::{BeginInput, begin};
    begin(&*fake, BeginInput { host: "192.168.8.1".into(), port: 22, username: "root".into(), password: "pw".into(), priority: 2,
        choice: Some(a.setup.choice.clone()), existing_key: None }).unwrap();
    let start = fake.calls.lock().unwrap().iter().rev().find(|c| c.starts_with("router_setup_start")).cloned().unwrap();
    assert!(start.contains("\"phoneChoice\":\"repair-wg1\""), "{start}");
}
