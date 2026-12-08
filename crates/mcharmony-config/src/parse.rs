//! Turns the configuration files into a [`Configuration`].

use std::collections::HashMap;

use serde::de::DeserializeOwned;

use crate::error::Error;
use crate::files::{ACTIVITY_LIST, ConfigurationFiles, DEVICE_LIST, MAP_LIST};
use crate::model::{
    Action, Activity, ActivityId, Assignment, Button, Command, Configuration, Device, DeviceId,
};
use crate::raw::{
    ActivityList, DeviceList, MapList, RawAction, RawActivity, RawButton, RawButtonKind,
    RawButtonMap, RawDevice,
};

impl Configuration {
    /// Parses the devices, activities, commands and button assignments from `files`.
    ///
    /// Devices are ordered by `DeviceOrder` and then by name, activities by `ActivityOrder`, and
    /// an item without its order comes after those with one. A button map, a button or an action
    /// of a kind McHarmony does not know is skipped, so that a configuration with something new in
    /// it still shows everything else. A field the format does not guarantee is `None` when it is
    /// missing or of another type, and an item that cannot be identified, such as a device
    /// without a valid id, is skipped while the rest is kept.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingFile`] when `files` lacks `DeviceList.json`, `ActivityList.json`
    /// or `MapList.json`, and [`Error::Malformed`] when one of them is no JSON or lacks its list
    /// of devices, activities or maps.
    pub fn parse(files: &ConfigurationFiles) -> Result<Self, Error> {
        let device_list: DeviceList = parse_file(files, DEVICE_LIST)?;
        let activity_list: ActivityList = parse_file(files, ACTIVITY_LIST)?;
        let map_list: MapList = parse_file(files, MAP_LIST)?;
        let mut maps = ButtonMaps::from(map_list);

        let mut devices: Vec<(Option<i64>, Device)> = device_list
            .devices
            .0
            .into_iter()
            .map(|entry| {
                let RawDevice {
                    id,
                    name,
                    manufacturer,
                    model,
                    kind,
                    order,
                } = entry.device;
                let id = DeviceId(id);
                let map = maps.devices.remove(&id);
                let device = Device {
                    id,
                    name,
                    manufacturer,
                    model,
                    kind,
                    commands: entry
                        .commands
                        .into_iter()
                        .map(|command| Command { name: command.name })
                        .collect(),
                    has_button_map: map.is_some(),
                    buttons: map.unwrap_or_default(),
                };
                (order, device)
            })
            .collect();
        devices.sort_by(|(first_order, first), (second_order, second)| {
            listed_first(*first_order)
                .cmp(&listed_first(*second_order))
                .then_with(|| first.name.cmp(&second.name))
        });

        let mut activities: Vec<(Option<i64>, Activity)> = activity_list
            .activities
            .0
            .into_iter()
            .map(|activity| (activity.order, activity_of(activity, &mut maps)))
            .collect();
        activities.sort_by_key(|(order, _)| listed_first(*order));

        Ok(Self {
            devices: devices.into_iter().map(|(_, device)| device).collect(),
            activities: activities
                .into_iter()
                .map(|(_, activity)| activity)
                .collect(),
        })
    }
}

/// The button assignments of `MapList.json`, by the activity or device they belong to.
#[derive(Default)]
struct ButtonMaps {
    /// The assignments of each activity's map.
    activities: HashMap<ActivityId, Vec<Assignment>>,
    /// The assignments of each device's map.
    devices: HashMap<DeviceId, Vec<Assignment>>,
}

impl From<MapList> for ButtonMaps {
    /// Sorts the maps of `map_list` by their owner and skips maps of an unknown kind.
    fn from(map_list: MapList) -> Self {
        let mut maps = Self::default();
        for map in map_list.maps.0 {
            match map {
                RawButtonMap::ActivityButtonMap { activity, buttons } => {
                    maps.activities
                        .insert(ActivityId(activity), assignments(buttons));
                }
                RawButtonMap::DeviceButtonMap { device, buttons } => {
                    maps.devices.insert(DeviceId(device), assignments(buttons));
                }
                RawButtonMap::Unknown => {}
            }
        }
        maps
    }
}

/// Returns the sort key of an item's place in a list of the remote: the places in their order,
/// and an item without a place after all of them.
fn listed_first(order: Option<i64>) -> (bool, Option<i64>) {
    (order.is_none(), order)
}

/// Parses the file `name` of `files` as JSON of the shape `Shape`.
///
/// # Errors
///
/// Returns [`Error::MissingFile`] when `files` lacks the file, and [`Error::Malformed`] when it is
/// not of the shape.
fn parse_file<Shape: DeserializeOwned>(
    files: &ConfigurationFiles,
    name: &'static str,
) -> Result<Shape, Error> {
    let text = files.get(name).ok_or(Error::MissingFile(name))?;
    serde_json::from_str(text).map_err(|error| Error::Malformed(name, error))
}

/// Turns a raw activity into an [`Activity`] and takes its button map out of `maps`.
///
/// Each device is named once, at the place of its earliest `PowerOnOrder`, because one device can
/// play several roles in an activity.
fn activity_of(activity: RawActivity, maps: &mut ButtonMaps) -> Activity {
    let id = ActivityId(activity.id);
    let mut roles = activity.roles;
    roles.sort_by_key(|role| listed_first(role.power_on_order));
    let mut devices: Vec<DeviceId> = Vec::new();
    for role in roles {
        let device = DeviceId(role.device);
        if !devices.contains(&device) {
            devices.push(device);
        }
    }
    let map = maps.activities.remove(&id);
    Activity {
        id,
        name: activity.name,
        devices,
        has_button_map: map.is_some(),
        buttons: map.unwrap_or_default(),
    }
}

/// Turns the raw buttons of a map into assignments, in their order, and skips buttons of an
/// unknown kind.
fn assignments(buttons: Vec<RawButton>) -> Vec<Assignment> {
    buttons
        .into_iter()
        .filter_map(|raw| {
            let button = match raw.kind {
                RawButtonKind::HardRemoteButton { key } => Button::Key(key),
                RawButtonKind::SoftRemoteButton { label, menu_item } => Button::Screen {
                    label,
                    position: menu_item.map(|item| item.index),
                },
                RawButtonKind::GestureRemoteButton { key } => Button::Gesture(key),
                RawButtonKind::Unknown => return None,
            };
            Some(Assignment {
                button,
                press: raw.press.map(action),
                long_press: raw.long_press.map(action),
                double_press: raw.double_press.map(action),
            })
        })
        .collect()
}

/// Turns a raw action into an [`Action`].
fn action(raw: RawAction) -> Action {
    match raw {
        RawAction::ButtonCommandAction { device, command } => Action::Command {
            device: DeviceId(device),
            command,
        },
        RawAction::ButtonClientAction { name } => Action::Function(name),
        RawAction::Unknown => Action::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{ACTIVITY_LIST, DEVICE_LIST, MAP_LIST};
    use crate::fixtures::{
        self, LISTEN_TO_MUSIC, RECEIVER, RECEIVER_NAME, TV, TV_NAME, WATCH_TV, WATCH_TV_NAME,
    };
    use crate::model::{Action, Assignment, Button, DeviceId};

    /// Parses the fixtures, which must succeed.
    fn parsed() -> Configuration {
        Configuration::parse(&fixtures::files()).expect("the fixtures parse")
    }

    /// Parses the fixtures with the file `name` replaced by `text`, which must succeed.
    fn parsed_with(name: &str, text: &str) -> Configuration {
        Configuration::parse(&fixtures::files_with(name, text)).expect("the configuration parses")
    }

    /// An action that sends `command` to `device`.
    fn send(device: DeviceId, command: &str) -> Action {
        Action::Command {
            device,
            command: command.to_owned(),
        }
    }

    /// Devices come with their name, manufacturer, model and kind, ordered by `DeviceOrder` and
    /// then by name.
    #[test]
    fn lists_the_devices_in_the_order_of_the_remote() {
        let configuration = parsed();
        let names: Vec<_> = configuration
            .devices
            .iter()
            .map(|device| device.name.as_deref())
            .collect();
        assert_eq!(names, [Some(RECEIVER_NAME), Some(TV_NAME)]);
        let tv = configuration.device(TV).expect("the TV");
        assert_eq!(tv.manufacturer.as_deref(), Some("Example"));
        assert_eq!(tv.model.as_deref(), Some("TV-100"));
        assert_eq!(tv.kind.as_deref(), Some("Television"));
    }

    /// A device's commands keep the order of `DeviceList.json`.
    #[test]
    fn lists_the_commands_of_a_device() {
        let configuration = parsed();
        let receiver = configuration.device(RECEIVER).expect("the receiver");
        let commands: Vec<_> = receiver
            .commands
            .iter()
            .map(|command| command.name.as_str())
            .collect();
        assert_eq!(commands, ["PowerToggle", "VolumeUp", "VolumeDown", "Mute"]);
    }

    /// Activities are ordered by `ActivityOrder` and name each device once, in the order they
    /// are switched on.
    #[test]
    fn lists_the_activities_with_their_devices() {
        let configuration = parsed();
        let ids: Vec<_> = configuration
            .activities
            .iter()
            .map(|activity| activity.id)
            .collect();
        assert_eq!(ids, [WATCH_TV, LISTEN_TO_MUSIC]);
        let watch_tv = configuration.activity(WATCH_TV).expect("Watch TV");
        assert_eq!(watch_tv.name.as_deref(), Some(WATCH_TV_NAME));
        assert_eq!(watch_tv.devices, [TV, RECEIVER]);
    }

    /// Keys, touch screen buttons and gestures of an activity carry their press, long press and
    /// double press, and a remote function as well as a command.
    #[test]
    fn reads_the_button_assignments_of_an_activity() {
        let configuration = parsed();
        let buttons = &configuration.activity(WATCH_TV).expect("Watch TV").buttons;
        assert_eq!(buttons.len(), 6);
        assert_eq!(
            buttons[1],
            Assignment {
                button: Button::Key("VolumeUp".to_owned()),
                press: Some(send(RECEIVER, "VolumeUp")),
                long_press: None,
                double_press: None,
            }
        );
        assert_eq!(buttons[3].long_press, Some(send(RECEIVER, "VolumeDown")));
        assert_eq!(
            buttons[0].button,
            Button::Screen {
                label: Some("Channel +".to_owned()),
                position: Some(1)
            }
        );
        assert_eq!(
            buttons[4].press,
            Some(Action::Function("Numpad".to_owned()))
        );
        assert_eq!(buttons[5].button, Button::Gesture("SwipeUp".to_owned()));
        assert_eq!(buttons[5].double_press, Some(send(TV, "Guide")));
    }

    /// Activities and devices say whether `MapList.json` holds a map of theirs, an empty map
    /// included, because only a map that exists can be edited.
    #[test]
    fn tells_which_activities_and_devices_have_a_button_map() {
        let configuration = parsed();
        let has_map = |id| {
            configuration
                .activity(id)
                .is_some_and(|activity| activity.has_button_map)
        };
        assert!(has_map(WATCH_TV));
        assert!(configuration.device(TV).is_some_and(|tv| tv.has_button_map));
        assert!(
            configuration
                .device(RECEIVER)
                .is_some_and(|receiver| !receiver.has_button_map)
        );
        let empty = parsed_with(
            MAP_LIST,
            r#"{"ButtonMaps":[{"__type":"ActivityButtonMap","ActivityId-":1000002,"Buttons":[]}]}"#,
        );
        assert!(
            empty
                .activity(LISTEN_TO_MUSIC)
                .is_some_and(|activity| activity.has_button_map && activity.buttons.is_empty())
        );
        assert!(
            empty
                .activity(WATCH_TV)
                .is_some_and(|activity| !activity.has_button_map)
        );
    }

    /// A press whose field holds an object of an unknown kind, or one McHarmony cannot read, does
    /// something, because the remote's engine reads a press whenever its field holds an object. A
    /// press whose field holds no object does nothing.
    #[test]
    fn keeps_an_action_of_an_unknown_kind() {
        let configuration = parsed_with(
            MAP_LIST,
            r#"{"ButtonMaps":[{"__type":"ActivityButtonMap","ActivityId-":1000001,"Buttons":[
                {"__type":"HardRemoteButton","ButtonKey":"Play","ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001},"ButtonLongPressAction":{"__type":"ButtonSequenceAction"},"ButtonDoublePressAction":7}]}]}"#,
        );
        let play = &configuration.activity(WATCH_TV).expect("Watch TV").buttons[0];
        assert_eq!(play.press, Some(Action::Unknown));
        assert_eq!(play.long_press, Some(Action::Unknown));
        assert_eq!(play.double_press, None);
    }

    /// A device's own map gives its button assignments, and a device without one has none.
    #[test]
    fn reads_the_button_assignments_of_a_device() {
        let configuration = parsed();
        let tv = configuration.device(TV).expect("the TV");
        assert_eq!(tv.buttons.len(), 1);
        assert_eq!(tv.buttons[0].press, Some(send(TV, "ChannelUp")));
        assert_eq!(
            configuration
                .device(RECEIVER)
                .expect("the receiver")
                .buttons,
            []
        );
    }

    /// A device without a manufacturer, a model, a kind or an order is kept with what is known,
    /// and a command without a name is left out.
    #[test]
    fn keeps_a_device_without_a_manufacturer() {
        let configuration = parsed_with(
            DEVICE_LIST,
            r#"{"DevicesWithFeatures":[{"Device":{"Id-":3000001,"Name":"Example TV","Manufacturer":null},"Commands":[{"Name":"PowerOn"},{"Name":7}]}]}"#,
        );
        let tv = configuration.device(TV).expect("the TV");
        assert_eq!(tv.name.as_deref(), Some(TV_NAME));
        assert_eq!(
            (&tv.manufacturer, &tv.model, &tv.kind),
            (&None, &None, &None)
        );
        let commands: Vec<_> = tv
            .commands
            .iter()
            .map(|command| command.name.as_str())
            .collect();
        assert_eq!(commands, ["PowerOn"]);
    }

    /// A device or an activity whose id is not a valid id is skipped, and the others are kept.
    #[test]
    fn skips_an_item_with_a_broken_id_and_keeps_the_rest() {
        let devices = parsed_with(
            DEVICE_LIST,
            r#"{"DevicesWithFeatures":[{"Device":{"Id-":"broken","Name":"Broken"}},{"Device":{"Id-":3000001,"Name":"Example TV"}}]}"#,
        );
        let ids: Vec<_> = devices.devices.iter().map(|device| device.id).collect();
        assert_eq!(ids, [TV]);
        let activities = parsed_with(
            ACTIVITY_LIST,
            r#"{"Activities":[{"Id-":-1,"Name":"Broken"},{"Id-":1000001,"Name":"Watch TV","Roles":[{"DeviceId-":null},{"DeviceId-":3000001}]}]}"#,
        );
        assert_eq!(activities.activities.len(), 1);
        assert_eq!(activities.activities[0].id, WATCH_TV);
        assert_eq!(activities.activities[0].devices, [TV]);
    }

    /// A touch screen button with a `null` label, one that shows only an image, and a key without
    /// a `ButtonAction` are kept, with no label and no press.
    #[test]
    fn keeps_buttons_without_a_label_or_an_action() {
        let configuration = parsed_with(
            MAP_LIST,
            r#"{"ButtonMaps":[{"__type":"ActivityButtonMap","ActivityId-":1000001,"Buttons":[
                {"__type":"SoftRemoteButton","TextOnRemote":null,"MenuItem":{"IndexInMenu":0},"ButtonAction":null},
                {"__type":"SoftRemoteButton","ImageId-":5,"ButtonImageKey":"Image\/5.png","MenuItem":{"IndexInMenu":1},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Guide"}},
                {"__type":"HardRemoteButton","ButtonKey":"Mute"}]}]}"#,
        );
        let buttons = &configuration.activity(WATCH_TV).expect("Watch TV").buttons;
        let shown: Vec<_> = buttons
            .iter()
            .map(|assignment| (&assignment.button, &assignment.press))
            .collect();
        assert_eq!(
            shown,
            [
                (
                    &Button::Screen {
                        label: None,
                        position: Some(0)
                    },
                    &None
                ),
                (
                    &Button::Screen {
                        label: None,
                        position: Some(1)
                    },
                    &Some(send(TV, "Guide"))
                ),
                (&Button::Key("Mute".to_owned()), &None),
            ]
        );
    }

    /// A file the configuration needs is reported by name when it is missing.
    #[test]
    fn names_a_missing_file() {
        let all = fixtures::files();
        let files: ConfigurationFiles = all
            .names()
            .filter(|name| *name != MAP_LIST)
            .map(|name| (name, all.get(name).unwrap_or_default()))
            .collect();
        assert!(matches!(
            Configuration::parse(&files),
            Err(Error::MissingFile(MAP_LIST))
        ));
    }

    /// A file that is not of its format is reported by name.
    #[test]
    fn names_a_malformed_file() {
        assert!(matches!(
            Configuration::parse(&fixtures::files_with(
                DEVICE_LIST,
                r#"{"DevicesWithFeatures":7}"#
            )),
            Err(Error::Malformed(DEVICE_LIST, _))
        ));
    }
}
