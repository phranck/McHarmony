//! The seam between the protocol and the USB connection.

use std::time::Duration;

use crate::error::TransportError;
use crate::frame::REPORT_SIZE;

/// One input report of the remote, always [`REPORT_SIZE`] bytes, padded with zeros where the
/// remote sent fewer.
pub(crate) type Report = [u8; REPORT_SIZE];

/// Moves reports between the host and the remote.
///
/// `HidTransport` talks to a real remote over USB HID. Tests use a fake remote.
pub(crate) trait Transport {
    /// Sends `frame` as one output report, padded with zeros to [`REPORT_SIZE`].
    ///
    /// # Errors
    ///
    /// Returns the transport's error when the report could not be sent.
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError>;

    /// Waits up to `timeout` for the next input report.
    ///
    /// A zero `timeout` returns at once with a report that is already waiting, or with `None`.
    ///
    /// # Errors
    ///
    /// Returns the transport's error when reading failed. A timeout is not an error but `None`.
    fn receive(&mut self, timeout: Duration) -> Result<Option<Report>, TransportError>;
}
