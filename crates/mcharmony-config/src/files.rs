//! The configuration files as the Touch sends them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Name of the file that lists every resource of the configuration, the images included.
pub const INDEX: &str = "index.json";

/// Name of the file that lists the devices with their commands.
pub const DEVICE_LIST: &str = "DeviceList.json";

/// Name of the file that lists the activities with the devices they use.
pub const ACTIVITY_LIST: &str = "ActivityList.json";

/// Name of the file that says what every key and every touch screen button does.
pub const MAP_LIST: &str = "MapList.json";

/// Name of the file with the remote's own settings.
pub const SETTINGS: &str = "Settings.json";

/// Name of the file with the account and the remote a configuration belongs to.
pub const CONTEXT: &str = "Context.json";

/// Name of the file with the household's content profile, which lists the favorite stations of
/// each device and lineup.
pub const CONTENT_USER: &str = "ContentUser.json";

/// Start of the name of the file with a device's channels, `CD_`, which its `ContentProfileKey`
/// and [`JSON_SUFFIX`] follow.
const DEVICE_CONTENT_PREFIX: &str = "CD_";

/// Start of the name of the file with a channel lineup, `CS_`, which the lineup's id and
/// [`JSON_SUFFIX`] follow.
const LINEUP_PREFIX: &str = "CS_";

/// End of the name of every JSON file of the configuration.
const JSON_SUFFIX: &str = ".json";

/// Returns the name of the file with the channels of the device whose `ContentProfileKey` is
/// `key`, such as `CD_3000001.json`.
#[must_use]
pub fn device_content_file(key: u64) -> String {
    format!("{DEVICE_CONTENT_PREFIX}{key}{JSON_SUFFIX}")
}

/// Returns the name of the file with the channel lineup `service`, such as
/// `CS_0123456789abcdef01234567.json`.
#[must_use]
pub fn lineup_file(service: &str) -> String {
    format!("{LINEUP_PREFIX}{service}{JSON_SUFFIX}")
}

/// Name of the file with the IR protocols the commands use.
pub const PROTOCOL_LIST: &str = "ProtocolList.json";

/// Name of the file with the Touch's account settings, among them the Logitech access token. A
/// backup leaves it out, because McHarmony needs none of it and a backup would otherwise give
/// access to the account.
pub const PREFERENCES: &str = "preferences";

/// Every configuration file the Touch sent, by name, each with its text exactly as sent.
///
/// The names are the ones `docs/protocol/HARMONY-TOUCH-PROTOCOL.md` uses under "The configuration
/// files", such as [`DEVICE_LIST`] or [`PREFERENCES`]. The set holds every file of a read, also the
/// ones McHarmony does not parse, so that a backup keeps the complete configuration. The texts are
/// kept unchanged, including the `\/` the Touch writes for every `/`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConfigurationFiles {
    /// The texts by file name, in the order of the names.
    files: BTreeMap<String, String>,
}

impl ConfigurationFiles {
    /// Returns the text of the file `name`, or `None` when the set does not hold it.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.files.get(name).map(String::as_str)
    }

    /// Returns the names of all files, in alphabetical order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// Returns how many files the set holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Returns whether the set holds no file.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Returns a copy of the set without the file `name`. The copy equals the set when it does
    /// not hold that file.
    #[must_use]
    pub fn without(&self, name: &str) -> Self {
        let mut files = self.files.clone();
        files.remove(name);
        Self { files }
    }
}

impl<Name: Into<String>, Text: Into<String>> FromIterator<(Name, Text)> for ConfigurationFiles {
    /// Collects files from pairs of a name and a text. A name that appears twice keeps its last
    /// text.
    fn from_iter<Files: IntoIterator<Item = (Name, Text)>>(files: Files) -> Self {
        Self {
            files: files
                .into_iter()
                .map(|(name, text)| (name.into(), text.into()))
                .collect(),
        }
    }
}
