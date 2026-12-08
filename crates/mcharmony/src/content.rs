//! What the window shows, decided without drawing it: the sidebar's sections and rows, the
//! detail of the selected device or activity, and the keys of the picture that get a focus ring.
//!
//! [`App::content`](crate::app::App::content) puts these parts together, and
//! [`App::view`](crate::app::App::view) only lays them out.

use std::fmt;

use mcharmony_config::{
    Action, Activity, ActivityId, Assignment, Button, Configuration, Device, DeviceId, Press,
};

use crate::editing::{EditedKey, SentCommand};
use crate::folding::{CollapsedSections, SectionKind};
use crate::icons::Icon;
use crate::keys::{self, TouchKey};
use crate::picture::Picture;
use crate::texts::Texts;

/// What the sidebar or the detail can point at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// A device.
    Device(DeviceId),
    /// An activity.
    Activity(ActivityId),
}

/// Everything the window shows.
#[derive(Debug, PartialEq, Eq)]
pub struct Content<'a> {
    /// Whether the top bar offers to save a backup, which needs a configuration.
    pub can_save: bool,
    /// The name of the opened backup file, or `None` while no backup is open.
    pub backup_name: Option<&'a str>,
    /// Why the last opening or saving of a backup failed, or `None`.
    pub problem: Option<&'a str>,
    /// The picture in the middle of the window, or `None` while there is neither a remote nor a
    /// configuration.
    pub picture: Option<Picture>,
    /// The keys of the picture that get a focus ring: those the selected device or activity gives
    /// something to do, in the order of its map. Empty while nothing is selected.
    pub marked_keys: Vec<TouchKey>,
    /// The state of the remote on the right of the header.
    pub status: Status<'a>,
    /// The sidebar's sections, or the note that stands in for them.
    pub sidebar: Sidebar<'a>,
    /// The detail of the selection, or `None` while nothing is selected.
    pub detail: Option<Detail<'a>>,
    /// Whether the shown configuration has changes that no saved backup holds yet.
    pub unsaved: bool,
    /// The field in which the selection gets a new name, in place of the detail's title, or
    /// `None` while no name is being edited.
    pub name_draft: Option<NameDraft<'a>>,
    /// Whether a click on a key of the picture opens the editor of its presses, which needs a
    /// button map of the selection.
    pub editable_keys: bool,
    /// The editor of a key's presses beside the picture, or `None` while it is closed.
    pub key_editor: Option<KeyEditor<'a>>,
}

/// The field in which the selected device or activity gets a new name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameDraft<'a> {
    /// The text typed so far, which starts as the current name.
    pub text: &'a str,
    /// Whether the text can become the name, which it can when it holds more than white space.
    pub can_keep: bool,
}

/// The editor of what the presses of one key of the selection do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEditor<'a> {
    /// The key, which gets the ring of the edited key, with the name the configuration gives it.
    pub key: EditedKey,
    /// The editor's title, the key's name after [`Texts::key_label`].
    pub title: String,
    /// One choice for each kind of press, in the order press, long press, double press.
    pub presses: Vec<PressChoice<'a>>,
}

/// The choice of what one kind of press of a key does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PressChoice<'a> {
    /// The kind of press.
    pub press: Press,
    /// The label above the choice.
    pub label: &'a str,
    /// What the press does now.
    pub current: Choice,
    /// Whether the press can be chosen. A long and a double press can be chosen only once the
    /// key has a press, because the remote makes a lone long press the key's press.
    pub enabled: bool,
    /// What the press can do instead: nothing first, then every command of the devices the
    /// selection's button map may send to, device by device in the order of the selection.
    /// Nothing is left out for the press while a long or a double press needs it, and the list is
    /// empty while the press cannot be chosen.
    pub options: Vec<Choice>,
}

/// One thing a press of a key can do, as the editor of a key offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The device and the name of the command the press sends, or `None` when it sends none,
    /// which is the choice of nothing and a press that runs a function of the remote.
    pub command: Option<SentCommand>,
    /// What the choice is called, as the detail column describes an action.
    pub label: String,
}

impl fmt::Display for Choice {
    /// Writes the choice's label, which the list of choices shows.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label)
    }
}

/// The state of the remote on the right of the header.
#[derive(Debug, PartialEq, Eq)]
pub enum Status<'a> {
    /// A sentence, such as that no remote is connected.
    Notice(&'a str),
    /// The connected remote, as rows of a label and a value.
    Remote(Vec<(&'a str, &'a str)>),
}

/// The sidebar's content.
#[derive(Debug, PartialEq, Eq)]
pub enum Sidebar<'a> {
    /// A note that stands in for the sections while there is no configuration.
    Note(&'a str),
    /// The sections, devices first.
    Sections(Vec<Section<'a, SidebarRow<'a>>>),
}

/// One section of the sidebar or the detail, such as the devices or a device's commands, with
/// rows of the type `Row`.
#[derive(Debug, PartialEq, Eq)]
pub struct Section<'a, Row> {
    /// The icon in front of the section's title.
    pub icon: Icon,
    /// The section's title.
    pub title: &'a str,
    /// The section's rows, or the note that stands in for them.
    pub body: SectionBody<'a, Row>,
    /// How a click on the section's title collapses or opens it, or `None` for a section that
    /// cannot be collapsed, which every section of the sidebar is.
    pub disclosure: Option<Disclosure>,
}

/// What a section shows below its title.
#[derive(Debug, PartialEq, Eq)]
pub enum SectionBody<'a, Row> {
    /// The rows, in the order the section decides.
    Rows(Vec<Row>),
    /// A note that stands in for the rows of a section that has none.
    Note(&'a str),
    /// Nothing, because the section is collapsed to its title.
    Collapsed,
}

/// The caret at the end of a collapsible section's title, and the kind of section a click on the
/// title collapses or opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disclosure {
    /// The kind of section, which [`Message::ToggleSection`](crate::app::Message::ToggleSection)
    /// names.
    pub kind: SectionKind,
    /// The caret: [`OPEN_CARET`] while the section is open, [`COLLAPSED_CARET`] while it is
    /// collapsed.
    pub caret: Icon,
}

/// The caret of an open section, pointing down at the body below the title.
const OPEN_CARET: Icon = Icon::CaretDown;

/// The caret of a collapsed section, pointing right like a closed disclosure.
const COLLAPSED_CARET: Icon = Icon::CaretRight;

impl<'a, Row> Section<'a, Row> {
    /// A section that shows `rows`, or `empty_note` when there are none.
    fn listing(icon: Icon, title: &'a str, rows: Vec<Row>, empty_note: &'a str) -> Self {
        let body = if rows.is_empty() {
            SectionBody::Note(empty_note)
        } else {
            SectionBody::Rows(rows)
        };
        Self {
            icon,
            title,
            body,
            disclosure: None,
        }
    }

    /// A section that shows `rows`, or `None` when there are none, for a section that is left
    /// out when empty.
    fn unless_empty(icon: Icon, title: &'a str, rows: Vec<Row>) -> Option<Self> {
        (!rows.is_empty()).then_some(Self {
            icon,
            title,
            body: SectionBody::Rows(rows),
            disclosure: None,
        })
    }

    /// The section as an open section of `kind`, which a click on its title collapses.
    fn of_kind(self, kind: SectionKind) -> Self {
        Self {
            disclosure: Some(Disclosure {
                kind,
                caret: OPEN_CARET,
            }),
            ..self
        }
    }

    /// Collapses the section to its title when it is of a kind `collapsed` holds: its body
    /// becomes [`SectionBody::Collapsed`] and its caret [`COLLAPSED_CARET`]. A section that cannot
    /// be collapsed stays as it is.
    fn fold_by(&mut self, collapsed: &CollapsedSections) {
        if let Some(disclosure) = &mut self.disclosure
            && collapsed.is_collapsed(disclosure.kind)
        {
            disclosure.caret = COLLAPSED_CARET;
            self.body = SectionBody::Collapsed;
        }
    }
}

/// One row of the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidebarRow<'a> {
    /// The name of the device or activity.
    pub name: &'a str,
    /// What a click on the row selects.
    pub selection: Selection,
    /// Whether the row is the current selection.
    pub is_selected: bool,
}

/// The detail of a device or an activity.
#[derive(Debug, PartialEq, Eq)]
pub struct Detail<'a> {
    /// The name of the device or activity.
    pub title: &'a str,
    /// The sections, top to bottom.
    pub sections: Vec<Section<'a, DetailRow>>,
}

/// One row of a detail section: a label and the lines beside it.
#[derive(Debug, PartialEq, Eq)]
pub struct DetailRow {
    /// The label, such as a command's name or a key.
    pub label: String,
    /// The lines beside the label, such as what a key's presses do. Empty for a row that is only
    /// a name.
    pub lines: Vec<String>,
}

impl DetailRow {
    /// A row of only a name.
    fn name(name: &str) -> Self {
        Self {
            label: name.to_owned(),
            lines: Vec::new(),
        }
    }

    /// A row of a label and one value.
    fn labeled(label: &str, value: &str) -> Self {
        Self {
            label: label.to_owned(),
            lines: vec![value.to_owned()],
        }
    }
}

/// Builds the sidebar's sections for `configuration`, devices first, with `selection` marked.
pub fn sidebar<'a>(
    texts: &'a Texts,
    configuration: &'a Configuration,
    selection: Option<Selection>,
) -> Sidebar<'a> {
    let row = |name: &'a str, item: Selection| SidebarRow {
        name,
        selection: item,
        is_selected: selection == Some(item),
    };
    Sidebar::Sections(vec![
        Section::listing(
            Icon::Devices,
            texts.devices_title,
            configuration
                .devices
                .iter()
                .map(|device| row(named_device(texts, device), Selection::Device(device.id)))
                .collect(),
            texts.no_devices,
        ),
        Section::listing(
            Icon::Play,
            texts.activities_title,
            configuration
                .activities
                .iter()
                .map(|activity| {
                    row(
                        named_activity(texts, activity),
                        Selection::Activity(activity.id),
                    )
                })
                .collect(),
            texts.no_activities,
        ),
    ])
}

/// Returns what the sidebar selects first in `configuration`: its first device, else its first
/// activity, else nothing.
pub fn first_selection(configuration: &Configuration) -> Option<Selection> {
    configuration
        .devices
        .first()
        .map(|device| Selection::Device(device.id))
        .or_else(|| {
            configuration
                .activities
                .first()
                .map(|activity| Selection::Activity(activity.id))
        })
}

/// Builds the detail of `selection`, or `None` when `configuration` does not hold it, with each
/// section collapsed when `collapsed` holds its kind.
pub fn detail<'a>(
    texts: &'a Texts,
    configuration: &'a Configuration,
    selection: Selection,
    collapsed: &CollapsedSections,
) -> Option<Detail<'a>> {
    let mut detail = match selection {
        Selection::Device(id) => configuration
            .device(id)
            .map(|device| device_detail(texts, configuration, device)),
        Selection::Activity(id) => configuration
            .activity(id)
            .map(|activity| activity_detail(texts, configuration, activity)),
    }?;
    for section in &mut detail.sections {
        section.fold_by(collapsed);
    }
    Some(detail)
}

/// Returns what the buttons of `selection` do, or an empty slice when `configuration` does not
/// hold it.
fn assignments(configuration: &Configuration, selection: Selection) -> &[Assignment] {
    match selection {
        Selection::Device(id) => configuration
            .device(id)
            .map_or(&[], |device| &device.buttons),
        Selection::Activity(id) => configuration
            .activity(id)
            .map_or(&[], |activity| &activity.buttons),
    }
}

/// Returns the keys of the Touch's picture that `selection` gives something to do, in the order of
/// its map. A key whose presses all do nothing, a touch screen button, a gesture, and a selection
/// `configuration` does not hold give none.
pub fn marked_keys(configuration: &Configuration, selection: Selection) -> Vec<TouchKey> {
    assignments(configuration, selection)
        .iter()
        .filter(|assignment| assignment.presses().next().is_some())
        .filter_map(|assignment| keys::touch_key(&assignment.button))
        .collect()
}

/// Builds the editor of the presses of the key `edited` in the button map of `selection`, or
/// `None` when `configuration` does not hold the selection.
pub fn key_editor<'a>(
    texts: &'a Texts,
    configuration: &Configuration,
    selection: Selection,
    edited: EditedKey,
) -> Option<KeyEditor<'a>> {
    let devices = match selection {
        Selection::Device(id) => vec![configuration.device(id)?.id],
        Selection::Activity(id) => configuration.activity(id)?.devices.clone(),
    };
    let commands: Vec<_> = devices
        .iter()
        .filter_map(|id| configuration.device(*id))
        .flat_map(|device| {
            device.commands.iter().map(|command| {
                choice(
                    texts,
                    configuration,
                    &Action::Command {
                        device: device.id,
                        command: command.name.clone(),
                    },
                )
            })
        })
        .collect();
    let name = edited.name.as_str();
    let assignment = assignments(configuration, selection)
        .iter()
        .find(|assignment| matches!(&assignment.button, Button::Key(button) if button == name));
    let action = |press| assignment.and_then(|assignment| assignment.action(press));
    let has_press = action(Press::Short).is_some();
    let needs_press = [Press::Long, Press::Double]
        .into_iter()
        .any(|press| action(press).is_some());
    let presses = Press::ALL
        .into_iter()
        .map(|press| {
            let enabled = press == Press::Short || has_press;
            let can_do_nothing = press != Press::Short || !needs_press;
            let options = if enabled {
                can_do_nothing
                    .then(|| nothing(texts))
                    .into_iter()
                    .chain(commands.iter().cloned())
                    .collect()
            } else {
                Vec::new()
            };
            PressChoice {
                press,
                label: press_label(texts, press),
                current: action(press).map_or_else(
                    || nothing(texts),
                    |action| choice(texts, configuration, action),
                ),
                enabled,
                options,
            }
        })
        .collect();
    Some(KeyEditor {
        key: edited,
        title: format!("{}{}{name}", texts.key_label, texts.key_title_separator),
        presses,
    })
}

/// The choice that makes a press do nothing.
fn nothing(texts: &Texts) -> Choice {
    Choice {
        command: None,
        label: texts.nothing_assigned.to_owned(),
    }
}

/// The choice of `action`, named as the detail column describes it.
fn choice(texts: &Texts, configuration: &Configuration, action: &Action) -> Choice {
    Choice {
        command: match action {
            Action::Command { device, command } => Some((*device, command.clone())),
            Action::Function(_) | Action::Unknown => None,
        },
        label: action_text(texts, configuration, action),
    }
}

/// Returns the label of `press`.
fn press_label(texts: &Texts, press: Press) -> &str {
    match press {
        Press::Short => texts.short_press_label,
        Press::Long => texts.long_press_label,
        Press::Double => texts.double_press_label,
    }
}

/// The detail of a device: what it is, its commands, and what its own keys and buttons do.
fn device_detail<'a>(
    texts: &'a Texts,
    configuration: &'a Configuration,
    device: &'a Device,
) -> Detail<'a> {
    let facts = [
        (texts.manufacturer_label, &device.manufacturer),
        (texts.model_label, &device.model),
        (texts.kind_label, &device.kind),
    ]
    .into_iter()
    .filter_map(|(label, value)| {
        value
            .as_deref()
            .map(|value| DetailRow::labeled(label, value))
    })
    .collect();
    let commands = device
        .commands
        .iter()
        .map(|command| DetailRow::name(&command.name))
        .collect();
    let mut sections: Vec<_> = Section::unless_empty(Icon::Info, texts.device_title, facts)
        .map(|section| section.of_kind(SectionKind::Device))
        .into_iter()
        .collect();
    sections.push(
        Section::listing(
            Icon::ListBullets,
            texts.commands_title,
            commands,
            texts.no_commands,
        )
        .of_kind(SectionKind::Commands),
    );
    sections.extend(button_sections(texts, configuration, &device.buttons));
    Detail {
        title: named_device(texts, device),
        sections,
    }
}

/// The detail of an activity: the devices it uses and what its keys and buttons do.
fn activity_detail<'a>(
    texts: &'a Texts,
    configuration: &'a Configuration,
    activity: &'a Activity,
) -> Detail<'a> {
    let mut sections = vec![
        Section::listing(
            Icon::Devices,
            texts.devices_title,
            activity
                .devices
                .iter()
                .map(|id| DetailRow::name(device_name(texts, configuration, *id)))
                .collect(),
            texts.no_activity_devices,
        )
        .of_kind(SectionKind::Devices),
    ];
    sections.extend(button_sections(texts, configuration, &activity.buttons));
    Detail {
        title: named_activity(texts, activity),
        sections,
    }
}

/// The sections of keys, touch screen buttons and gestures, each left out when it has no row.
/// Touch screen buttons are ordered by their place in the menu, those without a place after the
/// others, and keys and gestures keep the order of the configuration. A touch screen button
/// without a label is named by [`Texts::image_button`].
fn button_sections<'a>(
    texts: &'a Texts,
    configuration: &Configuration,
    buttons: &[Assignment],
) -> Vec<Section<'a, DetailRow>> {
    let mut keys = Vec::new();
    let mut screen = Vec::new();
    let mut gestures = Vec::new();
    for assignment in buttons {
        let lines = press_lines(texts, configuration, assignment);
        match &assignment.button {
            Button::Key(name) => keys.push(DetailRow {
                label: name.clone(),
                lines,
            }),
            Button::Screen { label, position } => screen.push((
                (position.is_none(), *position),
                DetailRow {
                    label: label.as_deref().unwrap_or(texts.image_button).to_owned(),
                    lines,
                },
            )),
            Button::Gesture(name) => gestures.push(DetailRow {
                label: name.clone(),
                lines,
            }),
        }
    }
    screen.sort_by_key(|(position, _)| *position);
    [
        (SectionKind::Keys, Icon::Keyboard, texts.keys_title, keys),
        (
            SectionKind::Screen,
            Icon::HandTap,
            texts.screen_title,
            screen.into_iter().map(|(_, row)| row).collect(),
        ),
        (
            SectionKind::Gestures,
            Icon::HandSwipeRight,
            texts.gestures_title,
            gestures,
        ),
    ]
    .into_iter()
    .filter_map(|(kind, icon, title, rows)| {
        Section::unless_empty(icon, title, rows).map(|section| section.of_kind(kind))
    })
    .collect()
}

/// What the presses of a button do, one line each: the press without a label, then the long
/// and the double press after their labels. A press that does nothing has no line.
fn press_lines(
    texts: &Texts,
    configuration: &Configuration,
    assignment: &Assignment,
) -> Vec<String> {
    assignment
        .presses()
        .map(|(press, action)| {
            let text = action_text(texts, configuration, action);
            if press == Press::Short {
                return text;
            }
            format!(
                "{}{}{text}",
                press_label(texts, press),
                texts.label_separator
            )
        })
        .collect()
}

/// Describes an action: the device and its command, the remote's own function, or
/// [`Texts::unknown_action`].
fn action_text(texts: &Texts, configuration: &Configuration, action: &Action) -> String {
    match action {
        Action::Command { device, command } => {
            format!(
                "{}{}{command}",
                device_name(texts, configuration, *device),
                texts.command_separator
            )
        }
        Action::Function(name) => format!(
            "{}{}{name}",
            texts.remote_function_label, texts.label_separator
        ),
        Action::Unknown => texts.unknown_action.to_owned(),
    }
}

/// Returns the name of the device `id`, or the text for an unknown device.
fn device_name<'a>(texts: &'a Texts, configuration: &'a Configuration, id: DeviceId) -> &'a str {
    configuration
        .device(id)
        .map_or(texts.unknown_device, |device| named_device(texts, device))
}

/// Returns the name of `device`, or the text for a device without a name.
fn named_device<'a>(texts: &'a Texts, device: &'a Device) -> &'a str {
    device.name.as_deref().unwrap_or(texts.unnamed_device)
}

/// Returns the name of `activity`, or the text for an activity without a name.
fn named_activity<'a>(texts: &'a Texts, activity: &'a Activity) -> &'a str {
    activity.name.as_deref().unwrap_or(texts.unnamed_activity)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Title of the sections the tests build.
    const TITLE: &str = "Title";

    /// Note of the sections the tests build.
    const NOTE: &str = "Nothing here.";

    /// A listing with rows shows them, and one without rows shows its note.
    #[test]
    fn shows_the_note_of_an_empty_listing() {
        assert_eq!(
            Section::listing(Icon::Info, TITLE, vec![DetailRow::name(TITLE)], NOTE).body,
            SectionBody::Rows(vec![DetailRow::name(TITLE)])
        );
        assert_eq!(
            Section::<DetailRow>::listing(Icon::Info, TITLE, Vec::new(), NOTE).body,
            SectionBody::Note(NOTE)
        );
    }

    /// A section that is left out when empty exists only with rows.
    #[test]
    fn leaves_out_an_empty_section() {
        assert!(Section::<DetailRow>::unless_empty(Icon::Info, TITLE, Vec::new()).is_none());
        assert!(Section::unless_empty(Icon::Info, TITLE, vec![DetailRow::name(TITLE)]).is_some());
    }
}
