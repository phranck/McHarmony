//! The backup file: every configuration file and every image of a read in one JSON document,
//! apart from the account settings in [`PREFERENCES`].
//!
//! The document names its format and its version, and holds each file under its name with its
//! text exactly as the Touch sent it, and each image under its name as the base64 text of its
//! bytes.
//!
//! ```json
//! {"format": "McHarmony backup", "version": 2, "files": {"DeviceList.json": "{...}"},
//!  "images": {"0123456789abcdef01234567.png": "iVBORw0KGgo..."}}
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

/// The format version this build writes. A change of the document's shape that an older build
/// would read wrongly or drop parts of raises it. Version 2 added `images`, which a build of
/// version 1 would leave out when it saves the backup again.
const VERSION: u32 = 2;

/// The oldest format version this build opens. A backup of version 1 holds no `images`, and opens
/// with none.
const FIRST_VERSION: u32 = 1;

/// The JSON document of a backup file.
#[derive(Serialize, Deserialize)]
struct Document<'a> {
    /// Always [`FORMAT`].
    format: Cow<'a, str>,
    /// The format version, [`VERSION`] in what this build writes.
    version: u32,
    /// The configuration files and images, as the members `files` and `images` of the document.
    #[serde(flatten)]
    files: ConfigurationFiles,
}

/// Turns `files` into the bytes of a backup file, pretty printed so that a person can read it.
/// The backup holds every file except [`PREFERENCES`], and every image.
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
        files: files.without(PREFERENCES),
    };
    serde_json::to_vec_pretty(&document)
        .expect("a document of strings always serializes, since every key is a string")
}

/// Reads the files and images back from the bytes of a backup file of a version from
/// [`FIRST_VERSION`] to [`VERSION`].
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
    if !(FIRST_VERSION..=VERSION).contains(&document.version) {
        return Err(Error::UnknownBackupVersion(document.version));
    }
    Ok(document.files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{DEVICE_LIST, PREFERENCES};
    use crate::fixtures;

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
        assert_eq!(opened.image(fixtures::LOGO), Some(fixtures::LOGO_PNG));
    }

    /// A backup of the first format version, which held no images, opens with its files and
    /// without images.
    #[test]
    fn opens_a_backup_of_the_first_version() {
        let bytes = serde_json::json!({
            "format": FORMAT,
            "version": FIRST_VERSION,
            "files": {DEVICE_LIST: "{}"},
        })
        .to_string();
        let opened = decode_backup(bytes.as_bytes()).expect("the backup opens");
        assert_eq!(opened, [(DEVICE_LIST, "{}")].into_iter().collect());
        assert_eq!(opened.image(fixtures::LOGO), None);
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
            .collect::<ConfigurationFiles>()
            .with_images([(fixtures::LOGO, fixtures::LOGO_PNG)]);
        let opened = decode_backup(&encode_backup(&files)).expect("the backup opens");
        assert_eq!(opened.get(PREFERENCES), None);
        assert_eq!(opened, configuration);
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
