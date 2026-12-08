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

    /// Returns a copy of the set with the file `name` holding `text`, added when the set does not
    /// hold that file yet.
    #[must_use]
    pub fn with(&self, name: &str, text: impl Into<String>) -> Self {
        let mut files = self.files.clone();
        files.insert(name.to_owned(), text.into());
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
