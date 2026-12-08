//! What the window edits, and the edits of the configuration that the editing asks for: a new
//! name of the selection, and what the presses of a key of the selection do.
//!
//! [`App::update`](crate::app::App::update) keeps an [`Editing`], hands it the messages of the
//! name field and of the editor of a key, and applies every [`Edit`] it returns to the shown
//! files.

use mcharmony_config::{Configuration, DeviceId, Edit, KeyName, MapOwner, Press, checked_name};

use crate::content::{NameDraft, Selection};
use crate::keys::TouchKey;

/// The command a press of a key sends: the device that receives it and the command's name.
pub type SentCommand = (DeviceId, String);

/// What the window edits.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum Editing {
    /// Nothing. The state at start, after every selection and after every loaded configuration.
    #[default]
    Nothing,
    /// The name of the selection, with the text typed so far.
    Name(String),
    /// What the presses of this key of the selection do.
    Key(EditedKey),
}

/// The key whose presses the editor beside the picture shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditedKey {
    /// The key of the picture, which gets the ring of the edited key.
    pub key: TouchKey,
    /// The name the configuration gives the key, which every edit of its presses names.
    pub name: KeyName,
}

impl Editing {
    /// Opens the field of a new name, holding `name`, the selection's current name.
    pub fn start_rename(&mut self, name: String) {
        *self = Self::Name(name);
    }

    /// Puts `text` into the field of a new name while it is open.
    pub fn change_name(&mut self, text: String) {
        if let Self::Name(draft) = self {
            *draft = text;
        }
    }

    /// Returns the edit that gives `selection` the typed name and closes the field, or `None`
    /// while no name is typed or the typed one cannot be kept, which leaves the field open.
    pub fn keep_name(&mut self, selection: Selection) -> Option<Edit> {
        let Self::Name(draft) = self else {
            return None;
        };
        if !can_keep(draft) {
            return None;
        }
        let name = std::mem::take(draft);
        *self = Self::Nothing;
        Some(match selection {
            Selection::Device(device) => Edit::RenameDevice { device, name },
            Selection::Activity(activity) => Edit::RenameActivity { activity, name },
        })
    }

    /// Opens the editor of the presses of `key`, which the configuration names `name`.
    pub fn open_key(&mut self, key: TouchKey, name: KeyName) {
        *self = Self::Key(EditedKey { key, name });
    }

    /// Returns the edit that makes `press` of the edited key in the button map of `map` send
    /// `command`, or nothing when `command` is `None`. `None` while no key is edited.
    #[must_use]
    pub fn assignment(
        &self,
        map: MapOwner,
        press: Press,
        command: Option<SentCommand>,
    ) -> Option<Edit> {
        let Self::Key(edited) = self else {
            return None;
        };
        let key = edited.name;
        Some(match command {
            Some((device, command)) => Edit::Assign {
                map,
                key,
                press,
                device,
                command,
            },
            None => Edit::Unassign { map, key, press },
        })
    }

    /// Returns the field of a new name while it is open, or `None`.
    #[must_use]
    pub fn name_draft(&self) -> Option<NameDraft<'_>> {
        match self {
            Self::Name(draft) => Some(NameDraft {
                text: draft,
                can_keep: can_keep(draft),
            }),
            Self::Nothing | Self::Key(_) => None,
        }
    }

    /// Returns the key whose presses the editor shows, or `None` while it is closed.
    #[must_use]
    pub fn edited_key(&self) -> Option<EditedKey> {
        match self {
            Self::Key(edited) => Some(*edited),
            Self::Nothing | Self::Name(_) => None,
        }
    }
}

/// Returns the button map of `selection`, which a click on a key edits, or `None` when
/// `configuration` does not hold the selection or holds no map of it.
#[must_use]
pub fn editable_map(configuration: &Configuration, selection: Selection) -> Option<MapOwner> {
    let (has_map, map) = match selection {
        Selection::Device(id) => (
            configuration.device(id)?.has_button_map,
            MapOwner::Device(id),
        ),
        Selection::Activity(id) => (
            configuration.activity(id)?.has_button_map,
            MapOwner::Activity(id),
        ),
    };
    has_map.then_some(map)
}

/// Returns whether `draft` can become a name, by the rule an edit of the configuration applies.
fn can_keep(draft: &str) -> bool {
    checked_name(draft).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcharmony_config::fixtures::{self, RECEIVER, TV, WATCH_TV};

    /// The key `guide`, which the configuration names `Guide`.
    fn guide() -> EditedKey {
        EditedKey {
            key: TouchKey("guide"),
            name: KeyName::of("Guide").expect("a key of the Touch"),
        }
    }

    /// A name that holds more than white space can be kept, which closes the field, and a name
    /// of nothing but white space cannot, which leaves the field open.
    #[test]
    fn keeps_a_name_only_when_it_holds_more_than_white_space() {
        let mut editing = Editing::default();
        editing.start_rename("Watch TV".to_owned());
        editing.change_name("  ".to_owned());
        assert_eq!(editing.keep_name(Selection::Activity(WATCH_TV)), None);
        assert!(editing.name_draft().is_some_and(|draft| !draft.can_keep));
        editing.change_name("Cinema".to_owned());
        assert_eq!(
            editing.keep_name(Selection::Activity(WATCH_TV)),
            Some(Edit::RenameActivity {
                activity: WATCH_TV,
                name: "Cinema".to_owned()
            })
        );
        assert_eq!(editing, Editing::Nothing);
    }

    /// The edited key names the key in an assignment and in a removal, and without an edited key
    /// there is neither.
    #[test]
    fn names_the_edited_key_in_its_edits() {
        let map = MapOwner::Activity(WATCH_TV);
        let mut editing = Editing::default();
        assert_eq!(editing.assignment(map, Press::Short, None), None);
        editing.open_key(guide().key, guide().name);
        assert_eq!(
            editing.assignment(map, Press::Short, Some((TV, "Guide".to_owned()))),
            Some(Edit::Assign {
                map,
                key: guide().name,
                press: Press::Short,
                device: TV,
                command: "Guide".to_owned()
            })
        );
        assert_eq!(
            editing.assignment(map, Press::Long, None),
            Some(Edit::Unassign {
                map,
                key: guide().name,
                press: Press::Long
            })
        );
    }

    /// An activity and a device with a button map have one to edit, and a device without one has
    /// none.
    #[test]
    fn finds_the_button_map_of_the_selection() {
        let configuration = Configuration::parse(&fixtures::files()).expect("the fixtures parse");
        assert_eq!(
            editable_map(&configuration, Selection::Activity(WATCH_TV)),
            Some(MapOwner::Activity(WATCH_TV))
        );
        assert_eq!(
            editable_map(&configuration, Selection::Device(TV)),
            Some(MapOwner::Device(TV))
        );
        assert_eq!(
            editable_map(&configuration, Selection::Device(RECEIVER)),
            None
        );
    }
}
