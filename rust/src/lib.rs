#[cfg(target_os = "android")]
mod android_jni;
mod api;
mod bridge;
mod config;
mod device;
pub mod diagnostics;
pub mod error_help;
mod frb_generated; /* AUTO INJECTED BY flutter_rust_bridge. This line may not be accurate, and you can change it according to your needs. */
mod gateway;
mod keys;
pub mod native;
pub mod package_proxy;
mod perf;
pub mod provisioning;
mod stats;
mod tcp;
pub mod test_peer;
mod tunnel;
mod udp;
pub use api::*;
pub use config::*;
pub use device::*;
pub use gateway::*;
pub use stats::*;
pub use tcp::*;
pub use tunnel::*;
pub use udp::*;

use flutter_rust_bridge::frb;

#[frb(init)]
fn init() {
    flutter_rust_bridge::setup_default_user_utils();
}
pub mod connection_test;
