//! The errors of parsing a configuration, of reading a backup and of editing the configuration.

use crate::model::{ActivityId, DeviceId};

/// Why a configuration or a backup could not be read, or an edit could not be applied.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file set lacks a file the configuration needs, such as `DeviceList.json`.
    #[error("the configuration lacks the file {0}")]
    MissingFile(&'static str),
    /// A file is not JSON of the expected format. The first value names the file.
    #[error("the file {0} could not be parsed: {1}")]
    Malformed(&'static str, #[source] serde_json::Error),
    /// The file is not a McHarmony backup.
    #[error("the file is not a McHarmony backup")]
    NotABackup,
    /// The file is a McHarmony backup of a format version this build does not know.
    #[error("the backup has the format version {0}, which this version of McHarmony cannot open")]
    UnknownBackupVersion(u32),
    /// An edit names an activity the configuration does not hold.
    #[error("the configuration has no activity with the id {}", .0.0)]
    UnknownActivity(ActivityId),
    /// An edit names a device the configuration does not hold.
    #[error("the configuration has no device with the id {}", .0.0)]
    UnknownDevice(DeviceId),
    /// A new name of an activity or a device is empty or nothing but white space.
    #[error("a name cannot be empty")]
    EmptyName,
}
