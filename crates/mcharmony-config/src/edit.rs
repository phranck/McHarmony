//! Changes to the configuration files: renaming an activity or a device, and making a press of a
//! physical key send a command of a device or do nothing.
//!
//! A key holds a long or a double press only beside a press, because the remote's loader makes
//! the long press of a key without a press its press. So a key's long or double press is assigned
//! only once the key has a press, and its press is removed only once neither does something.
//!
//! A key's press sends a command of one of the activity's devices in an activity's map, and of the
//! device itself in a device's map, as every action of the measured configuration does. The command
//! is one the device lists in `DeviceList.json`, because the remote's engine knows a device's
//! commands from that list only, each under its name. `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`
//! describes under `MapList.json` what the remote reads from a map.
//!
//! An edit changes the files as the Touch sent them, not the parsed [`Configuration`], so every
//! value McHarmony does not read stays as it was. An edited file is written again from its parsed
//! JSON, so the keys of its objects come in the order of their names. The Touch encodes every
//! resource of a sync again before it stores it, so that order never reaches its files. The keys
//! below are the ones `raw.rs` reads through its `serde` attributes, which cannot name a constant.
//!
//! [`Configuration`]: crate::model::Configuration

use std::fmt;

use serde_json::{Value, json};

use crate::error::Error;
use crate::files::{ACTIVITY_LIST, ConfigurationFiles, DEVICE_LIST, MAP_LIST};
use crate::key::KeyName;
use crate::model::{ActivityId, DeviceId, Press};

/// The list of activities in `ActivityList.json`.
const ACTIVITIES_KEY: &str = "Activities";

/// The list of devices in `DeviceList.json`.
const DEVICES_KEY: &str = "DevicesWithFeatures";

/// The settings of a device in an entry of `DeviceList.json`.
const DEVICE_KEY: &str = "Device";

/// The id of an activity or a device.
const ID_KEY: &str = "Id-";

/// The name the remote shows for an activity or a device, and the name of a command.
const NAME_KEY: &str = "Name";

/// The roles of an activity, each naming the device behind it.
const ROLES_KEY: &str = "Roles";

/// The device of a role or of a button map, and the device an action sends a command to.
const DEVICE_ID_KEY: &str = "DeviceId-";

/// The commands of a device in an entry of `DeviceList.json`.
const COMMANDS_KEY: &str = "Commands";

/// The id of a command's function, which the remote uses to pick the command's icon.
const FUNCTION_ID_KEY: &str = "FunctionId-";

/// The key a command carries instead of [`FUNCTION_ID_KEY`] when it has no function id, always
/// with `null`.
const NO_FUNCTION_ID_KEY: &str = "FunctionId";

/// The list of button maps in `MapList.json`.
const MAPS_KEY: &str = "ButtonMaps";

/// The activity a button map belongs to.
const ACTIVITY_ID_KEY: &str = "ActivityId-";

/// The buttons of a button map.
const BUTTONS_KEY: &str = "Buttons";

/// The kind of a button map, a button or an action.
const TYPE_KEY: &str = "__type";

/// The kind of a button map that belongs to an activity.
const ACTIVITY_MAP_TYPE: &str = "ActivityButtonMap";

/// The kind of a button map that belongs to a device.
const DEVICE_MAP_TYPE: &str = "DeviceButtonMap";

/// The kind of a button that is a physical key.
const KEY_TYPE: &str = "HardRemoteButton";

/// The name of a physical key, such as `VolumeUp`.
const BUTTON_KEY_KEY: &str = "ButtonKey";

/// The id of a button. A key McHarmony adds carries [`NO_BUTTON_ID`].
const BUTTON_ID_KEY: &str = "ButtonId";

/// The `ButtonId` of a key McHarmony adds, as the keys of a device's map in the measured
/// configuration carry it. The remote's engine does not read it.
const NO_BUTTON_ID: u64 = 0;

/// The state of a button, which the remote's own editing sets to mark a button it added,
/// changed or removed.
const BUTTON_STATE_KEY: &str = "ButtonState";

/// The `ButtonState` the remote gives a button it builds itself before marking it as added,
/// which the buttons of the measured activity maps carry.
const UNCHANGED_BUTTON_STATE: u64 = 1;

/// The group of a button. The remote's engine puts a button of group 2 on the number pad.
const FUNCTION_GROUP_TYPE_KEY: &str = "FunctionGroupType";

/// The `FunctionGroupType` of a key, which every key of the measured configuration carries.
const KEY_FUNCTION_GROUP_TYPE: u64 = 0;

/// What a press of a button does.
const PRESS_KEY: &str = "ButtonAction";

/// What a long press of a button does.
const LONG_PRESS_KEY: &str = "ButtonLongPressAction";

/// What a double press of a button does.
const DOUBLE_PRESS_KEY: &str = "ButtonDoublePressAction";

/// The kind of an action that sends a command of a device.
const COMMAND_ACTION_TYPE: &str = "ButtonCommandAction";

/// The id of an action, 0 in every action of the measured configuration.
const ACTION_ID_KEY: &str = "Id";

/// The place of an action in a sequence, 0 in every action of the measured configuration.
const ACTION_ORDER_KEY: &str = "Order";

/// The value of [`ACTION_ID_KEY`] and [`ACTION_ORDER_KEY`] in an action McHarmony writes.
const ACTION_ID_AND_ORDER: u64 = 0;

/// The kind of press an action answers.
const EVENT_TYPE_KEY: &str = "EventType";

/// The `EventType` of a key's press in the measured configuration.
const PRESS_EVENT_TYPE: u64 = 1;

/// The `EventType` of every long press in the measured configuration.
const LONG_PRESS_EVENT_TYPE: u64 = 2;

/// The `EventType` of every double press in the measured configuration.
const DOUBLE_PRESS_EVENT_TYPE: u64 = 3;

/// The name of the command an action sends.
const COMMAND_NAME_KEY: &str = "CommandName";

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
    /// Makes a press of a physical key send a command of a device.
    Assign {
        /// The button map the key's assignment belongs to.
        map: MapOwner,
        /// The key.
        key: KeyName,
        /// The kind of press that sends the command.
        press: Press,
        /// The device that receives the command.
        device: DeviceId,
        /// The command's name, one of the device's commands.
        command: String,
    },
    /// Makes a press of a physical key do nothing.
    Unassign {
        /// The button map the key's assignment belongs to.
        map: MapOwner,
        /// The key.
        key: KeyName,
        /// The kind of press that no longer does anything.
        press: Press,
    },
}

/// The button map a key assignment belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapOwner {
    /// The map of an activity, its `ActivityButtonMap`.
    Activity(ActivityId),
    /// The map of a device shown on its own, its `DeviceButtonMap`.
    Device(DeviceId),
}

impl fmt::Display for MapOwner {
    /// Writes the owner of the map for people: the activity or the device with its id.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Activity(activity) => {
                write!(formatter, "the activity with the id {}", activity.0)
            }
            Self::Device(device) => write!(formatter, "the device with the id {}", device.0),
        }
    }
}

impl ConfigurationFiles {
    /// Returns a copy of the files with `edit` applied.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingFile`] or [`Error::Malformed`] when a file the edit changes or
    /// checks against is missing or no JSON, [`Error::UnknownActivity`] or
    /// [`Error::UnknownDevice`] when the edit names an activity or a device the configuration does
    /// not hold, and [`Error::EmptyName`] when a new name is nothing but white space. An
    /// assignment fails with [`Error::DeviceNotInMap`] when the map cannot send commands of the
    /// device, [`Error::UnknownCommand`] when the device lacks the command, and
    /// [`Error::NoButtonMap`] when `MapList.json` lacks the map, and [`Error::PressMissing`] when
    /// a long or double press goes to a key without a press. Removing one fails with
    /// [`Error::NoButtonMap`] as well, and with [`Error::PressNeeded`] when it removes the press
    /// of a key whose long or double press does something.
    pub fn apply(&self, edit: &Edit) -> Result<Self, Error> {
        match edit {
            Edit::RenameActivity { activity, name } => {
                self.rename_activity(*activity, checked_name(name)?)
            }
            Edit::RenameDevice { device, name } => self.rename_device(*device, checked_name(name)?),
            Edit::Assign {
                map,
                key,
                press,
                device,
                command,
            } => self.assign(*map, *key, *press, *device, command),
            Edit::Unassign { map, key, press } => self.unassign(*map, *key, *press),
        }
    }

    /// Returns a copy of the files in which `press` of `key` in the button map of `map` sends
    /// `command` of `device`. A key the map holds no entry for gets one.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PressMissing`] when `press` is a long or double press and the key has no
    /// press, besides the errors [`ConfigurationFiles::apply`] names for an assignment.
    fn assign(
        &self,
        map: MapOwner,
        key: KeyName,
        press: Press,
        device: DeviceId,
        command: &str,
    ) -> Result<Self, Error> {
        self.check_device_in_map(map, device)?;
        let action = self.command_action(press, device, command)?;
        let mut maps = document(self, MAP_LIST)?;
        let buttons = map_buttons(&mut maps, map)?;
        let entry = buttons.iter_mut().find(|button| is_key(button, key));
        let has_press = entry
            .as_ref()
            .is_some_and(|button| does_something(button, Press::Short));
        if press != Press::Short && !has_press {
            return Err(Error::PressMissing(key));
        }
        match entry {
            Some(button) => set(button, press_field(press), action),
            None => buttons.push(new_key(key, press, action)),
        }
        Ok(self.with(MAP_LIST, encode(&maps)))
    }

    /// Returns a copy of the files in which `press` of `key` in the button map of `map` does
    /// nothing. A key left without any press leaves the map, and the files stay as they are when
    /// the press does nothing already.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PressNeeded`] when `press` is the press of a key whose long or double
    /// press does something, and [`Error::NoButtonMap`] when `MapList.json` lacks the map.
    fn unassign(&self, map: MapOwner, key: KeyName, press: Press) -> Result<Self, Error> {
        let mut maps = document(self, MAP_LIST)?;
        let buttons = map_buttons(&mut maps, map)?;
        let Some(index) = buttons
            .iter()
            .position(|button| is_key(button, key) && does_something(button, press))
        else {
            return Ok(self.clone());
        };
        if press == Press::Short
            && [Press::Long, Press::Double]
                .into_iter()
                .any(|other| does_something(&buttons[index], other))
        {
            return Err(Error::PressNeeded(key));
        }
        set(&mut buttons[index], press_field(press), Value::Null);
        if Press::ALL
            .into_iter()
            .all(|press| !does_something(&buttons[index], press))
        {
            buttons.remove(index);
        }
        Ok(self.with(MAP_LIST, encode(&maps)))
    }

    /// Checks that a key of the button map of `map` may send commands of `device`: the device
    /// plays a role in the map's activity, or is the map's own device.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DeviceNotInMap`] when it may not, and [`Error::UnknownActivity`] when the
    /// map's activity is not in `ActivityList.json`.
    fn check_device_in_map(&self, map: MapOwner, device: DeviceId) -> Result<(), Error> {
        let allowed = match map {
            MapOwner::Device(owner) => owner == device,
            MapOwner::Activity(activity) => {
                let mut list = document(self, ACTIVITY_LIST)?;
                items(activity_entry(&mut list, activity)?, ROLES_KEY)
                    .any(|role| has_id(role, DEVICE_ID_KEY, device.0))
            }
        };
        if allowed {
            Ok(())
        } else {
            Err(Error::DeviceNotInMap(device))
        }
    }

    /// Returns the action that sends `command` of `device` on `press`, in the form of the actions
    /// of the measured configuration, with the function id of the command.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownDevice`] when `DeviceList.json` lacks the device, and
    /// [`Error::UnknownCommand`] when the device lacks the command.
    fn command_action(
        &self,
        press: Press,
        device: DeviceId,
        command: &str,
    ) -> Result<Value, Error> {
        let mut list = document(self, DEVICE_LIST)?;
        let found = items(device_entry(&mut list, device)?, COMMANDS_KEY)
            .find(|entry| entry.get(NAME_KEY).and_then(Value::as_str) == Some(command))
            .ok_or_else(|| Error::UnknownCommand {
                device,
                command: command.to_owned(),
            })?;
        let (function_key, function_id) = match found.get(FUNCTION_ID_KEY) {
            Some(function_id) => (FUNCTION_ID_KEY, function_id.clone()),
            None => (NO_FUNCTION_ID_KEY, Value::Null),
        };
        let mut action = json!({
            TYPE_KEY: COMMAND_ACTION_TYPE,
            ACTION_ID_KEY: ACTION_ID_AND_ORDER,
            ACTION_ORDER_KEY: ACTION_ID_AND_ORDER,
            EVENT_TYPE_KEY: event_type(press),
            DEVICE_ID_KEY: device.0,
            COMMAND_NAME_KEY: command,
        });
        set(&mut action, function_key, function_id);
        Ok(action)
    }

    /// Returns a copy of the files with the `Name` of `activity` in `ActivityList.json` set to
    /// `name`.
    fn rename_activity(&self, activity: ActivityId, name: &str) -> Result<Self, Error> {
        let mut list = document(self, ACTIVITY_LIST)?;
        set(
            activity_entry(&mut list, activity)?,
            NAME_KEY,
            Value::from(name),
        );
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

/// Returns `name` as an activity or a device gets it: without the white space around it. The
/// window offers to keep a new name only when this accepts it.
///
/// # Errors
///
/// Returns [`Error::EmptyName`] when nothing is left, since the remote would show an empty entry.
pub fn checked_name(name: &str) -> Result<&str, Error> {
    let name = name.trim();
    if name.is_empty() {
        Err(Error::EmptyName)
    } else {
        Ok(name)
    }
}

/// Returns the field of a button that says what `press` does.
fn press_field(press: Press) -> &'static str {
    match press {
        Press::Short => PRESS_KEY,
        Press::Long => LONG_PRESS_KEY,
        Press::Double => DOUBLE_PRESS_KEY,
    }
}

/// Returns the `EventType` of an action that answers `press`.
fn event_type(press: Press) -> u64 {
    match press {
        Press::Short => PRESS_EVENT_TYPE,
        Press::Long => LONG_PRESS_EVENT_TYPE,
        Press::Double => DOUBLE_PRESS_EVENT_TYPE,
    }
}

/// Returns whether `press` of `button` does something, which the remote's engine takes it to do
/// when the field holds a JSON object.
fn does_something(button: &Value, press: Press) -> bool {
    button.get(press_field(press)).is_some_and(Value::is_object)
}

/// Returns whether `button` is the physical key `key`.
fn is_key(button: &Value, key: KeyName) -> bool {
    button.get(TYPE_KEY).and_then(Value::as_str) == Some(KEY_TYPE)
        && button.get(BUTTON_KEY_KEY).and_then(Value::as_str) == Some(key.as_str())
}

/// Returns a new entry for the physical key `key` whose `press` does `action`.
fn new_key(key: KeyName, press: Press, action: Value) -> Value {
    let mut button = json!({
        TYPE_KEY: KEY_TYPE,
        BUTTON_ID_KEY: NO_BUTTON_ID,
        BUTTON_KEY_KEY: key.as_str(),
        BUTTON_STATE_KEY: UNCHANGED_BUTTON_STATE,
        FUNCTION_GROUP_TYPE_KEY: KEY_FUNCTION_GROUP_TYPE,
        PRESS_KEY: null,
        LONG_PRESS_KEY: null,
        DOUBLE_PRESS_KEY: null,
    });
    set(&mut button, press_field(press), action);
    button
}

/// Returns the buttons of the button map of `map` in the parsed `MapList.json`.
///
/// # Errors
///
/// Returns [`Error::NoButtonMap`] when the list holds no such map, or the map no list of buttons.
fn map_buttons(maps: &mut Value, map: MapOwner) -> Result<&mut Vec<Value>, Error> {
    let (kind, owner_key, owner) = match map {
        MapOwner::Activity(activity) => (ACTIVITY_MAP_TYPE, ACTIVITY_ID_KEY, activity.0),
        MapOwner::Device(device) => (DEVICE_MAP_TYPE, DEVICE_ID_KEY, device.0),
    };
    items(maps, MAPS_KEY)
        .find(|entry| {
            entry.get(TYPE_KEY).and_then(Value::as_str) == Some(kind)
                && has_id(entry, owner_key, owner)
        })
        .and_then(|entry| entry.get_mut(BUTTONS_KEY))
        .and_then(Value::as_array_mut)
        .ok_or(Error::NoButtonMap(map))
}

/// Returns the entry of `activity` in the parsed `ActivityList.json`, the object that holds its
/// `Name` and its `Roles`.
///
/// # Errors
///
/// Returns [`Error::UnknownActivity`] when the list holds no activity with that id.
fn activity_entry(list: &mut Value, activity: ActivityId) -> Result<&mut Value, Error> {
    items(list, ACTIVITIES_KEY)
        .find(|entry| has_id(entry, ID_KEY, activity.0))
        .ok_or(Error::UnknownActivity(activity))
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
    use crate::fixtures::{self, LISTEN_TO_MUSIC, RECEIVER, TV, WATCH_TV};
    use crate::model::{Action, Assignment, Button, Configuration};

    /// An id that no activity and no device of the fixtures has.
    const UNKNOWN_ID: u64 = 7;

    /// Applies `edit` to the fixtures, which must succeed.
    fn edited(edit: &Edit) -> ConfigurationFiles {
        fixtures::files().apply(edit).expect("the edit applies")
    }

    /// Parses `files`, which must succeed.
    fn parsed(files: &ConfigurationFiles) -> Configuration {
        Configuration::parse(files).expect("the edited files parse")
    }

    /// Returns the key named `name`, which the Touch must have.
    fn key(name: &str) -> KeyName {
        KeyName::of(name).expect("a key of the Touch")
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
        assert!(matches!(checked_name(" Kino "), Ok("Kino")));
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
            activity: ActivityId(UNKNOWN_ID),
            name: "Kino".to_owned(),
        });
        assert!(matches!(
            unknown_activity,
            Err(Error::UnknownActivity(ActivityId(UNKNOWN_ID)))
        ));
        let unknown_device = fixtures::files().apply(&Edit::RenameDevice {
            device: DeviceId(UNKNOWN_ID),
            name: "Beamer".to_owned(),
        });
        assert!(matches!(
            unknown_device,
            Err(Error::UnknownDevice(DeviceId(UNKNOWN_ID)))
        ));
    }

    /// Returns the edit that makes `press` of the key `name` in the map of `map` send `command`
    /// of `device`.
    fn assign(map: MapOwner, name: &str, press: Press, device: DeviceId, command: &str) -> Edit {
        Edit::Assign {
            map,
            key: key(name),
            press,
            device,
            command: command.to_owned(),
        }
    }

    /// Returns the edit that makes `press` of the key `name` in the map of Watch TV send
    /// `command` of `device`.
    fn assign_in_watch_tv(name: &str, press: Press, device: DeviceId, command: &str) -> Edit {
        assign(MapOwner::Activity(WATCH_TV), name, press, device, command)
    }

    /// Returns the edit that makes `press` of the key `name` in the map of `map` do nothing.
    fn unassign(map: MapOwner, name: &str, press: Press) -> Edit {
        Edit::Unassign {
            map,
            key: key(name),
            press,
        }
    }

    /// Returns the edit that makes `press` of the key `name` in the map of Watch TV do nothing.
    fn unassign_in_watch_tv(name: &str, press: Press) -> Edit {
        unassign(MapOwner::Activity(WATCH_TV), name, press)
    }

    /// Returns the assignment of the key `name` among `buttons`, or `None` when they hold no entry
    /// for it.
    fn key_in(buttons: &[Assignment], name: &str) -> Option<Assignment> {
        buttons
            .iter()
            .find(|assignment| assignment.button == Button::Key(name.to_owned()))
            .cloned()
    }

    /// Returns the assignment of the key `name` in the map of Watch TV in `files`, or `None` when
    /// the map holds no entry for it.
    fn watch_tv_key(files: &ConfigurationFiles, name: &str) -> Option<Assignment> {
        key_in(
            &parsed(files).activity(WATCH_TV).expect("Watch TV").buttons,
            name,
        )
    }

    /// Returns the raw entry of the key `name` in the first map of `MapList.json` in `files`, the
    /// map of Watch TV.
    fn raw_watch_tv_key(files: &ConfigurationFiles, name: &str) -> Value {
        json(files, MAP_LIST)[MAPS_KEY][0][BUTTONS_KEY]
            .as_array()
            .expect("the map lists its buttons")
            .iter()
            .find(|button| button[BUTTON_KEY_KEY] == name)
            .cloned()
            .expect("the map holds the key")
    }

    /// An action that sends `command` to `device`.
    fn send(device: DeviceId, command: &str) -> Action {
        Action::Command {
            device,
            command: command.to_owned(),
        }
    }

    /// A press of a key that already does something sends the new command, and its other presses
    /// stay. The action is written as the Touch's files write a key's press: with `EventType` 1,
    /// the `FunctionId-` of the command, and `Id` and `Order` 0.
    #[test]
    fn assigns_a_command_to_the_press_of_a_key() {
        let files = edited(&assign_in_watch_tv(
            "VolumeMute",
            Press::Short,
            RECEIVER,
            "PowerToggle",
        ));
        let assignment = watch_tv_key(&files, "VolumeMute").expect("the key is assigned");
        assert_eq!(assignment.press, Some(send(RECEIVER, "PowerToggle")));
        assert_eq!(assignment.long_press, Some(send(RECEIVER, "VolumeDown")));
        assert_eq!(
            raw_watch_tv_key(&files, "VolumeMute")[PRESS_KEY],
            json!({TYPE_KEY: COMMAND_ACTION_TYPE, ACTION_ID_KEY: 0, ACTION_ORDER_KEY: 0, EVENT_TYPE_KEY: 1, DEVICE_ID_KEY: 3_000_002, COMMAND_NAME_KEY: "PowerToggle", FUNCTION_ID_KEY: 11})
        );
    }

    /// A long press and a double press carry `EventType` 2 and 3, as every long and double press
    /// of the measured configuration does.
    #[test]
    fn assigns_a_long_and_a_double_press() {
        let long = edited(&assign_in_watch_tv("VolumeUp", Press::Long, TV, "Guide"));
        let double = long
            .apply(&assign_in_watch_tv(
                "VolumeUp",
                Press::Double,
                RECEIVER,
                "Mute",
            ))
            .expect("the edit applies");
        let assignment = watch_tv_key(&double, "VolumeUp").expect("the key is assigned");
        assert_eq!(assignment.press, Some(send(RECEIVER, "VolumeUp")));
        assert_eq!(assignment.long_press, Some(send(TV, "Guide")));
        assert_eq!(assignment.double_press, Some(send(RECEIVER, "Mute")));
        let raw = raw_watch_tv_key(&double, "VolumeUp");
        assert_eq!(raw[LONG_PRESS_KEY][EVENT_TYPE_KEY], 2);
        assert_eq!(raw[DOUBLE_PRESS_KEY][EVENT_TYPE_KEY], 3);
    }

    /// A key without a press gets no long and no double press, because the remote would make a
    /// lone long press the key's press. Nothing of the files changes.
    #[test]
    fn refuses_a_long_or_double_press_without_a_press() {
        for press in [Press::Long, Press::Double] {
            assert!(matches!(
                fixtures::files().apply(&assign_in_watch_tv("Play", press, TV, "ChannelUp")),
                Err(Error::PressMissing(refused)) if refused == key("Play")
            ));
        }
    }

    /// A key the map holds no entry for gets one, in the form the Touch gives a key it adds
    /// itself: `ButtonState` 1, `FunctionGroupType` 0, and `ButtonId` 0 as the keys of a device's
    /// map carry it.
    #[test]
    fn adds_a_key_the_map_does_not_hold() {
        assert_eq!(watch_tv_key(&fixtures::files(), "Play"), None);
        let files = edited(&assign_in_watch_tv("Play", Press::Short, TV, "ChannelUp"));
        let assignment = watch_tv_key(&files, "Play").expect("the key is assigned");
        assert_eq!(
            (
                assignment.press,
                assignment.long_press,
                assignment.double_press
            ),
            (Some(send(TV, "ChannelUp")), None, None)
        );
        let mut raw = raw_watch_tv_key(&files, "Play");
        raw[PRESS_KEY] = Value::Null;
        assert_eq!(
            raw,
            json!({TYPE_KEY: KEY_TYPE, BUTTON_ID_KEY: 0, BUTTON_KEY_KEY: "Play", BUTTON_STATE_KEY: 1, FUNCTION_GROUP_TYPE_KEY: 0, PRESS_KEY: null, LONG_PRESS_KEY: null, DOUBLE_PRESS_KEY: null})
        );
    }

    /// A command whose `FunctionId` is `null`, as on a device of the measured configuration, is
    /// sent by an action that carries the same `"FunctionId": null`.
    #[test]
    fn copies_a_missing_function_id() {
        let devices = fixtures::files()
            .get(DEVICE_LIST)
            .expect("the fixtures hold the device list")
            .replace(
                r#""Name":"Mute","CommandTypeId":"Mute","FunctionId-":22"#,
                r#""Name":"Mute","CommandTypeId":"Mute","FunctionId":null"#,
            );
        let files = fixtures::files_with(DEVICE_LIST, &devices)
            .apply(&assign_in_watch_tv(
                "VolumeUp",
                Press::Short,
                RECEIVER,
                "Mute",
            ))
            .expect("the edit applies");
        let action = &raw_watch_tv_key(&files, "VolumeUp")[PRESS_KEY];
        assert_eq!(action.get(NO_FUNCTION_ID_KEY), Some(&Value::Null));
        assert_eq!(action.get(FUNCTION_ID_KEY), None);
    }

    /// A device's own map takes a command of the device and loses it again. A map left without
    /// keys stays a map.
    #[test]
    fn assigns_and_removes_a_key_in_the_map_of_a_device() {
        let tv = MapOwner::Device(TV);
        let files = edited(&assign(tv, "Play", Press::Short, TV, "Guide"));
        let buttons = parsed(&files).device(TV).expect("the TV").buttons.clone();
        assert_eq!(
            key_in(&buttons, "Play").and_then(|assignment| assignment.press),
            Some(send(TV, "Guide"))
        );
        let files = edited(&unassign(tv, "ChannelUp", Press::Short));
        let configuration = parsed(&files);
        let device = configuration.device(TV).expect("the TV");
        assert_eq!(device.buttons, []);
        assert!(device.has_button_map);
    }

    /// An activity's key sends only commands of the activity's devices, a device's key only the
    /// device's own, and only commands the device has. A map the configuration lacks is reported.
    #[test]
    fn refuses_a_command_the_map_cannot_send() {
        let listen = assign(
            MapOwner::Activity(LISTEN_TO_MUSIC),
            "Play",
            Press::Short,
            TV,
            "Guide",
        );
        assert!(matches!(
            fixtures::files().apply(&listen),
            Err(Error::DeviceNotInMap(TV))
        ));
        let tv = assign(MapOwner::Device(TV), "Play", Press::Short, RECEIVER, "Mute");
        assert!(matches!(
            fixtures::files().apply(&tv),
            Err(Error::DeviceNotInMap(RECEIVER))
        ));
        let unknown = assign_in_watch_tv("Play", Press::Short, TV, "Mute");
        assert!(matches!(
            fixtures::files().apply(&unknown),
            Err(Error::UnknownCommand { device: TV, ref command }) if command == "Mute"
        ));
        let receiver = assign(
            MapOwner::Device(RECEIVER),
            "Play",
            Press::Short,
            RECEIVER,
            "Mute",
        );
        assert!(matches!(
            fixtures::files().apply(&receiver),
            Err(Error::NoButtonMap(MapOwner::Device(RECEIVER)))
        ));
    }

    /// An assignment to the map of an activity or a device the configuration does not hold names
    /// the missing one, and removing a press from a map the configuration lacks names the map.
    #[test]
    fn refuses_to_change_a_map_that_does_not_exist() {
        let unknown_activity = assign(
            MapOwner::Activity(ActivityId(UNKNOWN_ID)),
            "Play",
            Press::Short,
            TV,
            "Guide",
        );
        assert!(matches!(
            fixtures::files().apply(&unknown_activity),
            Err(Error::UnknownActivity(ActivityId(UNKNOWN_ID)))
        ));
        let unknown = DeviceId(UNKNOWN_ID);
        let unknown_device = assign(
            MapOwner::Device(unknown),
            "Play",
            Press::Short,
            unknown,
            "Guide",
        );
        assert!(matches!(
            fixtures::files().apply(&unknown_device),
            Err(Error::UnknownDevice(DeviceId(UNKNOWN_ID)))
        ));
        let removal = unassign(MapOwner::Device(RECEIVER), "Play", Press::Short);
        let refused = fixtures::files().apply(&removal);
        assert!(matches!(
            refused,
            Err(Error::NoButtonMap(MapOwner::Device(RECEIVER)))
        ));
        assert_eq!(
            refused.map_err(|error| error.to_string()).err().as_deref(),
            Some("the configuration has no button map of the device with the id 3000002")
        );
    }

    /// An edit of a key fails with the file it needs when `MapList.json` is missing or no JSON.
    #[test]
    fn refuses_to_change_a_missing_or_broken_map_list() {
        let edit = assign_in_watch_tv("Play", Press::Short, TV, "Guide");
        assert!(matches!(
            fixtures::files().without(MAP_LIST).apply(&edit),
            Err(Error::MissingFile(MAP_LIST))
        ));
        assert!(matches!(
            fixtures::files_with(MAP_LIST, "{").apply(&edit),
            Err(Error::Malformed(MAP_LIST, _))
        ));
    }

    /// Removing one press of a key leaves its other presses.
    #[test]
    fn removes_one_press_of_a_key() {
        let files = edited(&unassign_in_watch_tv("VolumeMute", Press::Long));
        let assignment = watch_tv_key(&files, "VolumeMute").expect("the key is assigned");
        assert_eq!(assignment.press, Some(send(RECEIVER, "Mute")));
        assert_eq!(assignment.long_press, None);
        assert_eq!(
            raw_watch_tv_key(&files, "VolumeMute")[LONG_PRESS_KEY],
            Value::Null
        );
    }

    /// The press of a key stays while its long press does something, and goes once the long
    /// press is gone.
    #[test]
    fn keeps_the_press_beside_a_long_press() {
        assert!(matches!(
            fixtures::files().apply(&unassign_in_watch_tv("VolumeMute", Press::Short)),
            Err(Error::PressNeeded(refused)) if refused == key("VolumeMute")
        ));
        let files = edited(&unassign_in_watch_tv("VolumeMute", Press::Long))
            .apply(&unassign_in_watch_tv("VolumeMute", Press::Short))
            .expect("the edit applies");
        assert_eq!(watch_tv_key(&files, "VolumeMute"), None);
    }

    /// A key whose last press is removed leaves the map, since no key of the measured
    /// configuration has an entry without an action.
    #[test]
    fn removes_a_key_without_presses_from_the_map() {
        let files = edited(&unassign_in_watch_tv("VolumeUp", Press::Short));
        assert_eq!(watch_tv_key(&files, "VolumeUp"), None);
        let count = |files: &ConfigurationFiles| {
            parsed(files)
                .activity(WATCH_TV)
                .map(|activity| activity.buttons.len())
        };
        let before = count(&fixtures::files()).expect("Watch TV");
        assert_eq!(count(&files), Some(before - 1));
    }

    /// Removing a press that does nothing leaves the files as they are.
    #[test]
    fn removing_a_press_that_does_nothing_changes_nothing() {
        for edit in [
            unassign_in_watch_tv("VolumeUp", Press::Double),
            unassign_in_watch_tv("Play", Press::Short),
        ] {
            assert_eq!(edited(&edit), fixtures::files());
        }
    }
}
