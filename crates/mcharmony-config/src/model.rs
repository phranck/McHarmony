//! The configuration of a Touch as McHarmony shows it: devices, activities, commands and what
//! each key and touch screen button does.

/// Id the Touch gives a device, the `Id-` of a device in `DeviceList.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId(pub u64);

/// Id the Touch gives an activity, the `Id-` of an activity in `ActivityList.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActivityId(pub u64);

/// The parsed configuration of a Touch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Configuration {
    /// The devices, ordered by their `DeviceOrder` and then by name.
    pub devices: Vec<Device>,
    /// The activities, ordered by their `ActivityOrder`.
    pub activities: Vec<Activity>,
    /// The language the remote shows its own texts in, `Language` in `Context.json`, such as
    /// `de-DE`, or `None` when the configuration does not give it.
    pub language: Option<String>,
}

impl Configuration {
    /// Returns the device with `id`, or `None` when the configuration has no such device.
    #[must_use]
    pub fn device(&self, id: DeviceId) -> Option<&Device> {
        self.devices.iter().find(|device| device.id == id)
    }

    /// Returns the activity with `id`, or `None` when the configuration has no such activity.
    #[must_use]
    pub fn activity(&self, id: ActivityId) -> Option<&Activity> {
        self.activities.iter().find(|activity| activity.id == id)
    }
}

/// A device the Touch controls, such as a television.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// The device's id.
    pub id: DeviceId,
    /// The name the remote shows, or `None` when the configuration gives none.
    pub name: Option<String>,
    /// The manufacturer, such as `Example`, or `None` when the configuration gives none.
    pub manufacturer: Option<String>,
    /// The model, such as `TV-100`, or `None` when the configuration gives none.
    pub model: Option<String>,
    /// The kind of device in Logitech's words, such as `Television`, the `DeviceTypeDisplayName`,
    /// or `None` when the configuration gives none.
    pub kind: Option<String>,
    /// The device's commands, in the order of `DeviceList.json`.
    pub commands: Vec<Command>,
    /// What the keys and touch screen buttons do while the device is shown on its own, from its
    /// `DeviceButtonMap`, in the order of `MapList.json`. Empty when the device has no map.
    pub buttons: Vec<Assignment>,
}

/// One command of a device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// The name the remote shows and a button's action refers to, such as `VolumeUp`.
    pub name: String,
}

/// An activity, such as watching TV, which switches several devices on and sets their inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    /// The activity's id.
    pub id: ActivityId,
    /// The name the remote shows, or `None` when the configuration gives none.
    pub name: Option<String>,
    /// The devices the activity uses, each once, in the order the activity switches them on.
    pub devices: Vec<DeviceId>,
    /// What the keys and touch screen buttons do during the activity, from its
    /// `ActivityButtonMap`, in the order of `MapList.json`. Empty when the activity has no map.
    pub buttons: Vec<Assignment>,
    /// What the activity is for, from its `Type`.
    pub kind: ActivityKind,
    /// The page of its screens the remote opens when the activity starts, from its
    /// `StartScreen`.
    pub start_screen: StartScreen,
    /// The favorite channels, in the order the remote shows them, when the activity owns them,
    /// and `None` when it does not. An activity owns them when it is `IsTuningDefault` and one of
    /// its roles changes channels, and its favorites are empty when the configuration lists none.
    pub favorites: Option<Vec<Favorite>>,
}

/// What an activity is for, Logitech's `Type` of an activity. The remote picks the activity's
/// picture by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityKind {
    /// Watching TV, `Type` 1.
    WatchTv,
    /// Watching a movie, `Type` 2.
    WatchMovie,
    /// Playing a game, `Type` 3.
    PlayGame,
    /// Listening to music, `Type` 4.
    ListenToMusic,
    /// Making a video call, `Type` 8.
    VideoCall,
    /// Watching an Apple TV, `Type` 9.
    AppleTv,
    /// Watching a Roku TV, `Type` 10.
    RokuTv,
    /// Watching TV on a computer, `Type` 11.
    PcTv,
    /// Watching a smart TV, `Type` 12.
    SmartTv,
    /// Watching a Fire TV, `Type` 13.
    FireTv,
    /// Listening to Sonos, `Type` 14.
    Sonos,
    /// Listening to HEOS, `Type` 16.
    Heos,
    /// Any other `Type`, or none.
    Other,
}

/// The page an activity opens on, its `StartScreen`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartScreen {
    /// The list of the activity's touch screen commands, `Commands`, and every other value,
    /// missing or unknown ones included. Firmware 4.15.330 (`switchDefaultScreen` in
    /// `juniper/launcher.lua`) opens the commands for every value but `Favorites`, `Numpad`,
    /// `Trackpad`, `Gesturepad` and `Nowplaying`. For `Trackpad` with a paired Wii remote and for
    /// `Gesturepad` it opens the commands with a window above them, and for `Nowplaying` with
    /// speakers its now playing page. McHarmony draws neither the windows nor that page and shows
    /// the commands for these values.
    Commands,
    /// The favorite channels, `Favorites`. The remote opens on the commands instead when the
    /// activity owns no favorites.
    Favorites,
    /// The number keys, `Numpad`. The remote opens on the commands instead when the activity has
    /// no number keys.
    Numpad,
}

/// One favorite channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Favorite {
    /// The station's id in the lineup, by which the remote also names its logo.
    pub station: String,
    /// The number the remote dials for the channel, such as `1`, or `None` when the
    /// configuration gives none.
    pub number: Option<String>,
}

/// Where a touch screen button stands on the remote's screens, by its `FunctionGroupType`.
///
/// Firmware 4.15.330 lists every touch screen button but those of the number keys on the command
/// list: first the unordered ones in the order of their map, then those of the menu in their menu
/// order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenPage {
    /// The menu of the command list, `FunctionGroupType` 0 or 36, ordered by `IndexInMenu`.
    Menu,
    /// The number keys, `FunctionGroupType` 2, which the command list leaves out.
    Numpad,
    /// The command list in the order of the map, before the menu, any other `FunctionGroupType`
    /// or none.
    Unordered,
}

/// What one key, touch screen button or gesture does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment {
    /// The key, touch screen button or gesture.
    pub button: Button,
    /// What a press does, or `None` when it does nothing.
    pub press: Option<Action>,
    /// What a long press does, or `None` when it does nothing.
    pub long_press: Option<Action>,
    /// What a double press does, or `None` when it does nothing.
    pub double_press: Option<Action>,
}

impl Assignment {
    /// Returns what each kind of press of the button does, in the order press, long press,
    /// double press, leaving out every press that does nothing.
    pub fn presses(&self) -> impl Iterator<Item = (Press, &Action)> {
        [
            (Press::Short, &self.press),
            (Press::Long, &self.long_press),
            (Press::Double, &self.double_press),
        ]
        .into_iter()
        .filter_map(|(press, action)| action.as_ref().map(|action| (press, action)))
    }
}

/// A kind of press of a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// A short press, [`Assignment::press`].
    Short,
    /// A long press, [`Assignment::long_press`].
    Long,
    /// A double press, [`Assignment::double_press`].
    Double,
}

/// Something on the Touch that can be pressed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Button {
    /// A physical key, named as in `ButtonKey`, such as `VolumeUp`.
    Key(String),
    /// A button on the touch screen.
    Screen {
        /// The label the button shows, its `TextOnRemote`, or `None` for a button that shows only
        /// an image or whose label the configuration does not give.
        label: Option<String>,
        /// Its place in the menu of the activity or device, counted from 0, its `IndexInMenu`, or
        /// `None` when the configuration does not give it.
        position: Option<u32>,
        /// The page the button sits on.
        page: ScreenPage,
        /// Whether the button was removed from the screen, `ButtonState` 4. The remote keeps a
        /// removed button in its map and does not show it.
        removed: bool,
    },
    /// A gesture on the touch screen, named as in `ButtonKey`, such as `SwipeUp`.
    Gesture(String),
}

/// What pressing a button does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Sends a command of a device.
    Command {
        /// The device that receives the command.
        device: DeviceId,
        /// The command's name, as in [`Command::name`].
        command: String,
    },
    /// Runs a function of the remote itself, named as in `ActionName`, such as `Numpad`.
    Function(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A command the tests assign to a press.
    fn command(name: &str) -> Action {
        Action::Command {
            device: DeviceId(1),
            command: name.to_owned(),
        }
    }

    /// The presses come in the order press, long press, double press, without those that do
    /// nothing.
    #[test]
    fn lists_the_presses_that_do_something_in_order() {
        let assignment = Assignment {
            button: Button::Key("Play".to_owned()),
            press: Some(command("Play")),
            long_press: None,
            double_press: Some(command("Pause")),
        };
        let presses: Vec<_> = assignment.presses().collect();
        assert_eq!(
            presses,
            [
                (Press::Short, &command("Play")),
                (Press::Double, &command("Pause"))
            ]
        );
        let idle = Assignment {
            press: None,
            double_press: None,
            ..assignment
        };
        assert_eq!(idle.presses().next(), None);
    }
}
