//! The parts of `DeviceList.json`, `ActivityList.json` and `MapList.json` that McHarmony reads,
//! in the shape the Touch writes them. Every other field is ignored.
//!
//! `docs/protocol/HARMONY-TOUCH-PROTOCOL.md` describes the formats under "The configuration
//! files". An id sits under a key that ends in `-`, and `__type` names the kind of an object in a
//! list that mixes kinds.

use serde::Deserialize;

/// `DeviceList.json`.
#[derive(Deserialize)]
pub struct DeviceList {
    /// One entry per device.
    #[serde(rename = "DevicesWithFeatures")]
    pub devices: Vec<DeviceEntry>,
}

/// One device of `DeviceList.json` with its commands.
#[derive(Deserialize)]
pub struct DeviceEntry {
    /// The device's settings.
    #[serde(rename = "Device")]
    pub device: RawDevice,
    /// The device's commands.
    #[serde(rename = "Commands")]
    pub commands: Vec<RawCommand>,
}

/// The `Device` object of a device.
#[derive(Deserialize)]
pub struct RawDevice {
    /// The device's id, `Id-`, by which activities, maps and actions refer to it.
    #[serde(rename = "Id-")]
    pub id: u64,
    /// The name the remote shows for the device, `Name`.
    #[serde(rename = "Name")]
    pub name: String,
    /// The company that makes the device, `Manufacturer`.
    #[serde(rename = "Manufacturer")]
    pub manufacturer: String,
    /// The device's model name as its maker gives it, `Model`.
    #[serde(rename = "Model")]
    pub model: String,
    /// `DeviceTypeDisplayName`, such as `Television`.
    #[serde(rename = "DeviceTypeDisplayName")]
    pub kind: String,
    /// `DeviceOrder`, the place in the remote's list of devices.
    #[serde(rename = "DeviceOrder")]
    pub order: i64,
}

/// One command of a device.
#[derive(Deserialize)]
pub struct RawCommand {
    /// The command's name, `Name`, which the remote shows and an action names to send it.
    #[serde(rename = "Name")]
    pub name: String,
}

/// `ActivityList.json`.
#[derive(Deserialize)]
pub struct ActivityList {
    /// The activities.
    #[serde(rename = "Activities")]
    pub activities: Vec<RawActivity>,
}

/// One activity of `ActivityList.json`.
#[derive(Deserialize)]
pub struct RawActivity {
    /// The activity's id, `Id-`, by which its button map refers to it.
    #[serde(rename = "Id-")]
    pub id: u64,
    /// The name the remote shows for the activity, `Name`.
    #[serde(rename = "Name")]
    pub name: String,
    /// `ActivityOrder`, the place in the remote's list of activities.
    #[serde(rename = "ActivityOrder")]
    pub order: i64,
    /// `Roles`, the device behind each part of the activity.
    #[serde(rename = "Roles")]
    pub roles: Vec<RawRole>,
}

/// One role of an activity.
#[derive(Deserialize)]
pub struct RawRole {
    /// `DeviceId-`, the device that plays the role.
    #[serde(rename = "DeviceId-")]
    pub device: u64,
    /// `PowerOnOrder`, the place of the device when the activity switches devices on.
    #[serde(rename = "PowerOnOrder")]
    pub power_on_order: i64,
}

/// `MapList.json`.
#[derive(Deserialize)]
pub struct MapList {
    /// The button maps of activities and devices.
    #[serde(rename = "ButtonMaps")]
    pub maps: Vec<RawButtonMap>,
}

/// One button map, named by its `__type`.
#[derive(Deserialize)]
#[serde(tag = "__type")]
pub enum RawButtonMap {
    /// The map of an activity.
    ActivityButtonMap {
        /// The activity the map belongs to, its `ActivityId-`.
        #[serde(rename = "ActivityId-")]
        activity: u64,
        /// What each key, touch screen button and gesture does during the activity, `Buttons`.
        #[serde(rename = "Buttons")]
        buttons: Vec<RawButton>,
    },
    /// The map of a device.
    DeviceButtonMap {
        /// The device the map belongs to, its `DeviceId-`.
        #[serde(rename = "DeviceId-")]
        device: u64,
        /// What each key, touch screen button and gesture does while the device is shown on its
        /// own, `Buttons`.
        #[serde(rename = "Buttons")]
        buttons: Vec<RawButton>,
    },
    /// A map of a kind McHarmony does not know, which it skips.
    #[serde(other)]
    Unknown,
}

/// One button of a map with what its presses do.
#[derive(Deserialize)]
pub struct RawButton {
    /// The kind of button and what names it.
    #[serde(flatten)]
    pub kind: RawButtonKind,
    /// `ButtonAction`, what a press does, or `null`.
    #[serde(rename = "ButtonAction")]
    pub press: Option<RawAction>,
    /// `ButtonLongPressAction`, what a long press does, or `null`.
    #[serde(rename = "ButtonLongPressAction", default)]
    pub long_press: Option<RawAction>,
    /// `ButtonDoublePressAction`, what a double press does, or `null`.
    #[serde(rename = "ButtonDoublePressAction", default)]
    pub double_press: Option<RawAction>,
}

/// The kind of a button, named by its `__type`.
#[derive(Deserialize)]
#[serde(tag = "__type")]
pub enum RawButtonKind {
    /// A physical key.
    HardRemoteButton {
        /// `ButtonKey`, such as `VolumeUp`.
        #[serde(rename = "ButtonKey")]
        key: String,
    },
    /// A button on the touch screen.
    SoftRemoteButton {
        /// `TextOnRemote`, the label.
        #[serde(rename = "TextOnRemote")]
        label: String,
        /// `MenuItem`, the place in the menu.
        #[serde(rename = "MenuItem")]
        menu_item: RawMenuItem,
    },
    /// A gesture on the touch screen.
    GestureRemoteButton {
        /// `ButtonKey`, such as `SwipeUp`.
        #[serde(rename = "ButtonKey")]
        key: String,
    },
    /// A button of a kind McHarmony does not know, which it skips.
    #[serde(other)]
    Unknown,
}

/// The `MenuItem` of a touch screen button.
#[derive(Deserialize)]
pub struct RawMenuItem {
    /// `IndexInMenu`, counted from 0.
    #[serde(rename = "IndexInMenu")]
    pub index: u32,
}

/// What a press does, named by its `__type`.
#[derive(Deserialize)]
#[serde(tag = "__type")]
pub enum RawAction {
    /// Sends a command of a device.
    ButtonCommandAction {
        /// The device that receives the command, its `DeviceId-`.
        #[serde(rename = "DeviceId-")]
        device: u64,
        /// The name of the command sent, one of the device's commands, `CommandName`.
        #[serde(rename = "CommandName")]
        command: String,
    },
    /// Runs a function of the remote itself.
    ButtonClientAction {
        /// `ActionName`, such as `Numpad`.
        #[serde(rename = "ActionName")]
        name: String,
    },
    /// An action of a kind McHarmony does not know, which it shows as no action.
    #[serde(other)]
    Unknown,
}
