//! Changes to the configuration files: renaming an activity or a device.
//!
//! An edit changes the files as the Touch sent them, not the parsed [`Configuration`], so every
//! value McHarmony does not read stays as it was. An edited file is written again from its parsed
//! JSON, so the keys of its objects come in the order of their names. The Touch encodes every
//! resource of a sync again before it stores it, so that order never reaches its files. The keys
//! below are the ones `raw.rs` reads through its `serde` attributes, which cannot name a constant.
//!
//! [`Configuration`]: crate::model::Configuration

use serde_json::Value;

use crate::error::Error;
use crate::files::{ACTIVITY_LIST, ConfigurationFiles, DEVICE_LIST};
use crate::model::{ActivityId, DeviceId};

/// The list of activities in `ActivityList.json`.
const ACTIVITIES_KEY: &str = "Activities";

/// The list of devices in `DeviceList.json`.
const DEVICES_KEY: &str = "DevicesWithFeatures";

/// The settings of a device in an entry of `DeviceList.json`.
const DEVICE_KEY: &str = "Device";

/// The id of an activity or a device.
const ID_KEY: &str = "Id-";

/// The name the remote shows for an activity or a device.
const NAME_KEY: &str = "Name";

/// One change to the configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Gives an activity a new name.
    RenameActivity {
        /// The activity to rename.
        activity: ActivityId,
        /// The new name.
        name: String,
    },
    /// Gives a device a new name.
    RenameDevice {
        /// The device to rename.
        device: DeviceId,
        /// The new name.
        name: String,
    },
}

impl ConfigurationFiles {
    /// Returns a copy of the files with `edit` applied.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingFile`] or [`Error::Malformed`] when a file the edit changes or
    /// checks against is missing or no JSON, [`Error::UnknownActivity`] or
    /// [`Error::UnknownDevice`] when the edit names an activity or a device the configuration does
    /// not hold, and [`Error::EmptyName`] when a new name is nothing but white space.
    pub fn apply(&self, edit: &Edit) -> Result<Self, Error> {
        match edit {
            Edit::RenameActivity { activity, name } => {
                self.rename_activity(*activity, trimmed(name)?)
            }
            Edit::RenameDevice { device, name } => self.rename_device(*device, trimmed(name)?),
        }
    }

    /// Returns a copy of the files with the `Name` of `activity` in `ActivityList.json` set to
    /// `name`.
    fn rename_activity(&self, activity: ActivityId, name: &str) -> Result<Self, Error> {
        let mut list = document(self, ACTIVITY_LIST)?;
        let entry = items(&mut list, ACTIVITIES_KEY)
            .find(|entry| has_id(entry, ID_KEY, activity.0))
            .ok_or(Error::UnknownActivity(activity))?;
        set(entry, NAME_KEY, Value::from(name));
        Ok(self.with(ACTIVITY_LIST, encode(&list)))
    }

    /// Returns a copy of the files with the `Name` of `device` in `DeviceList.json` set to `name`.
    fn rename_device(&self, device: DeviceId, name: &str) -> Result<Self, Error> {
        let mut list = document(self, DEVICE_LIST)?;
        let settings = device_entry(&mut list, device)?
            .get_mut(DEVICE_KEY)
            .ok_or(Error::UnknownDevice(device))?;
        set(settings, NAME_KEY, Value::from(name));
        Ok(self.with(DEVICE_LIST, encode(&list)))
    }
}

/// Returns `name` without the white space around it.
///
/// # Errors
///
/// Returns [`Error::EmptyName`] when nothing is left.
fn trimmed(name: &str) -> Result<&str, Error> {
    let name = name.trim();
    if name.is_empty() {
        Err(Error::EmptyName)
    } else {
        Ok(name)
    }
}

/// Returns the entry of `device` in the parsed `DeviceList.json`, the object that holds its
/// `Device` settings and its `Commands`.
///
/// # Errors
///
/// Returns [`Error::UnknownDevice`] when the list holds no device with that id.
fn device_entry(list: &mut Value, device: DeviceId) -> Result<&mut Value, Error> {
    items(list, DEVICES_KEY)
        .find(|entry| {
            entry
                .get(DEVICE_KEY)
                .is_some_and(|settings| has_id(settings, ID_KEY, device.0))
        })
        .ok_or(Error::UnknownDevice(device))
}

/// Parses the file `name` of `files` as JSON.
///
/// # Errors
///
/// Returns [`Error::MissingFile`] when `files` lacks the file, and [`Error::Malformed`] when it is
/// no JSON.
fn document(files: &ConfigurationFiles, name: &'static str) -> Result<Value, Error> {
    let text = files.get(name).ok_or(Error::MissingFile(name))?;
    serde_json::from_str(text).map_err(|error| Error::Malformed(name, error))
}

/// Writes `document` in the form the Touch writes its files: on one line, with every `/` written
/// as `\/`. A `/` can only stand inside a JSON string, so escaping every one keeps the JSON valid
/// and its value unchanged.
fn encode(document: &Value) -> String {
    document.to_string().replace('/', r"\/")
}

/// Returns the items of the list under `key` of `object`, none when the key is missing or holds
/// no list.
fn items<'a>(object: &'a mut Value, key: &str) -> impl Iterator<Item = &'a mut Value> {
    object
        .get_mut(key)
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
}

/// Returns whether `object` holds the id `id` under `key`.
fn has_id(object: &Value, key: &str, id: u64) -> bool {
    object.get(key).and_then(Value::as_u64) == Some(id)
}

/// Sets `key` of `object` to `value`. Nothing happens when `object` is no JSON object.
fn set(object: &mut Value, key: &str, value: Value) {
    if let Some(fields) = object.as_object_mut() {
        fields.insert(key.to_owned(), value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, RECEIVER, TV, WATCH_TV};
    use crate::model::Configuration;

    /// Applies `edit` to the fixtures, which must succeed.
    fn edited(edit: &Edit) -> ConfigurationFiles {
        fixtures::files().apply(edit).expect("the edit applies")
    }

    /// Parses `files`, which must succeed.
    fn parsed(files: &ConfigurationFiles) -> Configuration {
        Configuration::parse(files).expect("the edited files parse")
    }

    /// A renamed activity carries its new name, and nothing else of the configuration changes.
    #[test]
    fn renames_an_activity() {
        let files = edited(&Edit::RenameActivity {
            activity: WATCH_TV,
            name: "Fernsehen".to_owned(),
        });
        let mut expected = parsed(&fixtures::files());
        expected.activities[0].name = Some("Fernsehen".to_owned());
        assert_eq!(parsed(&files), expected);
    }

    /// A renamed device carries its new name, and nothing else of the configuration changes.
    #[test]
    fn renames_a_device() {
        let files = edited(&Edit::RenameDevice {
            device: TV,
            name: "Wohnzimmer-TV".to_owned(),
        });
        let mut expected = parsed(&fixtures::files());
        assert_eq!(expected.devices[1].id, TV);
        expected.devices[1].name = Some("Wohnzimmer-TV".to_owned());
        assert_eq!(parsed(&files), expected);
        assert_eq!(parsed(&files).devices[0].id, RECEIVER);
    }

    /// A name is stored without the white space around it, and a name that is nothing but white
    /// space is refused, since the remote would show an empty entry.
    #[test]
    fn trims_a_new_name_and_refuses_an_empty_one() {
        let files = edited(&Edit::RenameActivity {
            activity: WATCH_TV,
            name: "  Kino \n".to_owned(),
        });
        let activity = parsed(&files).activity(WATCH_TV).cloned();
        assert_eq!(
            activity.and_then(|activity| activity.name).as_deref(),
            Some("Kino")
        );
        for edit in [
            Edit::RenameActivity {
                activity: WATCH_TV,
                name: " \t".to_owned(),
            },
            Edit::RenameDevice {
                device: TV,
                name: String::new(),
            },
        ] {
            assert!(matches!(
                fixtures::files().apply(&edit),
                Err(Error::EmptyName)
            ));
        }
    }

    /// Returns the JSON of the file `name` of `files`, which must be there and parse.
    fn json(files: &ConfigurationFiles, name: &'static str) -> Value {
        document(files, name).expect("the file is JSON")
    }

    /// An edited file differs from the file the Touch sent only in the edited value, fields
    /// McHarmony does not read included, and every other file stays byte for byte. It is written
    /// on one line with every `/` as `\/`, as the Touch writes its files.
    #[test]
    fn changes_an_edited_file_only_where_it_is_edited() {
        let files = edited(&Edit::RenameDevice {
            device: TV,
            name: "Wohnzimmer-TV".to_owned(),
        });
        let original = fixtures::files();
        let mut expected = json(&original, DEVICE_LIST);
        expected[DEVICES_KEY][1][DEVICE_KEY][NAME_KEY] = Value::from("Wohnzimmer-TV");
        assert_eq!(json(&files, DEVICE_LIST), expected);
        let text = files.get(DEVICE_LIST).unwrap_or_default();
        assert!(!text.contains('\n'));
        assert!(text.contains(r#""DeviceAddedDate":"\/Date(1400000000000+0000)\/""#));
        for name in original.names().filter(|name| *name != DEVICE_LIST) {
            assert_eq!(files.get(name), original.get(name), "{name}");
        }
    }

    /// An activity or a device the configuration does not hold is reported by its id.
    #[test]
    fn refuses_to_rename_what_does_not_exist() {
        let unknown_activity = fixtures::files().apply(&Edit::RenameActivity {
            activity: ActivityId(7),
            name: "Kino".to_owned(),
        });
        assert!(matches!(
            unknown_activity,
            Err(Error::UnknownActivity(ActivityId(7)))
        ));
        let unknown_device = fixtures::files().apply(&Edit::RenameDevice {
            device: DeviceId(7),
            name: "Beamer".to_owned(),
        });
        assert!(matches!(
            unknown_device,
            Err(Error::UnknownDevice(DeviceId(7)))
        ));
    }
}
