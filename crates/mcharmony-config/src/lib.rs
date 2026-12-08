//! The configuration of a Logitech Harmony Touch, without USB and without a screen.
//!
//! [`ConfigurationFiles`] holds the files as the Touch sent them. [`Configuration::parse`] turns
//! them into devices, activities, commands and button assignments, in the formats
//! `docs/protocol/HARMONY-TOUCH-PROTOCOL.md` describes under "The configuration files".
//! [`encode_backup`] stores the files in one backup file, and [`decode_backup`] reads them back
//! unchanged. [`ConfigurationFiles::apply`] changes the files by one [`Edit`], and [`KeyName`]
//! names the keys an edit can change. The `fixtures` feature adds the `fixtures` module, an
//! invented configuration, for the tests of other crates.

mod backup;
mod edit;
mod error;
mod files;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod key;
mod model;
mod parse;
mod raw;

pub use backup::{BACKUP_FILE_EXTENSION, decode_backup, encode_backup};
pub use edit::{Edit, MapOwner, checked_name};
pub use error::Error;
pub use files::{
    ACTIVITY_LIST, CONTEXT, ConfigurationFiles, DEVICE_LIST, INDEX, MAP_LIST, PREFERENCES,
    PROTOCOL_LIST, SETTINGS,
};
pub use key::KeyName;
pub use model::{
    Action, Activity, ActivityId, Assignment, Button, Command, Configuration, Device, DeviceId,
    Press,
};
