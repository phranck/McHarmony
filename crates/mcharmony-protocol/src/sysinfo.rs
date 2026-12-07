//! Reading the remote's system information from `/sys/sysinfo`.
//!
//! The file is plain text with one `key value` pair per line, for example `fw_ver 4.15.330`.
//! Only the keys the app needs are kept, so the serial number the file also holds is never stored.

use crate::error::Error;

/// Path of the system information file on the remote.
pub(crate) const SYSINFO_PATH: &str = "/sys/sysinfo";

/// Separates the key from the value on a line of `/sys/sysinfo`.
const KEY_VALUE_SEPARATOR: char = ' ';

/// Key of the line that holds the USB product id, for example `usb_product_id 0xc12b`.
const PRODUCT_ID_KEY: &str = "usb_product_id";

/// Key of the line that holds the firmware version, for example `fw_ver 4.15.330`.
const FIRMWARE_KEY: &str = "fw_ver";

/// Prefix of a hexadecimal value in `/sys/sysinfo`.
const HEX_PREFIX: &str = "0x";

/// Radix of the hexadecimal values in `/sys/sysinfo`.
const HEX_RADIX: u32 = 16;

/// USB product id of the Harmony Touch.
pub(crate) const HARMONY_TOUCH_PRODUCT_ID: u16 = 0xC12B;

/// The remote models McHarmony supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// The Harmony Touch, USB product id `HARMONY_TOUCH_PRODUCT_ID`.
    HarmonyTouch,
}

impl Model {
    /// Maps a USB product id to its model, or `None` for a remote McHarmony does not support.
    pub(crate) const fn from_product_id(product_id: u16) -> Option<Self> {
        match product_id {
            HARMONY_TOUCH_PRODUCT_ID => Some(Self::HarmonyTouch),
            _ => None,
        }
    }

    /// Returns the model's product name, which is a trademark and the same in every language.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::HarmonyTouch => "Harmony Touch",
        }
    }
}

/// What the app shows about a connected remote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SysInfo {
    /// The remote's model, from the `usb_product_id` line.
    pub model: Model,
    /// The firmware version as the remote writes it, for example `4.15.330`.
    pub firmware: String,
}

impl SysInfo {
    /// Parses the content of `/sys/sysinfo`.
    ///
    /// Lines without a value and unknown keys are skipped. Bytes that are not UTF-8 are read as
    /// replacement characters, because only the two keys this needs have to be readable.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingSysInfo`] when [`PRODUCT_ID_KEY`] or [`FIRMWARE_KEY`] is absent,
    /// [`Error::InvalidSysInfo`] when the product id is not a hexadecimal number, and
    /// [`Error::UnsupportedModel`] when it names a remote McHarmony does not support.
    pub(crate) fn parse(content: &[u8]) -> Result<Self, Error> {
        let text = String::from_utf8_lossy(content);
        let value_of = |wanted: &'static str| {
            text.lines()
                .filter_map(|line| line.trim().split_once(KEY_VALUE_SEPARATOR))
                .find(|(key, _)| *key == wanted)
                .map(|(_, value)| value.trim().to_owned())
                .ok_or(Error::MissingSysInfo { key: wanted })
        };
        let product_id_text = value_of(PRODUCT_ID_KEY)?;
        let product_id = product_id_text
            .strip_prefix(HEX_PREFIX)
            .and_then(|digits| u16::from_str_radix(digits, HEX_RADIX).ok())
            .ok_or(Error::InvalidSysInfo {
                key: PRODUCT_ID_KEY,
            })?;
        let model =
            Model::from_product_id(product_id).ok_or(Error::UnsupportedModel { product_id })?;
        Ok(Self {
            model,
            firmware: value_of(FIRMWARE_KEY)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{touch, touch_sysinfo};

    /// The measured `/sys/sysinfo` names a Harmony Touch and its firmware version.
    #[test]
    fn reads_model_and_firmware_of_a_harmony_touch() {
        assert_eq!(SysInfo::parse(touch_sysinfo().as_bytes()).unwrap(), touch());
    }

    /// A file without the firmware line is reported with the missing key.
    #[test]
    fn reports_a_missing_firmware_line() {
        let result = SysInfo::parse(b"usb_product_id 0xc12b\n");
        assert!(matches!(
            result,
            Err(Error::MissingSysInfo { key: FIRMWARE_KEY })
        ));
    }

    /// A product id without the hexadecimal prefix cannot be read.
    #[test]
    fn reports_an_unreadable_product_id() {
        let result = SysInfo::parse(b"usb_product_id c12b\nfw_ver 1.0\n");
        assert!(matches!(
            result,
            Err(Error::InvalidSysInfo {
                key: PRODUCT_ID_KEY
            })
        ));
    }

    /// A product id of another remote is reported as unsupported.
    #[test]
    fn reports_an_unsupported_remote() {
        let result = SysInfo::parse(b"usb_product_id 0xc11f\nfw_ver 1.0\n");
        assert!(matches!(
            result,
            Err(Error::UnsupportedModel { product_id: 0xC11F })
        ));
    }
}
