//! The backup file: every configuration file of a read in one JSON document, apart from the
//! account settings in [`PREFERENCES`].
//!
//! The document names its format and its version, and holds each file under its name with its
//! text exactly as the Touch sent it. `index.json` is one of them, so a backup records every
//! image the remote lists with its name, type and etag. The images themselves are not in it,
//! because the remote does not send them with its configuration.
//!
//! ```json
//! {"format": "McHarmony backup", "version": 1, "files": {"DeviceList.json": "{...}"}}
//! ```

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::files::{ConfigurationFiles, PREFERENCES};

/// The extension of a backup file, without the dot. The save panel adds it to the suggested name,
/// and the open panel offers only files that carry it.
pub const BACKUP_FILE_EXTENSION: &str = "mcharmony";

/// The value of `format` in every backup, which tells a backup apart from other JSON.
const FORMAT: &str = "McHarmony backup";

/// The format version this build writes and the only one it opens. A change of the document's
/// shape that an older build cannot read raises it.
const VERSION: u32 = 1;

/// The JSON document of a backup file.
#[derive(Serialize, Deserialize)]
struct Document<'a> {
    /// Always [`FORMAT`].
    format: Cow<'a, str>,
    /// The format version, [`VERSION`] in what this build writes.
    version: u32,
    /// The configuration files.
    files: Cow<'a, ConfigurationFiles>,
}

/// Turns `files` into the bytes of a backup file, pretty printed so that a person can read it.
/// The backup holds every file except [`PREFERENCES`].
///
/// # Panics
///
/// Never in practice: the document holds only strings and a number under string keys, which
/// `serde_json` always serializes.
#[must_use]
pub fn encode_backup(files: &ConfigurationFiles) -> Vec<u8> {
    let document = Document {
        format: Cow::Borrowed(FORMAT),
        version: VERSION,
        files: Cow::Owned(files.without(PREFERENCES)),
    };
    serde_json::to_vec_pretty(&document)
        .expect("a document of strings always serializes, since every key is a string")
}

/// Reads the files back from the bytes of a backup file.
///
/// # Errors
///
/// Returns [`Error::NotABackup`] when `bytes` are not a McHarmony backup, and
/// [`Error::UnknownBackupVersion`] when the backup has a format version this build does not know.
pub fn decode_backup(bytes: &[u8]) -> Result<ConfigurationFiles, Error> {
    let document: Document = serde_json::from_slice(bytes).map_err(|_| Error::NotABackup)?;
    if document.format != FORMAT {
        return Err(Error::NotABackup);
    }
    if document.version != VERSION {
        return Err(Error::UnknownBackupVersion(document.version));
    }
    Ok(document.files.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{DEVICE_LIST, INDEX, PREFERENCES};
    use crate::fixtures;

    /// The key of a resource's type in an entry of `index.json`. It mirrors `TYPE_KEY` in
    /// `crates/mcharmony-protocol/src/configuration.rs`, which this crate cannot use, because it
    /// does not depend on the protocol crate.
    const INDEX_TYPE_KEY: &str = "type";

    /// The key of a resource's etag in an entry of `index.json`. It mirrors `ETAG_KEY` in
    /// `crates/mcharmony-protocol/src/proxy.rs`, which this crate cannot use, because it does not
    /// depend on the protocol crate.
    const INDEX_ETAG_KEY: &str = "etag";

    /// A backup opens again with every file and every byte of each file, the files McHarmony does
    /// not parse included.
    #[test]
    fn opens_a_saved_backup_with_identical_content() {
        let files = fixtures::files();
        let opened = decode_backup(&encode_backup(&files)).expect("the backup opens");
        assert_eq!(opened, files);
        for name in [
            DEVICE_LIST,
            fixtures::CONTEXT,
            fixtures::PROTOCOL_LIST,
            fixtures::LINEUP,
            fixtures::FAVORITES,
        ] {
            assert!(files.get(name).is_some(), "the fixtures hold {name}");
            assert_eq!(opened.get(name), files.get(name), "{name}");
        }
        assert!(
            opened
                .get(DEVICE_LIST)
                .is_some_and(|text| text.contains(r"\/Date("))
        );
    }

    /// A backup leaves out the Touch's `preferences`, which hold the account's access token, and
    /// keeps every other file.
    #[test]
    fn leaves_the_preferences_out_of_a_backup() {
        let configuration = fixtures::files();
        let files: ConfigurationFiles = configuration
            .names()
            .map(|name| (name, configuration.get(name).unwrap_or_default()))
            .chain([(PREFERENCES, r#"{"authToken":"invented"}"#)])
            .collect();
        let opened = decode_backup(&encode_backup(&files)).expect("the backup opens");
        assert_eq!(opened.get(PREFERENCES), None);
        assert_eq!(opened, configuration);
    }

    /// A backup keeps the entry `index.json` has for an image, with its name, type and etag.
    #[test]
    fn keeps_the_index_entry_of_an_image() {
        let opened = decode_backup(&encode_backup(&fixtures::files())).expect("the backup opens");
        let index: serde_json::Value =
            serde_json::from_str(opened.get(INDEX).expect("the backup holds the index"))
                .expect("the index is JSON");
        let logo: serde_json::Value = index[fixtures::LOGO]
            .as_str()
            .and_then(|entry| serde_json::from_str(entry).ok())
            .expect("the index lists the logo as a JSON text");
        assert_eq!(logo[INDEX_TYPE_KEY], fixtures::LOGO_TYPE);
        assert_eq!(logo[INDEX_ETAG_KEY], fixtures::LOGO_ETAG);
    }

    /// A file that is no JSON, or JSON of another kind, is not a backup.
    #[test]
    fn refuses_a_file_that_is_not_a_backup() {
        for bytes in [&b"PK\x03\x04"[..], br#"{"Activities":[]}"#] {
            assert!(matches!(decode_backup(bytes), Err(Error::NotABackup)));
        }
    }

    /// A backup of a later format version is refused with its version.
    #[test]
    fn refuses_an_unknown_version() {
        let later = VERSION + 1;
        let bytes =
            serde_json::json!({"format": FORMAT, "version": later, "files": {}}).to_string();
        assert!(matches!(
            decode_backup(bytes.as_bytes()),
            Err(Error::UnknownBackupVersion(version)) if version == later
        ));
    }
}
