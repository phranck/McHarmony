//! An invented configuration in the formats of `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, for
//! tests. No value in it comes from a real remote.
//!
//! It holds two devices, `Example TV` and `Example Receiver`, and two activities, `Watch TV`
//! and `Listen to Music`. The files list them in another order than the remote shows them, so
//! that a test sees the sorting.

use crate::files::{ACTIVITY_LIST, ConfigurationFiles, DEVICE_LIST, MAP_LIST};

/// Name of the file that lists the resources of the configuration.
const INDEX: &str = "index.json";

/// Name of the file with the remote's own settings.
const SETTINGS: &str = "Settings.json";

/// Every file of the invented configuration, by name.
const FILES: [(&str, &str); 5] = [
    (INDEX, include_str!("../fixtures/index.json")),
    (DEVICE_LIST, include_str!("../fixtures/DeviceList.json")),
    (ACTIVITY_LIST, include_str!("../fixtures/ActivityList.json")),
    (MAP_LIST, include_str!("../fixtures/MapList.json")),
    (SETTINGS, include_str!("../fixtures/Settings.json")),
];

/// Returns every file of the invented configuration, as a read of the remote would.
#[must_use]
pub fn files() -> ConfigurationFiles {
    FILES.into_iter().collect()
}
