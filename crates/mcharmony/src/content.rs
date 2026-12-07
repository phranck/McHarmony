//! What the window shows, decided without drawing it: the sidebar's sections and rows, and the
//! detail of the selected device or activity.
//!
//! [`App::content`](crate::app::App::content) puts these parts together, and
//! [`App::view`](crate::app::App::view) only lays them out.

use mcharmony_config::{
    Action, Activity, ActivityId, Assignment, Button, Configuration, Device, DeviceId,
};

use crate::icons::Icon;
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
    /// The state of the remote on the right of the header.
    pub status: Status<'a>,
    /// The sidebar's sections, or the note that stands in for them.
    pub sidebar: Sidebar<'a>,
    /// The detail of the selection, or `None` while nothing is selected.
    pub detail: Option<Detail<'a>>,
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
    Sections(Vec<SidebarSection<'a>>),
}

/// One section of the sidebar, such as the devices.
#[derive(Debug, PartialEq, Eq)]
pub struct SidebarSection<'a> {
    /// The icon in front of the section's title.
    pub icon: Icon,
    /// The section's title.
    pub title: &'a str,
    /// The note shown instead of rows when the section has none.
    pub empty_note: &'a str,
    /// The rows, in the order of the configuration.
    pub rows: Vec<SidebarRow<'a>>,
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
    pub sections: Vec<DetailSection<'a>>,
}

/// One section of the detail, such as a device's commands.
#[derive(Debug, PartialEq, Eq)]
pub struct DetailSection<'a> {
    /// The icon in front of the section's title.
    pub icon: Icon,
    /// The section's title.
    pub title: &'a str,
    /// The rows, or an empty list when the section shows its note.
    pub rows: Vec<DetailRow>,
    /// The note shown instead of rows when there are none, or `None` for a section that is left
    /// out when empty.
    pub empty_note: Option<&'a str>,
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
        SidebarSection {
            icon: Icon::Devices,
            title: texts.devices_title,
            empty_note: texts.no_devices,
            rows: configuration
                .devices
                .iter()
                .map(|device| row(&device.name, Selection::Device(device.id)))
                .collect(),
        },
        SidebarSection {
            icon: Icon::Play,
            title: texts.activities_title,
            empty_note: texts.no_activities,
            rows: configuration
                .activities
                .iter()
                .map(|activity| row(&activity.name, Selection::Activity(activity.id)))
                .collect(),
        },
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

/// Builds the detail of `selection`, or `None` when `configuration` does not hold it.
pub fn detail<'a>(
    texts: &'a Texts,
    configuration: &'a Configuration,
    selection: Selection,
) -> Option<Detail<'a>> {
    match selection {
        Selection::Device(id) => configuration
            .device(id)
            .map(|device| device_detail(texts, configuration, device)),
        Selection::Activity(id) => configuration
            .activity(id)
            .map(|activity| activity_detail(texts, configuration, activity)),
    }
}

/// The detail of a device: what it is, its commands, and what its own keys and buttons do.
fn device_detail<'a>(
    texts: &'a Texts,
    configuration: &'a Configuration,
    device: &'a Device,
) -> Detail<'a> {
    let mut sections = vec![
        DetailSection {
            icon: Icon::Info,
            title: texts.device_title,
            rows: vec![
                DetailRow::labeled(texts.manufacturer_label, &device.manufacturer),
                DetailRow::labeled(texts.model_label, &device.model),
                DetailRow::labeled(texts.kind_label, &device.kind),
            ],
            empty_note: None,
        },
        DetailSection {
            icon: Icon::ListBullets,
            title: texts.commands_title,
            rows: device
                .commands
                .iter()
                .map(|command| DetailRow::name(&command.name))
                .collect(),
            empty_note: Some(texts.no_commands),
        },
    ];
    sections.extend(button_sections(texts, configuration, &device.buttons));
    Detail {
        title: &device.name,
        sections,
    }
}

/// The detail of an activity: the devices it uses and what its keys and buttons do.
fn activity_detail<'a>(
    texts: &'a Texts,
    configuration: &'a Configuration,
    activity: &'a Activity,
) -> Detail<'a> {
    let mut sections = vec![DetailSection {
        icon: Icon::Devices,
        title: texts.devices_title,
        rows: activity
            .devices
            .iter()
            .map(|id| DetailRow::name(device_name(texts, configuration, *id)))
            .collect(),
        empty_note: Some(texts.no_activity_devices),
    }];
    sections.extend(button_sections(texts, configuration, &activity.buttons));
    Detail {
        title: &activity.name,
        sections,
    }
}

/// The sections of keys, touch screen buttons and gestures, each left out when it has no row.
/// Touch screen buttons are ordered by their place in the menu, keys and gestures keep the order
/// of the configuration.
fn button_sections<'a>(
    texts: &'a Texts,
    configuration: &Configuration,
    buttons: &[Assignment],
) -> Vec<DetailSection<'a>> {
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
                *position,
                DetailRow {
                    label: label.clone(),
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
        (Icon::Keyboard, texts.keys_title, keys),
        (
            Icon::HandTap,
            texts.screen_title,
            screen.into_iter().map(|(_, row)| row).collect(),
        ),
        (Icon::HandSwipeRight, texts.gestures_title, gestures),
    ]
    .into_iter()
    .filter(|(_, _, rows)| !rows.is_empty())
    .map(|(icon, title, rows)| DetailSection {
        icon,
        title,
        rows,
        empty_note: None,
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
    let mut lines = Vec::new();
    if let Some(action) = &assignment.press {
        lines.push(action_text(texts, configuration, action));
    }
    for (label, action) in [
        (texts.long_press_label, &assignment.long_press),
        (texts.double_press_label, &assignment.double_press),
    ] {
        if let Some(action) = action {
            lines.push(format!(
                "{label}{}{}",
                texts.label_separator,
                action_text(texts, configuration, action)
            ));
        }
    }
    lines
}

/// Describes an action: the device and its command, or the remote's own function.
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
    }
}

/// Returns the name of the device `id`, or the text for an unknown device.
fn device_name<'a>(texts: &'a Texts, configuration: &'a Configuration, id: DeviceId) -> &'a str {
    configuration
        .device(id)
        .map_or(texts.unknown_device, |device| device.name.as_str())
}
