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
    /// Devices are ordered by `DeviceOrder` and then by name, activities by `ActivityOrder`. A
    /// button map, a button or an action of a kind McHarmony does not know is skipped, so that a
    /// configuration with something new in it still shows everything else.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingFile`] when `files` lacks `DeviceList.json`, `ActivityList.json`
    /// or `MapList.json`, and [`Error::Malformed`] when one of them is not of its format.
    pub fn parse(files: &ConfigurationFiles) -> Result<Self, Error> {
        let device_list: DeviceList = parse_file(files, DEVICE_LIST)?;
        let activity_list: ActivityList = parse_file(files, ACTIVITY_LIST)?;
        let map_list: MapList = parse_file(files, MAP_LIST)?;
        let mut maps = ButtonMaps::from(map_list);

        let mut devices: Vec<(i64, Device)> = device_list
            .devices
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
                    buttons: maps.devices.remove(&id).unwrap_or_default(),
                };
                (order, device)
            })
            .collect();
        devices.sort_by(|(first_order, first), (second_order, second)| {
            first_order
                .cmp(second_order)
                .then_with(|| first.name.cmp(&second.name))
        });

        let mut activities: Vec<(i64, Activity)> = activity_list
            .activities
            .into_iter()
            .map(|activity| (activity.order, activity_of(activity, &mut maps)))
            .collect();
        activities.sort_by_key(|(order, _)| *order);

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
        for map in map_list.maps {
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
    serde_json::from_str(text).map_err(|error| Error::Malformed(name.to_owned(), error))
}

/// Turns a raw activity into an [`Activity`] and takes its button map out of `maps`.
///
/// Each device is named once, at the place of its earliest `PowerOnOrder`, because one device can
/// play several roles in an activity.
fn activity_of(activity: RawActivity, maps: &mut ButtonMaps) -> Activity {
    let id = ActivityId(activity.id);
    let mut roles = activity.roles;
    roles.sort_by_key(|role| role.power_on_order);
    let mut devices: Vec<DeviceId> = Vec::new();
    for role in roles {
        let device = DeviceId(role.device);
        if !devices.contains(&device) {
            devices.push(device);
        }
    }
    Activity {
        id,
        name: activity.name,
        devices,
        buttons: maps.activities.remove(&id).unwrap_or_default(),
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
                    position: menu_item.index,
                },
                RawButtonKind::GestureRemoteButton { key } => Button::Gesture(key),
                RawButtonKind::Unknown => return None,
            };
            Some(Assignment {
                button,
                press: raw.press.and_then(action),
                long_press: raw.long_press.and_then(action),
                double_press: raw.double_press.and_then(action),
            })
        })
        .collect()
}

/// Turns a raw action into an [`Action`], or `None` for an action of an unknown kind.
fn action(raw: RawAction) -> Option<Action> {
    match raw {
        RawAction::ButtonCommandAction { device, command } => Some(Action::Command {
            device: DeviceId(device),
            command,
        }),
        RawAction::ButtonClientAction { name } => Some(Action::Function(name)),
        RawAction::Unknown => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{DEVICE_LIST, MAP_LIST};
    use crate::fixtures;
    use crate::model::{Action, ActivityId, Assignment, Button, DeviceId};

    /// Id of `Example TV` in the fixtures.
    const TV: DeviceId = DeviceId(3_000_001);

    /// Id of `Example Receiver` in the fixtures.
    const RECEIVER: DeviceId = DeviceId(3_000_002);

    /// Id of `Watch TV` in the fixtures.
    const WATCH_TV: ActivityId = ActivityId(1_000_001);

    /// Id of `Listen to Music` in the fixtures.
    const LISTEN_TO_MUSIC: ActivityId = ActivityId(1_000_002);

    /// Parses the fixtures, which must succeed.
    fn parsed() -> Configuration {
        Configuration::parse(&fixtures::files()).expect("the fixtures parse")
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
            .map(|device| device.name.as_str())
            .collect();
        assert_eq!(names, ["Example Receiver", "Example TV"]);
        let tv = configuration.device(TV).expect("the TV");
        assert_eq!(tv.manufacturer, "Example");
        assert_eq!(tv.model, "TV-100");
        assert_eq!(tv.kind, "Television");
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
        assert_eq!(watch_tv.name, "Watch TV");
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
                label: "Channel +".to_owned(),
                position: 1
            }
        );
        assert_eq!(
            buttons[4].press,
            Some(Action::Function("Numpad".to_owned()))
        );
        assert_eq!(buttons[5].button, Button::Gesture("SwipeUp".to_owned()));
        assert_eq!(buttons[5].double_press, Some(send(TV, "Guide")));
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
        let all = fixtures::files();
        let files: ConfigurationFiles = all
            .names()
            .map(|name| {
                let text = if name == DEVICE_LIST {
                    r#"{"DevicesWithFeatures":7}"#
                } else {
                    all.get(name).unwrap_or_default()
                };
                (name, text)
            })
            .collect();
        assert!(matches!(
            Configuration::parse(&files),
            Err(Error::Malformed(name, _)) if name == DEVICE_LIST
        ));
    }
}
