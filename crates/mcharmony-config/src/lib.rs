//! The configuration of a Logitech Harmony Touch, without USB and without a screen.
//!
//! [`ConfigurationFiles`] holds the files as the Touch sent them. [`Configuration::parse`] turns
//! them into devices, activities, commands and button assignments, in the formats
//! `docs/protocol/HARMONY-TOUCH-PROTOCOL.md` describes under "The configuration files".
//! [`encode_backup`] stores the files in one backup file, and [`decode_backup`] reads them back
//! unchanged. The `fixtures` feature
//! adds the `fixtures` module, an invented configuration, for the tests of other crates.

mod backup;
mod error;
mod files;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod model;
mod parse;
mod raw;

pub use backup::{BACKUP_FILE_EXTENSION, decode_backup, encode_backup};
pub use error::Error;
pub use files::{
    ACTIVITY_LIST, CONTENT_USER, CONTEXT, ConfigurationFiles, DEVICE_LIST, INDEX, MAP_LIST,
    PREFERENCES, PROTOCOL_LIST, SETTINGS,
};
pub use model::{
    Action, Activity, ActivityId, ActivityKind, Assignment, Button, Command, Configuration, Device,
    DeviceId, Favorite, Press, ScreenPage, StartScreen,
};
