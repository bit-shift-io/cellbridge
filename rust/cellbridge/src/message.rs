use cellbridge_core::BridgeConfig;
use iced_android::Insets;

/// A field of the Advanced form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field { PrivateKey, Address, PeerKey, PresharedKey, Endpoint, Mtu }

/// A field of the router login form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginField { Host, Port, Username, Password, Name }

/// What started the bridge-side keys for a router setup.
#[derive(Clone)]
pub struct Started { pub private_key: String, pub public_key: String }

#[derive(Clone)]
pub enum Message {
    // shell
    Tick,
    Insets(Insets),
    Scale(f32),
    Back,
    ToastExpired(u64),
    // navigation
    OpenSettings,
    OpenHomeWifi,
    OpenAdvanced,
    OpenDiagnostics,
    StartRouterSetup,
    // home
    Connect,
    Disconnect,
    BridgeDone(bool, Result<(), String>),
    OpenWifiSettings,
    OpenAppSettings,
    // home wifi
    HomeWifiInput(String),
    SaveHomeWifi,
    RequestWifiPermission,
    // advanced
    AdvInput(Field, String),
    ToggleReveal,
    Generate,
    CopyPublicKey,
    SaveAdvanced,
    TestConnection,
    TestDone(Result<(), String>),
    PasteOpen,
    PasteInput(String),
    PasteUse,
    PasteCancel,
    OverwriteKeys(bool),
    // diagnostics
    CheckCellular,
    CellularDone(String),
    BatterySettings,
    // router setup
    Login(LoginField, String),
    Priority(u8),
    RsReveal,
    RsStart,
    RsStarted(u64, Result<Started, String>),
    RsPoll,
    RsSnapshot(u64, String),
    RsTrust(bool),
    RsChoice(String),
    RsContinue,
    // phones on the router
    OpenPhones,
    PhLogin(LoginField, String),
    PhReveal,
    PhLoad,
    PhStarted(u64, Result<(), String>),
    PhPoll,
    PhSnapshot(u64, String),
    PhTrust(bool),
    PhEdit(String),
    PhName(String),
    PhMove(String, i8),
    PhDrop(String, usize),
    PhEditCancel,
    PhSave,
    PhRepair(String),
    PhAddThisDevice,
    RsFinish,
    RsCopyLogs,
    // results the app saved
    Saved(Box<BridgeConfig>),
}
