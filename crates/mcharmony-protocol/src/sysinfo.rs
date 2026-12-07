//! Reading the remote's system information from `/sys/sysinfo`.
//!
//! The file is plain text with one `key value` pair per line, for example `fw_ver 4.15.330`.
//! Only the keys the app needs are kept, so the serial number the file also holds is never stored.

use crate::error::Error;

/// Path of the system information file on the remote.
pub(crate) const SYSINFO_PATH: &str = "/sys/sysinfo";

/// Separates the key from the value on a line of `/sys/sysinfo`.
const KEY_VALUE_SEPARATOR: char = ' ';

/// Key of the line that holds the skin, for example `skin 0x63`.
const SKIN_KEY: &str = "skin";

/// Key of the line that holds the firmware version, for example `fw_ver 4.15.330`.
const FIRMWARE_KEY: &str = "fw_ver";

/// Prefix of a hexadecimal value in `/sys/sysinfo`.
const HEX_PREFIX: &str = "0x";

/// Radix of the hexadecimal values in `/sys/sysinfo`.
const HEX_RADIX: u32 = 16;

/// Skin of the Harmony Touch, 99.
const HARMONY_TOUCH_SKIN: u16 = 0x63;

/// Skin of the Harmony Ultimate, 100.
const HARMONY_ULTIMATE_SKIN: u16 = 0x64;

/// Skin of the Harmony Ultimate One, 102.
const HARMONY_ULTIMATE_ONE_SKIN: u16 = 0x66;

/// The first of the two skins of the Harmony Ultimate Home, 105.
const HARMONY_ULTIMATE_HOME_SKIN_105: u16 = 0x69;

/// The second of the two skins of the Harmony Ultimate Home, 108.
const HARMONY_ULTIMATE_HOME_SKIN_108: u16 = 0x6C;

/// Skin of the Harmony Elite, 111.
const HARMONY_ELITE_SKIN: u16 = 0x6F;

/// Skin of the Harmony 950, 112.
const HARMONY_950_SKIN: u16 = 0x70;

/// The remote models McHarmony supports.
///
/// They run the same firmware over the same USB ids and differ in the `skin` line of
/// `/sys/sysinfo`, which the firmware's own `Description.xml` lists for each of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// The Harmony Touch, skin [`HARMONY_TOUCH_SKIN`].
    HarmonyTouch,
    /// The Harmony Ultimate, skin [`HARMONY_ULTIMATE_SKIN`].
    HarmonyUltimate,
    /// The Harmony Ultimate One, skin [`HARMONY_ULTIMATE_ONE_SKIN`].
    HarmonyUltimateOne,
    /// The Harmony Ultimate Home, skin [`HARMONY_ULTIMATE_HOME_SKIN_105`] or
    /// [`HARMONY_ULTIMATE_HOME_SKIN_108`].
    HarmonyUltimateHome,
    /// The Harmony Elite, skin [`HARMONY_ELITE_SKIN`].
    HarmonyElite,
    /// The Harmony 950, skin [`HARMONY_950_SKIN`].
    Harmony950,
}

impl Model {
    /// Maps the `skin` value of `/sys/sysinfo` to its model.
    ///
    /// The skins are those the firmware 4.15.330 lists as intended in its `Description.xml`, and the
    /// names in [`Model::name`] are those its `MODEL_NAME` table gives them.
    ///
    /// # Parameters
    ///
    /// - `skin`: the number the remote reports in its `skin` line.
    ///
    /// # Returns
    ///
    /// The model, or `None` for a skin outside that list, which McHarmony does not support.
    pub(crate) const fn from_skin(skin: u16) -> Option<Self> {
        match skin {
            HARMONY_TOUCH_SKIN => Some(Self::HarmonyTouch),
            HARMONY_ULTIMATE_SKIN => Some(Self::HarmonyUltimate),
            HARMONY_ULTIMATE_ONE_SKIN => Some(Self::HarmonyUltimateOne),
            HARMONY_ULTIMATE_HOME_SKIN_105 | HARMONY_ULTIMATE_HOME_SKIN_108 => {
                Some(Self::HarmonyUltimateHome)
            }
            HARMONY_ELITE_SKIN => Some(Self::HarmonyElite),
            HARMONY_950_SKIN => Some(Self::Harmony950),
            _ => None,
        }
    }

    /// Returns the model's product name, which is a trademark and the same in every language.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::HarmonyTouch => "Harmony Touch",
            Self::HarmonyUltimate => "Harmony Ultimate",
            Self::HarmonyUltimateOne => "Harmony Ultimate One",
            Self::HarmonyUltimateHome => "Harmony Ultimate Home",
            Self::HarmonyElite => "Harmony Elite",
            Self::Harmony950 => "Harmony 950",
        }
    }
}

/// What the app shows about a connected remote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SysInfo {
    /// The remote's model, from the `skin` line.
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
    /// Returns [`Error::MissingSysInfo`] when [`SKIN_KEY`] or [`FIRMWARE_KEY`] is absent,
    /// [`Error::InvalidSysInfo`] when the skin is not a hexadecimal number, and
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
        let skin_text = value_of(SKIN_KEY)?;
        let skin = skin_text
            .strip_prefix(HEX_PREFIX)
            .and_then(|digits| u16::from_str_radix(digits, HEX_RADIX).ok())
            .ok_or(Error::InvalidSysInfo { key: SKIN_KEY })?;
        let model = Model::from_skin(skin).ok_or(Error::UnsupportedModel { skin })?;
        Ok(Self {
            model,
            firmware: value_of(FIRMWARE_KEY)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{TOUCH_FIRMWARE, sysinfo_with_skin, touch, touch_sysinfo};

    /// Every skin the firmware 4.15.330 lists in `Description.xml`, as `/sys/sysinfo` writes it,
    /// with the model it belongs to and the name the firmware's `MODEL_NAME` table gives it.
    const SKINS: [(&str, Model, &str); 7] = [
        ("0x63", Model::HarmonyTouch, "Harmony Touch"),
        ("0x64", Model::HarmonyUltimate, "Harmony Ultimate"),
        ("0x66", Model::HarmonyUltimateOne, "Harmony Ultimate One"),
        ("0x69", Model::HarmonyUltimateHome, "Harmony Ultimate Home"),
        ("0x6c", Model::HarmonyUltimateHome, "Harmony Ultimate Home"),
        ("0x6f", Model::HarmonyElite, "Harmony Elite"),
        ("0x70", Model::Harmony950, "Harmony 950"),
    ];

    /// The measured `/sys/sysinfo` names a Harmony Touch and its firmware version.
    #[test]
    fn reads_model_and_firmware_of_a_harmony_touch() {
        assert_eq!(SysInfo::parse(touch_sysinfo().as_bytes()).unwrap(), touch());
    }

    /// Every skin of the firmware's list is read as its model, with that model's name.
    #[test]
    fn reads_the_model_of_every_skin() {
        for (skin, model, name) in SKINS {
            let info = SysInfo::parse(sysinfo_with_skin(skin).as_bytes()).unwrap();
            assert_eq!(info.model, model, "skin {skin}");
            assert_eq!(info.model.name(), name, "skin {skin}");
            assert_eq!(info.firmware, TOUCH_FIRMWARE);
        }
    }

    /// A file without the firmware line is reported with the missing key.
    #[test]
    fn reports_a_missing_firmware_line() {
        let result = SysInfo::parse(b"skin 0x63\n");
        assert!(matches!(
            result,
            Err(Error::MissingSysInfo { key: FIRMWARE_KEY })
        ));
    }

    /// A file without the skin line is reported with the missing key.
    #[test]
    fn reports_a_missing_skin_line() {
        let result = SysInfo::parse(b"usb_product_id 0xc12b\nfw_ver 1.0\n");
        assert!(matches!(
            result,
            Err(Error::MissingSysInfo { key: SKIN_KEY })
        ));
    }

    /// A skin without the hexadecimal prefix cannot be read.
    #[test]
    fn reports_an_unreadable_skin() {
        let result = SysInfo::parse(b"skin 63\nfw_ver 1.0\n");
        assert!(matches!(
            result,
            Err(Error::InvalidSysInfo { key: SKIN_KEY })
        ));
    }

    /// A skin outside the firmware's list is reported as unsupported with its number.
    #[test]
    fn reports_an_unsupported_skin() {
        let result = SysInfo::parse(&sysinfo_with_skin("0x65").into_bytes());
        assert!(matches!(
            result,
            Err(Error::UnsupportedModel { skin: 0x65 })
        ));
    }
}
