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
    /// Whether `MapList.json` holds a `DeviceButtonMap` of the device, an empty one included.
    /// Only a map that exists can be edited.
    pub has_button_map: bool,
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
    /// Whether `MapList.json` holds an `ActivityButtonMap` of the activity, an empty one
    /// included. Only a map that exists can be edited.
    pub has_button_map: bool,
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
        Press::ALL
            .into_iter()
            .filter_map(|press| self.action(press).map(|action| (press, action)))
    }

    /// Returns what `press` of the button does, or `None` when it does nothing.
    #[must_use]
    pub fn action(&self, press: Press) -> Option<&Action> {
        match press {
            Press::Short => self.press.as_ref(),
            Press::Long => self.long_press.as_ref(),
            Press::Double => self.double_press.as_ref(),
        }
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

impl Press {
    /// Every kind of press, in the order of a button's fields: press, long press, double press.
    pub const ALL: [Self; 3] = [Self::Short, Self::Long, Self::Double];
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
    /// Does something McHarmony does not know: the field holds an object of another kind, or one
    /// it cannot read. The remote's engine still counts the press as doing something.
    Unknown,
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
        assert_eq!(assignment.action(Press::Double), Some(&command("Pause")));
        assert_eq!(assignment.action(Press::Long), None);
        let idle = Assignment {
            press: None,
            double_press: None,
            ..assignment
        };
        assert_eq!(idle.presses().next(), None);
    }
}
