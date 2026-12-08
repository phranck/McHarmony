//! The errors of parsing a configuration, of reading a backup and of editing the configuration.

use crate::edit::MapOwner;
use crate::key::KeyName;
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
    /// An edit makes a key of a button map send a command of a device that the map's activity
    /// does not use, or of another device than the map's own.
    #[error("the button map cannot send commands of the device with the id {}", .0.0)]
    DeviceNotInMap(DeviceId),
    /// An edit makes a key send a command its device does not have.
    #[error("the device with the id {} has no command {command}", .device.0)]
    UnknownCommand {
        /// The device the edit names.
        device: DeviceId,
        /// The command's name as the edit gives it.
        command: String,
    },
    /// An edit changes a button map the configuration does not hold.
    #[error("the configuration has no button map of {0}")]
    NoButtonMap(MapOwner),
    /// An edit gives a key a long or a double press while the key has no press, which the
    /// remote's loader would turn into the key's press.
    #[error("the key {0} needs a press before it can have a long or a double press")]
    PressMissing(KeyName),
    /// An edit removes the press of a key whose long or double press does something, which would
    /// leave that press without the press beside it.
    #[error("the press of the key {0} stays while its long or double press does something")]
    PressNeeded(KeyName),
}
