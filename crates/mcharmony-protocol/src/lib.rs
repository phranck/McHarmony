//! The USB protocol of the Logitech Harmony Touch.
//!
//! The crate covers the MH frame codec, the handshake, reading files, parsing `/sys/sysinfo`,
//! the hlapi channel and the proxy loop of a sync, as `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`
//! describes them. Frames, transports and sessions stay inside the crate.
//!
//! [`is_connected`] and [`identify`] send nothing but the handshake and file reads.
//! [`capture_reverse_sync`] also runs a reverse sync, and writes nothing to the remote but hlapi
//! requests. [`read_configuration`] reads the configuration files. It writes nothing but hlapi
//! requests and the developer flag `/tde/enable`, which it sets for the read and clears
//! afterwards. [`reset_developer_flag`] only clears that flag. [`restore_configuration`] reads
//! the configuration as [`read_configuration`] does, hands it to its caller to save, and then
//! restores a backup through a full sync, which writes nothing but hlapi requests.
//! [`check_backup`] checks a backup without talking to a remote.
//! [`store_new_file`] stores what a tool read in a new file.
//!
//! The `fixtures` feature adds the `fixtures` module, what the measured Touch reported, for the
//! tests of other crates.

mod capture;
mod configuration;
mod error;
#[cfg(test)]
mod fake;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod frame;
mod hid;
mod hlapi;
mod proxy;
mod restore;
mod sequence;
mod session;
mod store;
mod sysinfo;
mod transport;

pub use capture::{CaptureError, CaptureSummary, capture_reverse_sync, mask};
pub use configuration::{
    ConfigurationError, ConfigurationFile, read_configuration, reset_developer_flag,
};
pub use error::{Error, TransportError};
pub use frame::{Command, RefusalCode};
pub use hidapi::HidApi;
pub use proxy::Outcome;
pub use restore::{AbortResult, RestoreError, SaveError, check_backup, restore_configuration};
pub use store::store_new_file;
pub use sysinfo::{Model, SysInfo};

use hid::{HidTransport, find_touch};
use session::Session;

/// Returns whether a Harmony Touch is in `api`'s device list.
///
/// The list is as fresh as the last `HidApi::refresh_devices` call on `api`. Nothing is sent to
/// the remote.
#[must_use]
pub fn is_connected(api: &HidApi) -> bool {
    find_touch(api).is_some()
}

/// Opens the first Harmony Touch in `api`'s device list, runs the handshake, reads
/// `/sys/sysinfo`, and closes the device again.
///
/// # Errors
///
/// Returns [`Error::NotConnected`] when no Touch is in the list, and every error of the
/// handshake, the file read and the parsing of `/sys/sysinfo`.
pub fn identify(api: &HidApi) -> Result<SysInfo, Error> {
    open_touch(api).map(|(_, sysinfo)| sysinfo)
}

/// Opens the first Harmony Touch in `api`'s device list, runs the handshake and reads
/// `/sys/sysinfo`. The device stays open as long as the returned session lives.
///
/// # Errors
///
/// As [`identify`].
fn open_touch(api: &HidApi) -> Result<(Session<HidTransport>, SysInfo), Error> {
    HidTransport::open(api).and_then(Session::identify)
}
