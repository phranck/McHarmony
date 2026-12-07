//! An invented configuration in the formats of `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, for
//! tests. No value in it comes from a real remote.
//!
//! It holds two devices, `Example TV` and `Example Receiver`, and two activities, `Watch TV`
//! and `Listen to Music`. The files list them in another order than the remote shows them, so
//! that a test sees the sorting.

use crate::files::{ACTIVITY_LIST, ConfigurationFiles, DEVICE_LIST, MAP_LIST};
use crate::model::{ActivityId, DeviceId};

/// Id of the device [`TV_NAME`].
pub const TV: DeviceId = DeviceId(3_000_001);

/// Name of the device [`TV`], the second in the remote's order.
pub const TV_NAME: &str = "Example TV";

/// Id of the device [`RECEIVER_NAME`].
pub const RECEIVER: DeviceId = DeviceId(3_000_002);

/// Name of the device [`RECEIVER`], the first in the remote's order.
pub const RECEIVER_NAME: &str = "Example Receiver";

/// Id of the activity [`WATCH_TV_NAME`].
pub const WATCH_TV: ActivityId = ActivityId(1_000_001);

/// Name of the activity [`WATCH_TV`], the first in the remote's order.
pub const WATCH_TV_NAME: &str = "Watch TV";

/// Id of the activity [`LISTEN_TO_MUSIC_NAME`].
pub const LISTEN_TO_MUSIC: ActivityId = ActivityId(1_000_002);

/// Name of the activity [`LISTEN_TO_MUSIC`], the second in the remote's order.
pub const LISTEN_TO_MUSIC_NAME: &str = "Listen to Music";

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

/// Returns every file of the invented configuration with the file `name` replaced by `text`, for
/// a test that needs one file in another shape. The set is unchanged when it holds no file
/// `name`.
#[must_use]
pub fn files_with(name: &str, text: &str) -> ConfigurationFiles {
    let all = files();
    all.names()
        .map(|file| {
            let replaced = if file == name {
                text
            } else {
                all.get(file).unwrap_or_default()
            };
            (file, replaced)
        })
        .collect()
}
