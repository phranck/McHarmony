//! Turns the configuration files into a [`Configuration`].

use std::collections::HashMap;

use serde::de::DeserializeOwned;

use crate::error::Error;
use crate::files::{
    ACTIVITY_LIST, CONTENT_USER, CONTEXT, ConfigurationFiles, DEVICE_LIST, MAP_LIST,
    device_content_file, lineup_file,
};
use crate::model::{
    Action, Activity, ActivityId, ActivityKind, Assignment, Button, Command, Configuration, Device,
    DeviceId, Favorite, ScreenPage, StartScreen,
};
use crate::raw::{
    ActivityList, DeviceList, MapList, RawAction, RawActivity, RawButton, RawButtonKind,
    RawButtonMap, RawContentUser, RawContext, RawDevice, RawDeviceContent, RawLineup,
};

/// The `__type` of the roles that change channels, music or speakers. An activity that tunes by
/// default and has one of them owns the favorites, of the device that plays that role.
const FAVORITES_ROLES: [&str; 4] = [
    "ChannelChangingActivityRole",
    "ControlsRokuActivityRole",
    "ControlsSonosActivityRole",
    "ControlsSpeakerActivityRole",
];

/// `StartScreen` of an activity that opens on its favorites.
const FAVORITES_START_SCREEN: &str = "Favorites";

/// `StartScreen` of an activity that opens on its number keys.
const NUMPAD_START_SCREEN: &str = "Numpad";

/// `FunctionGroupType` of a touch screen button of the command list's menu.
const MENU_FUNCTION_GROUP: u32 = 0;

/// The second `FunctionGroupType` that firmware 4.15.330 orders into the command list's menu, in
/// `reorderActivityButtonMaps` of `appscommon/harmony.lua`.
const SECOND_MENU_FUNCTION_GROUP: u32 = 36;

/// `FunctionGroupType` of a touch screen button of the number keys.
const NUMPAD_FUNCTION_GROUP: u32 = 2;

/// `ButtonState` of a touch screen button that was removed from the screen.
const REMOVED_BUTTON_STATE: u32 = 4;

/// Each `Type` of an activity with the kind it stands for. Every other `Type` is
/// [`ActivityKind::Other`].
const ACTIVITY_KINDS: [(u32, ActivityKind); 12] = [
    (1, ActivityKind::WatchTv),
    (2, ActivityKind::WatchMovie),
    (3, ActivityKind::PlayGame),
    (4, ActivityKind::ListenToMusic),
    (8, ActivityKind::VideoCall),
    (9, ActivityKind::AppleTv),
    (10, ActivityKind::RokuTv),
    (11, ActivityKind::PcTv),
    (12, ActivityKind::SmartTv),
    (13, ActivityKind::FireTv),
    (14, ActivityKind::Sonos),
    (16, ActivityKind::Heos),
];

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
        let mut content_keys: HashMap<DeviceId, u64> = HashMap::new();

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
                    content_profile_key,
                } = entry.device;
                let id = DeviceId(id);
                if let Some(key) = content_profile_key {
                    content_keys.insert(id, key);
                }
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
            listed_first(*first_order)
                .cmp(&listed_first(*second_order))
                .then_with(|| first.name.cmp(&second.name))
        });

        let mut activities: Vec<(Option<i64>, Activity)> = activity_list
            .activities
            .0
            .into_iter()
            .map(|activity| {
                let favorites = favorites_of(files, &content_keys, &activity);
                (activity.order, activity_of(activity, &mut maps, favorites))
            })
            .collect();
        activities.sort_by_key(|(order, _)| listed_first(*order));

        Ok(Self {
            devices: devices.into_iter().map(|(_, device)| device).collect(),
            activities: activities
                .into_iter()
                .map(|(_, activity)| activity)
                .collect(),
            language: parse_optional::<RawContext>(files, CONTEXT)
                .and_then(|context| context.language),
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

/// Parses the file `name` of `files` as JSON of the shape `Shape`, or returns `None` when `files`
/// lacks the file or it is not of the shape, for a file the configuration can do without.
fn parse_optional<Shape: DeserializeOwned>(
    files: &ConfigurationFiles,
    name: &str,
) -> Option<Shape> {
    serde_json::from_str(files.get(name)?).ok()
}

/// Returns the favorites `activity` owns, or `None` when it owns none, because it is not
/// `IsTuningDefault` or none of its roles is one of [`FAVORITES_ROLES`].
///
/// The favorites are the stations `ContentUser.json` lists under the `ContentProfileKey` of the
/// device of that role, from `content_keys`, in the lineup listed first there. Firmware 4.15.330
/// takes the first lineup Lua's `pairs` returns, an order Lua leaves open, and the measured Touch
/// lists one lineup per device. Each favorite takes its number from the device's `CD_` file, and
/// else from the lineup's `CS_` file. The favorites are empty when a file or the device's key is
/// missing.
fn favorites_of(
    files: &ConfigurationFiles,
    content_keys: &HashMap<DeviceId, u64>,
    activity: &RawActivity,
) -> Option<Vec<Favorite>> {
    if activity.is_tuning_default != Some(true) {
        return None;
    }
    let device = activity
        .roles
        .iter()
        .find(|role| {
            role.kind
                .as_deref()
                .is_some_and(|kind| FAVORITES_ROLES.contains(&kind))
        })
        .map(|role| DeviceId(role.device))?;
    let Some(&key) = content_keys.get(&device) else {
        return Some(Vec::new());
    };
    let Some(user) = parse_optional::<RawContentUser>(files, CONTENT_USER) else {
        return Some(Vec::new());
    };
    let Some((service, preferences)) = user
        .preferences
        .get(&key.to_string())
        .and_then(|services| services.0.first())
    else {
        return Some(Vec::new());
    };
    let dial_positions = parse_optional::<RawDeviceContent>(files, &device_content_file(key))
        .and_then(|mut content| content.services.remove(service))
        .map(|dial| dial.positions)
        .unwrap_or_default();
    let channels = parse_optional::<RawLineup>(files, &lineup_file(service))
        .map(|lineup| lineup.channels)
        .unwrap_or_default();
    Some(
        preferences
            .stations
            .iter()
            .map(|station| {
                let dialed = dial_positions
                    .iter()
                    .find(|position| position.station == station.id)
                    .and_then(|position| position.number.clone());
                let listed = || {
                    channels
                        .iter()
                        .find(|channel| channel.station.id == station.id)
                        .and_then(|channel| channel.number.clone())
                };
                Favorite {
                    station: station.id.clone(),
                    number: dialed.or_else(listed),
                }
            })
            .collect(),
    )
}

/// Returns the kind of an activity whose `Type` is `kind`, from [`ACTIVITY_KINDS`].
fn activity_kind(kind: Option<u32>) -> ActivityKind {
    ACTIVITY_KINDS
        .iter()
        .find(|(value, _)| Some(*value) == kind)
        .map_or(ActivityKind::Other, |(_, kind)| *kind)
}

/// Returns the page an activity whose `StartScreen` is `start_screen` opens on.
fn start_screen(start_screen: Option<&str>) -> StartScreen {
    match start_screen {
        Some(FAVORITES_START_SCREEN) => StartScreen::Favorites,
        Some(NUMPAD_START_SCREEN) => StartScreen::Numpad,
        _ => StartScreen::Commands,
    }
}

/// Returns where a touch screen button whose `FunctionGroupType` is `function_group` stands on the
/// remote's screens.
fn screen_page(function_group: Option<u32>) -> ScreenPage {
    match function_group {
        Some(MENU_FUNCTION_GROUP | SECOND_MENU_FUNCTION_GROUP) => ScreenPage::Menu,
        Some(NUMPAD_FUNCTION_GROUP) => ScreenPage::Numpad,
        _ => ScreenPage::Unordered,
    }
}

/// Turns a raw activity into an [`Activity`] with `favorites`, and takes its button map out of
/// `maps`.
///
/// Each device is named once, at the place of its earliest `PowerOnOrder`, because one device can
/// play several roles in an activity.
fn activity_of(
    activity: RawActivity,
    maps: &mut ButtonMaps,
    favorites: Option<Vec<Favorite>>,
) -> Activity {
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
    Activity {
        id,
        name: activity.name,
        devices,
        buttons: maps.activities.remove(&id).unwrap_or_default(),
        kind: activity_kind(activity.kind),
        start_screen: start_screen(activity.start_screen.as_deref()),
        favorites,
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
                RawButtonKind::SoftRemoteButton {
                    label,
                    menu_item,
                    function_group,
                    state,
                } => Button::Screen {
                    label,
                    position: menu_item.map(|item| item.index),
                    page: screen_page(function_group),
                    removed: state == Some(REMOVED_BUTTON_STATE),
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
    use crate::files::{ACTIVITY_LIST, CONTENT_USER, CONTEXT, DEVICE_LIST, MAP_LIST};
    use crate::fixtures::{
        self, LISTEN_TO_MUSIC, LOGO, RECEIVER, RECEIVER_NAME, SECOND_STATION, TV, TV_NAME,
        WATCH_TV, WATCH_TV_NAME,
    };
    use crate::model::{
        Action, ActivityKind, Assignment, Button, DeviceId, Favorite, ScreenPage, StartScreen,
    };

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
                position: Some(1),
                page: ScreenPage::Menu,
                removed: false,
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
                        position: Some(0),
                        page: ScreenPage::Unordered,
                        removed: false,
                    },
                    &None
                ),
                (
                    &Button::Screen {
                        label: None,
                        position: Some(1),
                        page: ScreenPage::Unordered,
                        removed: false,
                    },
                    &Some(send(TV, "Guide"))
                ),
                (&Button::Key("Mute".to_owned()), &None),
            ]
        );
    }

    /// An activity carries its kind from `Type` and the page it opens on from `StartScreen`, and
    /// a missing or unknown value reads as the fallback.
    #[test]
    fn reads_the_kind_and_the_first_page_of_an_activity() {
        let configuration = parsed();
        let watch_tv = configuration.activity(WATCH_TV).expect("Watch TV");
        assert_eq!(
            (watch_tv.kind, watch_tv.start_screen),
            (ActivityKind::WatchTv, StartScreen::Favorites)
        );
        let music = configuration
            .activity(LISTEN_TO_MUSIC)
            .expect("Listen to Music");
        assert_eq!(
            (music.kind, music.start_screen),
            (ActivityKind::ListenToMusic, StartScreen::Commands)
        );
        let unknown = parsed_with(
            ACTIVITY_LIST,
            r#"{"Activities":[{"Id-":1000001,"Type":99,"StartScreen":"Gesturepad"},{"Id-":1000002,"StartScreen":"Numpad"}]}"#,
        );
        let pages: Vec<_> = unknown
            .activities
            .iter()
            .map(|activity| (activity.kind, activity.start_screen))
            .collect();
        assert_eq!(
            pages,
            [
                (ActivityKind::Other, StartScreen::Commands),
                (ActivityKind::Other, StartScreen::Numpad)
            ]
        );
    }

    /// The activity that tunes by default and has a channel changing role owns the favorites: the
    /// stations of `ContentUser.json` in their order, each with its number from the device's
    /// `CD_` file or else from the lineup. Every other activity owns none.
    #[test]
    fn reads_the_favorites_of_the_tuning_activity() {
        let configuration = parsed();
        let watch_tv = configuration.activity(WATCH_TV).expect("Watch TV");
        assert_eq!(
            watch_tv.favorites,
            Some(vec![
                Favorite {
                    station: LOGO.to_owned(),
                    number: Some("1".to_owned()),
                },
                Favorite {
                    station: SECOND_STATION.to_owned(),
                    number: Some("102".to_owned()),
                },
            ])
        );
        assert_eq!(
            configuration
                .activity(LISTEN_TO_MUSIC)
                .expect("Listen to Music")
                .favorites,
            None
        );
    }

    /// With several lineups under the device's key, the favorites come from the lineup listed
    /// first, also when its id does not sort first.
    #[test]
    fn reads_the_favorites_of_the_lineup_listed_first() {
        let content_user = format!(
            r#"{{"preferences":{{"3000001":{{"fedcba9876543210fedcba98":{{"stations":[{{"id":"{LOGO}"}}]}},"0123456789abcdef01234567":{{"stations":[{{"id":"{SECOND_STATION}"}}]}}}}}}}}"#
        );
        let configuration = parsed_with(CONTENT_USER, &content_user);
        assert_eq!(
            configuration
                .activity(WATCH_TV)
                .expect("Watch TV")
                .favorites,
            Some(vec![Favorite {
                station: LOGO.to_owned(),
                number: None,
            }])
        );
    }

    /// Without `ContentUser.json` the tuning activity still owns the favorites, which are empty.
    #[test]
    fn keeps_empty_favorites_without_the_user_content() {
        let files = fixtures::files().without(CONTENT_USER);
        let configuration = Configuration::parse(&files).expect("the configuration parses");
        assert_eq!(
            configuration
                .activity(WATCH_TV)
                .expect("Watch TV")
                .favorites,
            Some(Vec::new())
        );
    }

    /// The language of the remote comes from `Context.json`, and is unknown without the file.
    #[test]
    fn reads_the_language_of_the_remote() {
        assert_eq!(parsed().language.as_deref(), Some("en-US"));
        let files = fixtures::files().without(CONTEXT);
        let configuration = Configuration::parse(&files).expect("the configuration parses");
        assert_eq!(configuration.language, None);
    }

    /// A touch screen button stands in the menu of the command list, on the numpad or unordered on
    /// the command list by its `FunctionGroupType`, and `ButtonState` 4 marks it removed.
    #[test]
    fn reads_the_page_and_the_state_of_a_touch_screen_button() {
        let configuration = parsed_with(
            MAP_LIST,
            r#"{"ButtonMaps":[{"__type":"ActivityButtonMap","ActivityId-":1000001,"Buttons":[
                {"__type":"SoftRemoteButton","TextOnRemote":"Guide","FunctionGroupType":36,"ButtonState":1},
                {"__type":"SoftRemoteButton","TextOnRemote":"1","FunctionGroupType":2},
                {"__type":"SoftRemoteButton","TextOnRemote":"Red","FunctionGroupType":7,"ButtonState":4},
                {"__type":"SoftRemoteButton","TextOnRemote":"Info"}]}]}"#,
        );
        let buttons = &configuration.activity(WATCH_TV).expect("Watch TV").buttons;
        let pages: Vec<_> = buttons
            .iter()
            .map(|assignment| match &assignment.button {
                Button::Screen { page, removed, .. } => (*page, *removed),
                other => panic!("a touch screen button, not {other:?}"),
            })
            .collect();
        assert_eq!(
            pages,
            [
                (ScreenPage::Menu, false),
                (ScreenPage::Numpad, false),
                (ScreenPage::Unordered, true),
                (ScreenPage::Unordered, false),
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
