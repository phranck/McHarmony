//! What the Harmony Touch the protocol was measured on reported, for the tests of this crate and
//! of the app. The app turns on the `fixtures` feature for its tests only.

use crate::sysinfo::{Model, SysInfo};

/// The firmware version of the Touch the protocol was measured on.
pub const TOUCH_FIRMWARE: &str = "4.15.330";

/// Returns the system information of the measured Touch.
#[must_use]
pub fn touch() -> SysInfo {
    SysInfo {
        model: Model::HarmonyTouch,
        firmware: TOUCH_FIRMWARE.to_owned(),
    }
}

/// Returns the `/sys/sysinfo` the measured Touch sent, with the serial number replaced by zeros.
#[must_use]
pub fn touch_sysinfo() -> String {
    format!(
        "skin 0x63\nusb_product_id 0xc12b\nfw_ver {TOUCH_FIRMWARE}\narch 0x11\n\
         serial_number 0000000000\nstatus normal\nhw_ver 01.00\nlink_type hid\n\
         usb_vendor_id 0x046d\nlink_packet_length 64\nfw_type 0x00\nram_size 64MB\n\
         link_hw usb\nfeature Infrared\n"
    )
}
