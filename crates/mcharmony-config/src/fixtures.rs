//! An invented configuration in the formats of `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, for
//! tests. No value in it comes from a real remote.
//!
//! It holds two devices, `Example TV` and `Example Receiver`, and two activities, `Watch TV`
//! and `Listen to Music`. The files list them in another order than the remote shows them, so
//! that a test sees the sorting. Besides the files McHarmony parses, it holds one file of each
//! other kind `index.json` lists, which a backup keeps unchanged. `index.json` also lists one
//! image, [`LOGO`].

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
pub const INDEX: &str = "index.json";

/// Name of the invented station logo [`INDEX`] lists as an image, 24 hexadecimal digits like a
/// station id. The configuration holds no file for it, because the remote does not send images
/// with its configuration.
pub const LOGO: &str = "fedcba9876543210fedcba98";

/// The type [`INDEX`] gives [`LOGO`].
pub const LOGO_TYPE: &str = "image/png";

/// The etag [`INDEX`] gives [`LOGO`].
pub const LOGO_ETAG: &str = "9c0d1e2f-0000-1111-2222-333344445555";

/// Name of the file with the remote's own settings.
const SETTINGS: &str = "Settings.json";

/// Name of the file with the account and the place the remote belongs to, here with invented
/// values in place of personal data.
pub const CONTEXT: &str = "Context.json";

/// Name of the file with the IR protocols the commands use.
pub const PROTOCOL_LIST: &str = "ProtocolList.json";

/// Name of the file with an invented channel lineup, `CS_` and the lineup's id.
pub const LINEUP: &str = "CS_0123456789abcdef01234567.json";

/// Name of the file with the favorite channels of [`TV`], `CD_` and the device's id.
pub const FAVORITES: &str = "CD_3000001.json";

/// Expands to the text of the fixture file `$name`, from the folder that holds every fixture.
macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("../fixtures/", $name))
    };
}

/// Every file of the invented configuration, by name.
const FILES: [(&str, &str); 9] = [
    (INDEX, fixture!("index.json")),
    (DEVICE_LIST, fixture!("DeviceList.json")),
    (ACTIVITY_LIST, fixture!("ActivityList.json")),
    (MAP_LIST, fixture!("MapList.json")),
    (SETTINGS, fixture!("Settings.json")),
    (CONTEXT, fixture!("Context.json")),
    (PROTOCOL_LIST, fixture!("ProtocolList.json")),
    (LINEUP, fixture!("CS_0123456789abcdef01234567.json")),
    (FAVORITES, fixture!("CD_3000001.json")),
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
