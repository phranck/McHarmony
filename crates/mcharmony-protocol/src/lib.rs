//! The USB protocol of the Logitech Harmony Touch.
//!
//! The crate covers the MH frame codec, the handshake, reading files, parsing `/sys/sysinfo`,
//! the hlapi channel and the proxy loop of a sync, as `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`
//! describes them. Its public interface is [`is_connected`] and [`identify`], which send nothing
//! but the handshake and file reads, [`capture_reverse_sync`], which also runs a reverse sync
//! and writes nothing to the remote but hlapi requests, and [`read_configuration`], which reads
//! the configuration files and writes nothing but hlapi requests and the developer flag
//! `/tde/enable`, which it sets for the read and clears afterwards, and [`reset_developer_flag`],
//! which only clears that flag. Frames, transports and
//! sessions stay inside the crate. The `fixtures` feature adds the `fixtures` module, what the measured Touch
//! reported, for the tests of other crates.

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
mod sequence;
mod session;
mod sysinfo;
mod transport;

pub use capture::{CaptureError, CaptureSummary, capture_reverse_sync};
pub use configuration::{
    ConfigurationError, ConfigurationFile, FlagReset, read_configuration, reset_developer_flag,
};
pub use error::{Error, TransportError};
pub use frame::{Command, RefusalCode};
pub use hidapi::HidApi;
pub use proxy::Outcome;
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
