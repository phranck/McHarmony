//! The parts of `DeviceList.json`, `ActivityList.json` and `MapList.json` that McHarmony reads,
//! in the shape the Touch writes them. Every other field is ignored.
//!
//! `docs/protocol/HARMONY-TOUCH-PROTOCOL.md` describes the formats under "The configuration
//! files". An id sits under a key that ends in `-`, and `__type` names the kind of an object in a
//! list that mixes kinds.
//!
//! The document describes what was seen, not what every remote writes, so only what identifies an
//! item is required: the id of a device, an activity, a role and a map, the key of a physical key
//! or a gesture, and the name of a command. Every other field is optional and reads as `None`
//! when it is missing, `null` or of another type. A press of a button is the one exception: any
//! object in its field does something, and one McHarmony cannot read is an unknown action. An item
//! of a list that cannot be identified is skipped, and the rest of the list is kept.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// `DeviceList.json`.
#[derive(Deserialize)]
pub struct DeviceList {
    /// One entry per device that can be identified.
    #[serde(rename = "DevicesWithFeatures")]
    pub devices: KnownItems<DeviceEntry>,
}

/// One device of `DeviceList.json` with its commands.
#[derive(Deserialize)]
pub struct DeviceEntry {
    /// The device's settings.
    #[serde(rename = "Device")]
    pub device: RawDevice,
    /// The device's commands that have a name, `Commands`. Empty when the list is missing.
    #[serde(rename = "Commands", default, deserialize_with = "lenient_items")]
    pub commands: Vec<RawCommand>,
}

/// The `Device` object of a device.
#[derive(Deserialize)]
pub struct RawDevice {
    /// The device's id, `Id-`, by which activities, maps and actions refer to it.
    #[serde(rename = "Id-")]
    pub id: u64,
    /// The name the remote shows for the device, `Name`.
    #[serde(rename = "Name", default, deserialize_with = "lenient")]
    pub name: Option<String>,
    /// The company that makes the device, `Manufacturer`.
    #[serde(rename = "Manufacturer", default, deserialize_with = "lenient")]
    pub manufacturer: Option<String>,
    /// The device's model name as its maker gives it, `Model`.
    #[serde(rename = "Model", default, deserialize_with = "lenient")]
    pub model: Option<String>,
    /// `DeviceTypeDisplayName`, such as `Television`.
    #[serde(
        rename = "DeviceTypeDisplayName",
        default,
        deserialize_with = "lenient"
    )]
    pub kind: Option<String>,
    /// `DeviceOrder`, the place in the remote's list of devices.
    #[serde(rename = "DeviceOrder", default, deserialize_with = "lenient")]
    pub order: Option<i64>,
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
    /// The activities that can be identified.
    #[serde(rename = "Activities")]
    pub activities: KnownItems<RawActivity>,
}

/// One activity of `ActivityList.json`.
#[derive(Deserialize)]
pub struct RawActivity {
    /// The activity's id, `Id-`, by which its button map refers to it.
    #[serde(rename = "Id-")]
    pub id: u64,
    /// The name the remote shows for the activity, `Name`.
    #[serde(rename = "Name", default, deserialize_with = "lenient")]
    pub name: Option<String>,
    /// `ActivityOrder`, the place in the remote's list of activities.
    #[serde(rename = "ActivityOrder", default, deserialize_with = "lenient")]
    pub order: Option<i64>,
    /// `Roles`, the device behind each part of the activity. Empty when the list is missing.
    #[serde(rename = "Roles", default, deserialize_with = "lenient_items")]
    pub roles: Vec<RawRole>,
}

/// One role of an activity.
#[derive(Deserialize)]
pub struct RawRole {
    /// `DeviceId-`, the device that plays the role.
    #[serde(rename = "DeviceId-")]
    pub device: u64,
    /// `PowerOnOrder`, the place of the device when the activity switches devices on.
    #[serde(rename = "PowerOnOrder", default, deserialize_with = "lenient")]
    pub power_on_order: Option<i64>,
}

/// `MapList.json`.
#[derive(Deserialize)]
pub struct MapList {
    /// The button maps of activities and devices that can be identified.
    #[serde(rename = "ButtonMaps")]
    pub maps: KnownItems<RawButtonMap>,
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
        #[serde(rename = "Buttons", default, deserialize_with = "lenient_items")]
        buttons: Vec<RawButton>,
    },
    /// The map of a device.
    DeviceButtonMap {
        /// The device the map belongs to, its `DeviceId-`.
        #[serde(rename = "DeviceId-")]
        device: u64,
        /// What each key, touch screen button and gesture does while the device is shown on its
        /// own, `Buttons`.
        #[serde(rename = "Buttons", default, deserialize_with = "lenient_items")]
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
    /// `ButtonAction`, what a press does, or `None`.
    #[serde(rename = "ButtonAction", default, deserialize_with = "press")]
    pub press: Option<RawAction>,
    /// `ButtonLongPressAction`, what a long press does, or `None`.
    #[serde(rename = "ButtonLongPressAction", default, deserialize_with = "press")]
    pub long_press: Option<RawAction>,
    /// `ButtonDoublePressAction`, what a double press does, or `None`.
    #[serde(
        rename = "ButtonDoublePressAction",
        default,
        deserialize_with = "press"
    )]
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
    /// A button on the touch screen. A button that shows only an image, through `ButtonImageKey`
    /// and `ImageId-`, has no label.
    SoftRemoteButton {
        /// `TextOnRemote`, the label.
        #[serde(rename = "TextOnRemote", default, deserialize_with = "lenient")]
        label: Option<String>,
        /// `MenuItem`, the place in the menu.
        #[serde(rename = "MenuItem", default, deserialize_with = "lenient")]
        menu_item: Option<RawMenuItem>,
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
    /// An action of a kind McHarmony does not know, or one it cannot read.
    #[serde(other)]
    Unknown,
}

/// The items of a JSON list that are of the shape `Item`, in their order. An item of another
/// shape, such as one without its id, is skipped. The list itself must be a JSON list.
pub struct KnownItems<Item>(pub Vec<Item>);

impl<'de, Item: DeserializeOwned> Deserialize<'de> for KnownItems<Item> {
    /// Reads a JSON list and keeps the items that are of the shape `Item`.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let values = Vec::<Value>::deserialize(deserializer)?;
        Ok(Self(
            values
                .into_iter()
                .filter_map(|value| serde_json::from_value(value).ok())
                .collect(),
        ))
    }
}

/// Reads a field as `Some` when it is of the shape `Field`, and as `None` when it is `null` or of
/// another shape. With `#[serde(default)]` a missing field reads as `None` as well.
///
/// # Errors
///
/// Returns the deserializer's error only when the input is no JSON at all.
fn lenient<'de, D: Deserializer<'de>, Field: DeserializeOwned>(
    deserializer: D,
) -> Result<Option<Field>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

/// Reads a press of a button: `None` when the field is missing or holds no JSON object, the
/// action when it is of a known kind, and [`RawAction::Unknown`] for every other object, because
/// the remote's engine takes a press to do something whenever its field holds an object.
///
/// # Errors
///
/// Returns the deserializer's error only when the input is no JSON at all.
fn press<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<RawAction>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .is_object()
        .then(|| serde_json::from_value(value).unwrap_or(RawAction::Unknown)))
}

/// Reads a field that holds a list as its items of the shape `Item`, as [`KnownItems`] does, and
/// as an empty list when the field is `null` or no list.
///
/// # Errors
///
/// Returns the deserializer's error only when the input is no JSON at all.
fn lenient_items<'de, D: Deserializer<'de>, Item: DeserializeOwned>(
    deserializer: D,
) -> Result<Vec<Item>, D::Error> {
    Ok(lenient::<D, KnownItems<Item>>(deserializer)?
        .map(|items| items.0)
        .unwrap_or_default())
}
