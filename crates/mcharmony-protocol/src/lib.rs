//! The USB protocol of the Logitech Harmony Touch.
//!
//! It covers the MH frame codec, the handshake, reading files and parsing `/sys/sysinfo`, as
//! `docs/protocol/HARMONY-TOUCH-PROTOCOL.md` describes them. Nothing in this crate writes to the
//! remote.

mod error;
#[cfg(test)]
mod fake;
mod frame;
mod hid;
mod sequence;
mod session;
mod sysinfo;
mod transport;

pub use error::{Error, TransportError};
pub use frame::{
    Answer, Command, DATA_PACKET_PAYLOAD, Parameter, REPORT_SIZE, RefusalCode, SERVICE,
    data_packet_payload, encode_command,
};
pub use hid::{HidTransport, LOGITECH_VENDOR_ID};
pub use hidapi::HidApi;
pub use session::Session;
pub use sysinfo::{HARMONY_TOUCH_PRODUCT_ID, Model, SYSINFO_PATH, SysInfo};
pub use transport::{Report, Transport};
