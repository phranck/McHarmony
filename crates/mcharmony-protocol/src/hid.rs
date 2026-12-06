//! The USB HID transport to a real Harmony Touch, through `hidapi`.
//!
//! `hidapi` uses `IOHIDManager` on macOS and `hidraw` on Linux.

use std::time::Duration;

use hidapi::{DeviceInfo, HidApi, HidDevice};

use crate::error::{Error, TransportError};
use crate::frame::REPORT_SIZE;
use crate::sysinfo::HARMONY_TOUCH_PRODUCT_ID;
use crate::transport::{Report, Transport};

/// Logitech's USB vendor id.
pub const LOGITECH_VENDOR_ID: u16 = 0x046D;

/// The report id `hidapi` expects in front of an output report of a device without report ids.
const NO_REPORT_ID: u8 = 0x00;

/// A Harmony Touch opened over USB HID.
pub struct HidTransport {
    /// The open device. Dropping it closes the device.
    device: HidDevice,
}

impl HidTransport {
    /// Returns whether a Harmony Touch is in `api`'s device list.
    ///
    /// The list is as fresh as the last `HidApi::refresh_devices` call on `api`.
    #[must_use]
    pub fn is_connected(api: &HidApi) -> bool {
        find_touch(api).is_some()
    }

    /// Opens the first Harmony Touch in `api`'s device list.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotConnected`] when the list holds no Harmony Touch, and
    /// [`Error::Transport`] when the device cannot be opened.
    pub fn open(api: &HidApi) -> Result<Self, Error> {
        let info = find_touch(api).ok_or(Error::NotConnected)?;
        let device = info
            .open_device(api)
            .map_err(|error| Error::Transport(Box::new(error)))?;
        Ok(Self { device })
    }
}

/// Finds the first device with the Harmony Touch's vendor and product id in `api`'s device list.
fn find_touch(api: &HidApi) -> Option<&DeviceInfo> {
    api.device_list().find(|info| {
        info.vendor_id() == LOGITECH_VENDOR_ID && info.product_id() == HARMONY_TOUCH_PRODUCT_ID
    })
}

impl Transport for HidTransport {
    /// Sends `frame` as one output report behind the report id 0, padded with zeros.
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        let mut report = [0; REPORT_SIZE + 1];
        report[0] = NO_REPORT_ID;
        report
            .get_mut(1..=frame.len())
            .ok_or("frame longer than a report")?
            .copy_from_slice(frame);
        self.device.write(&report)?;
        Ok(())
    }

    /// Waits up to `timeout` for an input report. A timeout beyond `i32::MAX` milliseconds is
    /// shortened to that, which is the longest `hidapi` accepts.
    fn receive(&mut self, timeout: Duration) -> Result<Option<Report>, TransportError> {
        let mut report = [0; REPORT_SIZE];
        let milliseconds = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        let length = self.device.read_timeout(&mut report, milliseconds)?;
        Ok((length > 0).then_some(report))
    }
}
