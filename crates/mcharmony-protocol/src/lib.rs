//! The USB protocol of the Logitech Harmony Touch.
//!
//! The crate covers the MH frame codec, the handshake, reading files and parsing `/sys/sysinfo`,
//! as `docs/protocol/HARMONY-TOUCH-PROTOCOL.md` describes them. Its public interface is
//! [`is_connected`] and [`identify`], and neither can send anything but the handshake and file
//! reads. Frames, transports and sessions stay inside the crate. The `fixtures` feature adds
//! the `fixtures` module, what the measured Touch reported, for the tests of other crates.

mod error;
#[cfg(test)]
mod fake;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod frame;
mod hid;
mod sequence;
mod session;
mod sysinfo;
mod transport;

pub use error::{Error, TransportError};
pub use frame::{Command, RefusalCode};
pub use hidapi::HidApi;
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
    HidTransport::open(api)
        .and_then(Session::connect)
        .and_then(|mut session| session.read_sysinfo())
}
