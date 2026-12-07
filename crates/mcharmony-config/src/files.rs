//! The configuration files as the Touch sends them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Name of the file that lists the devices with their commands.
pub const DEVICE_LIST: &str = "DeviceList.json";

/// Name of the file that lists the activities with the devices they use.
pub const ACTIVITY_LIST: &str = "ActivityList.json";

/// Name of the file that says what every key and every touch screen button does.
pub const MAP_LIST: &str = "MapList.json";

/// Name of the file with the Touch's account settings, among them the Logitech access token. A
/// backup leaves it out, because McHarmony needs none of it and a backup would otherwise give
/// access to the account.
pub const PREFERENCES: &str = "preferences";

/// Every configuration file and every image the Touch sent, by name, each exactly as sent.
///
/// The names of the files are the ones `docs/protocol/HARMONY-TOUCH-PROTOCOL.md` uses under "The
/// configuration files", such as [`DEVICE_LIST`] or [`PREFERENCES`]. The set holds every file of a
/// read, also the ones McHarmony does not parse, so that a backup keeps the complete
/// configuration. The texts are kept unchanged, including the `\/` the Touch writes for every `/`.
/// The images are the PNG files `index.json` lists, each under its name with `.png`, byte for
/// byte.
///
/// In JSON the set is an object with the texts under `files` and the images under `images`, each
/// image as base64 text, because JSON holds no bytes. A set without images may leave `images` out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigurationFiles {
    /// The texts by file name, in the order of the names.
    files: BTreeMap<String, String>,
    /// The images by file name, in the order of the names. Empty by default.
    #[serde(default, with = "base64_images")]
    images: BTreeMap<String, Vec<u8>>,
}

impl ConfigurationFiles {
    /// Returns the text of the file `name`, or `None` when the set does not hold it.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.files.get(name).map(String::as_str)
    }

    /// Returns the bytes of the image `name`, or `None` when the set does not hold it.
    #[must_use]
    pub fn image(&self, name: &str) -> Option<&[u8]> {
        self.images.get(name).map(Vec::as_slice)
    }

    /// Returns the names of all files, in alphabetical order. The images are not among them.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// Returns how many files the set holds, without the images.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Returns whether the set holds no file. Images alone do not count.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Returns the set with `images` added, each a pair of a name and the image's bytes. A name
    /// that appears twice, or that the set holds already, keeps the last bytes.
    #[must_use]
    pub fn with_images<Name: Into<String>, Bytes: Into<Vec<u8>>>(
        mut self,
        images: impl IntoIterator<Item = (Name, Bytes)>,
    ) -> Self {
        self.images.extend(
            images
                .into_iter()
                .map(|(name, bytes)| (name.into(), bytes.into())),
        );
        self
    }

    /// Returns a copy of the set without the file `name`, with every image. The copy equals the
    /// set when it does not hold that file.
    #[must_use]
    pub fn without(&self, name: &str) -> Self {
        let mut copy = self.clone();
        copy.files.remove(name);
        copy
    }
}

impl<Name: Into<String>, Text: Into<String>> FromIterator<(Name, Text)> for ConfigurationFiles {
    /// Collects files from pairs of a name and a text. A name that appears twice keeps its last
    /// text. The set holds no image.
    fn from_iter<Files: IntoIterator<Item = (Name, Text)>>(files: Files) -> Self {
        Self {
            files: files
                .into_iter()
                .map(|(name, text)| (name.into(), text.into()))
                .collect(),
            images: BTreeMap::new(),
        }
    }
}

/// Writes images as an object of base64 texts by name, and reads them back, for
/// [`ConfigurationFiles`]. The texts use the standard alphabet with padding.
mod base64_images {
    use std::collections::BTreeMap;

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    /// Writes `images` as an object whose values are the base64 texts of the bytes.
    ///
    /// # Errors
    ///
    /// Returns the errors of `serializer`.
    pub fn serialize<S: Serializer>(
        images: &BTreeMap<String, Vec<u8>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        images
            .iter()
            .map(|(name, bytes)| (name, STANDARD.encode(bytes)))
            .collect::<BTreeMap<_, _>>()
            .serialize(serializer)
    }

    /// Reads an object of base64 texts back into the bytes by name.
    ///
    /// # Errors
    ///
    /// Returns the errors of `deserializer`, and an error when a text is not base64.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<String, Vec<u8>>, D::Error> {
        BTreeMap::<String, String>::deserialize(deserializer)?
            .into_iter()
            .map(|(name, text)| {
                STANDARD
                    .decode(text)
                    .map(|bytes| (name, bytes))
                    .map_err(D::Error::custom)
            })
            .collect()
    }
}
