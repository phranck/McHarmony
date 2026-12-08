//! The parts of `DeviceList.json`, `ActivityList.json`, `MapList.json`, `Context.json` and the
//! files of the favorite channels that McHarmony reads,
//! in the shape the Touch writes them. Every other field is ignored.
//!
//! `docs/protocol/HARMONY-TOUCH-PROTOCOL.md` describes the formats under "The configuration
//! files". An id sits under a key that ends in `-`, and `__type` names the kind of an object in a
//! list that mixes kinds.
//!
//! The document describes what was seen, not what every remote writes, so only what identifies an
//! item is required: the id of a device, an activity, a role and a map, the key of a physical key
//! or a gesture, and the name of a command. Every other field is optional and reads as `None`
//! when it is missing, `null` or of another type. An item of a list that cannot be identified is
//! skipped, and the rest of the list is kept.

use std::fmt;
use std::marker::PhantomData;

use serde::de::{self, DeserializeOwned, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use serde_json::value::RawValue;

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
    /// `ContentProfileKey`, by which `ContentUser.json` and the device's `CD_` file name it.
    #[serde(rename = "ContentProfileKey", default, deserialize_with = "lenient")]
    pub content_profile_key: Option<u64>,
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
    /// `Type`, what the activity is for.
    #[serde(rename = "Type", default, deserialize_with = "lenient")]
    pub kind: Option<u32>,
    /// `StartScreen`, the page the remote opens when the activity starts, such as `Favorites`.
    #[serde(rename = "StartScreen", default, deserialize_with = "lenient")]
    pub start_screen: Option<String>,
    /// `IsTuningDefault`, whether the activity is the one that changes channels.
    #[serde(rename = "IsTuningDefault", default, deserialize_with = "lenient")]
    pub is_tuning_default: Option<bool>,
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
    /// `__type`, the part the device plays, such as `ChannelChangingActivityRole`.
    #[serde(rename = "__type", default, deserialize_with = "lenient")]
    pub kind: Option<String>,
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
    #[serde(rename = "ButtonAction", default, deserialize_with = "lenient")]
    pub press: Option<RawAction>,
    /// `ButtonLongPressAction`, what a long press does, or `None`.
    #[serde(
        rename = "ButtonLongPressAction",
        default,
        deserialize_with = "lenient"
    )]
    pub long_press: Option<RawAction>,
    /// `ButtonDoublePressAction`, what a double press does, or `None`.
    #[serde(
        rename = "ButtonDoublePressAction",
        default,
        deserialize_with = "lenient"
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
        /// `FunctionGroupType`, the page the button belongs to.
        #[serde(rename = "FunctionGroupType", default, deserialize_with = "lenient")]
        function_group: Option<u32>,
        /// `ButtonState`, whether the button is shown or removed.
        #[serde(rename = "ButtonState", default, deserialize_with = "lenient")]
        state: Option<u32>,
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

/// `Context.json`.
#[derive(Deserialize)]
pub struct RawContext {
    /// `Language`, such as `de-DE`.
    #[serde(rename = "Language", default, deserialize_with = "lenient")]
    pub language: Option<String>,
}

/// `ContentUser.json`.
#[derive(Deserialize)]
pub struct RawContentUser {
    /// `preferences`: by a device's `ContentProfileKey` as text, by a lineup's id, the favorite
    /// stations, each in the order of the file. Empty when the field is missing or of another
    /// shape.
    #[serde(default)]
    pub preferences: Entries<Entries<RawServicePreferences>>,
}

/// The favorites of one device in one lineup.
#[derive(Deserialize)]
pub struct RawServicePreferences {
    /// `stations`, the favorite stations in the order the remote shows them.
    #[serde(default, deserialize_with = "lenient_items")]
    pub stations: Vec<RawStationReference>,
}

/// A station named by its id.
#[derive(Deserialize)]
pub struct RawStationReference {
    /// `id`, the station's id in the lineup.
    pub id: String,
}

/// A device's `CD_` file.
#[derive(Deserialize)]
pub struct RawDeviceContent {
    /// `services`, the dial positions by lineup id. Empty when the field is missing or of another
    /// shape.
    #[serde(default)]
    pub services: Entries<RawDialPositions>,
}

/// The dial positions of one lineup on one device.
#[derive(Deserialize)]
pub struct RawDialPositions {
    /// `dialPositions`, the channels the device dials.
    #[serde(rename = "dialPositions", default, deserialize_with = "lenient_items")]
    pub positions: Vec<RawDialPosition>,
}

/// The number a device dials for one station.
#[derive(Deserialize)]
pub struct RawDialPosition {
    /// `station`, the station's id.
    pub station: String,
    /// `number`, the channel number as text.
    #[serde(default, deserialize_with = "lenient")]
    pub number: Option<String>,
}

/// A `CS_` file, a channel lineup.
#[derive(Deserialize)]
pub struct RawLineup {
    /// `channels`, the channels of the lineup.
    #[serde(default, deserialize_with = "lenient_items")]
    pub channels: Vec<RawChannel>,
}

/// One channel of a lineup.
#[derive(Deserialize)]
pub struct RawChannel {
    /// `station`, the station the channel carries.
    pub station: RawStationReference,
    /// `number`, the channel number as text.
    #[serde(default, deserialize_with = "lenient")]
    pub number: Option<String>,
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

/// The entries of a JSON object whose values are of the shape `Entry`, by their key, in the order
/// of the file. An entry of another shape is skipped, and JSON that is no object reads as no
/// entries.
pub struct Entries<Entry>(pub Vec<(String, Entry)>);

impl<Entry> Default for Entries<Entry> {
    /// Returns no entries, for a field that is missing.
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<Entry> Entries<Entry> {
    /// Returns the value under `key`, or `None` when the object has no entry `key` of the shape.
    pub fn get(&self, key: &str) -> Option<&Entry> {
        self.0
            .iter()
            .find(|(entry_key, _)| entry_key == key)
            .map(|(_, entry)| entry)
    }

    /// Takes the value under `key` out, or returns `None` when the object has no entry `key` of
    /// the shape.
    pub fn remove(&mut self, key: &str) -> Option<Entry> {
        let index = self.0.iter().position(|(entry_key, _)| entry_key == key)?;
        Some(self.0.remove(index).1)
    }
}

impl<'de, Entry: DeserializeOwned> Deserialize<'de> for Entries<Entry> {
    /// Reads a JSON object as its entries of the shape `Entry` in their order, and any other JSON
    /// as no entries.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(EntriesVisitor(PhantomData))
    }
}

/// Reads [`Entries`] from a JSON object as it streams by, each value as its text, so that the
/// entries keep the order of the file at every depth, which a `serde_json::Value` would sort by
/// key. It reads only from `serde_json`'s own deserializer of a text.
struct EntriesVisitor<Entry>(PhantomData<Entry>);

impl<'de, Entry: DeserializeOwned> Visitor<'de> for EntriesVisitor<Entry> {
    type Value = Entries<Entry>;

    /// Names what the visitor reads, for an error message.
    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("any JSON value")
    }

    /// Keeps the entries of the object whose value is of the shape `Entry`, in their order.
    fn visit_map<Access: MapAccess<'de>>(
        self,
        mut map: Access,
    ) -> Result<Self::Value, Access::Error> {
        let mut entries = Vec::new();
        while let Some((key, value)) = map.next_entry::<String, Box<RawValue>>()? {
            if let Ok(entry) = serde_json::from_str(value.get()) {
                entries.push((key, entry));
            }
        }
        Ok(Entries(entries))
    }

    /// Reads a list to its end and keeps nothing of it.
    fn visit_seq<Access: SeqAccess<'de>>(
        self,
        mut seq: Access,
    ) -> Result<Self::Value, Access::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Entries(Vec::new()))
    }

    /// Reads `null` as no entries.
    fn visit_unit<Error: de::Error>(self) -> Result<Self::Value, Error> {
        Ok(Entries(Vec::new()))
    }

    /// Reads a boolean as no entries.
    fn visit_bool<Error: de::Error>(self, _: bool) -> Result<Self::Value, Error> {
        Ok(Entries(Vec::new()))
    }

    /// Reads a negative number as no entries.
    fn visit_i64<Error: de::Error>(self, _: i64) -> Result<Self::Value, Error> {
        Ok(Entries(Vec::new()))
    }

    /// Reads a positive number as no entries.
    fn visit_u64<Error: de::Error>(self, _: u64) -> Result<Self::Value, Error> {
        Ok(Entries(Vec::new()))
    }

    /// Reads a number with a fraction as no entries.
    fn visit_f64<Error: de::Error>(self, _: f64) -> Result<Self::Value, Error> {
        Ok(Entries(Vec::new()))
    }

    /// Reads a text as no entries.
    fn visit_str<Error: de::Error>(self, _: &str) -> Result<Self::Value, Error> {
        Ok(Entries(Vec::new()))
    }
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
