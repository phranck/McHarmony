//! What the remote's screen shows for the selection, decided without drawing it: the page, its
//! title, the dots of the pages beside it, and what fills it.
//!
//! The pages follow the `juniper` interface of the Touch's firmware 4.15.330. Without a running
//! activity its carousel holds two pages, the home screen with the list of activities and the
//! favorites, and shows the home screen. A running activity adds its commands and, with a numpad button, its
//! number keys after them, and the remote opens the page its `StartScreen` names when the activity
//! has it, and else the commands. A selected device shows the remote without a running activity,
//! and a selected activity shows it running. Texts of the remote's own come in the language the
//! configuration gives the remote.

use std::collections::BTreeMap;

use mcharmony_config::{
    Action, Activity, ActivityKind, Assignment, Button, Configuration, ScreenPage, StartScreen,
};

use crate::clock::ClockTime;
use crate::content::Selection;
use crate::icons::ScreenIcon;
use crate::texts::{Language, Texts};

/// What the remote's screen shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    /// The title in the header, in capitals as the remote writes it.
    pub title: String,
    /// How many pages the carousel holds, one dot each. The header shows the dots only when there
    /// is more than one.
    pub page_count: usize,
    /// The place of the shown page in the carousel, counted from 0, whose dot is lit.
    pub current_page: usize,
    /// Whether an activity runs, which shows the gesture arrow in the footer.
    pub activity_running: bool,
    /// The time the clock in the header shows, such as `21:08`, or `None` before the first tick.
    pub clock: Option<String>,
    /// The page and what fills it.
    pub page: Page,
}

/// A page of the remote's screen with what fills it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// The home screen: one row per activity, in the remote's order.
    Home(Vec<HomeRow>),
    /// An activity's touch screen commands, each label in capitals, with a line break where the
    /// remote breaks it.
    Commands(Vec<String>),
    /// The favorite channels, each as the number the remote dials, empty when it has none.
    Favorites(Vec<String>),
    /// The twelve number keys, in the order the remote lays them out, three to a row.
    Numpad(Vec<NumpadKey>),
}

/// One row of the home screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeRow {
    /// The activity's name in capitals, its first space turned into a line break.
    pub label: String,
    /// The picture in front of the name, which stands in for the remote's picture of the
    /// activity's kind.
    pub picture: ScreenIcon,
}

/// One key of the numpad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumpadKey {
    /// The key's label, such as `2` or `.-`.
    pub label: &'static str,
    /// The letters under the digit, such as `ABC`, or `None` for a key without letters.
    pub letters: Option<&'static str>,
    /// Whether the key is shown. The remote hides a key no button of the activity sends.
    pub shown: bool,
}

/// Bytes after which the remote breaks a command's label onto a second line. The firmware's Lua
/// counts the bytes of the UTF-8 text, not its letters.
const COMMAND_LINE_LENGTH: usize = 14;

/// Labels the remote writes as they are, without a space between their joined words.
const UNSPACED_LABELS: [&str; 2] = ["TiVo", "SetUp"];

/// The keys of the numpad in the remote's order: each label, its letters, and the commands of a
/// numpad button that make it shown.
const NUMPAD_KEYS: [(&str, Option<&str>, &[&str]); 12] = [
    ("1", None, &["1"]),
    ("2", Some("ABC"), &["2"]),
    ("3", Some("DEF"), &["3"]),
    ("4", Some("GHI"), &["4"]),
    ("5", Some("JKL"), &["5"]),
    ("6", Some("MNO"), &["6"]),
    ("7", Some("PQRS"), &["7"]),
    ("8", Some("TUV"), &["8"]),
    ("9", Some("WXYZ"), &["9"]),
    (".-", None, &["-", ".", "*", "NumberPlus"]),
    ("0", None, &["0"]),
    ("E", None, &["Enter", "NumberEnter", "#", "ENT"]),
];

/// The pages of an activity's carousel McHarmony draws, in the order firmware 4.15.330 adds them
/// after the home screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CarouselPage {
    /// The home screen, always the first page.
    Home,
    /// The favorite channels, only for the activity that owns them.
    Favorites,
    /// The touch screen commands.
    Commands,
    /// The number keys, only for an activity with a numpad button.
    Numpad,
}

/// The page of an activity's carousel the remote opens on when the activity starts, which is
/// never the home screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpeningPage {
    /// The favorite channels.
    Favorites,
    /// The touch screen commands.
    Commands,
    /// The number keys.
    Numpad,
}

impl From<OpeningPage> for CarouselPage {
    /// Returns the carousel page `page` stands for.
    fn from(page: OpeningPage) -> Self {
        match page {
            OpeningPage::Favorites => Self::Favorites,
            OpeningPage::Commands => Self::Commands,
            OpeningPage::Numpad => Self::Numpad,
        }
    }
}

/// The carousel without a running activity, in the order firmware 4.15.330 adds its pages.
const IDLE_CAROUSEL: [CarouselPage; 2] = [CarouselPage::Home, CarouselPage::Favorites];

/// Returns what the remote's screen shows for `selection` in `configuration`, with the clock at
/// `clock`. A device, and an activity `configuration` does not hold, show the home screen of
/// [`IDLE_CAROUSEL`].
#[must_use]
pub fn screen(
    configuration: &Configuration,
    selection: Selection,
    clock: Option<ClockTime>,
) -> Screen {
    let texts = Language::from_locale(configuration.language.as_deref()).texts();
    let clock = clock.map(|time| time.to_string());
    let activity = match selection {
        Selection::Activity(id) => configuration.activity(id),
        Selection::Device(_) => None,
    };
    let Some(activity) = activity else {
        return Screen {
            title: remote_capitals(texts.screen_home_title),
            page_count: IDLE_CAROUSEL.len(),
            current_page: 0,
            activity_running: false,
            clock,
            page: home(texts, configuration),
        };
    };
    let has_numpad = activity.buttons.iter().any(|assignment| {
        matches!(
            assignment.button,
            Button::Screen {
                page: ScreenPage::Numpad,
                ..
            }
        )
    });
    let pages: Vec<CarouselPage> = [
        Some(CarouselPage::Home),
        activity.favorites.as_ref().map(|_| CarouselPage::Favorites),
        Some(CarouselPage::Commands),
        has_numpad.then_some(CarouselPage::Numpad),
    ]
    .into_iter()
    .flatten()
    .collect();
    let first = match activity.start_screen {
        StartScreen::Favorites if activity.favorites.is_some() => OpeningPage::Favorites,
        StartScreen::Numpad if has_numpad => OpeningPage::Numpad,
        StartScreen::Commands | StartScreen::Favorites | StartScreen::Numpad => {
            OpeningPage::Commands
        }
    };
    let (title, page) = match first {
        OpeningPage::Favorites => (
            texts.screen_favorites_title,
            Page::Favorites(
                activity
                    .favorites
                    .iter()
                    .flatten()
                    .map(|favorite| favorite.number.clone().unwrap_or_default())
                    .collect(),
            ),
        ),
        OpeningPage::Numpad => (
            texts.screen_numpad_title,
            Page::Numpad(numpad_keys(&activity.buttons)),
        ),
        OpeningPage::Commands => (
            activity_name(texts, activity),
            Page::Commands(commands(&activity.buttons)),
        ),
    };
    Screen {
        title: remote_capitals(title),
        page_count: pages.len(),
        current_page: pages
            .iter()
            .position(|page| *page == CarouselPage::from(first))
            .unwrap_or_default(),
        activity_running: true,
        clock,
        page,
    }
}

/// The home screen of `configuration`: one row per activity, in the remote's order.
fn home(texts: &Texts, configuration: &Configuration) -> Page {
    Page::Home(
        configuration
            .activities
            .iter()
            .map(|activity| HomeRow {
                label: remote_capitals(activity_name(texts, activity)).replacen(' ', "\n", 1),
                picture: picture(activity.kind),
            })
            .collect(),
    )
}

/// Returns the name of `activity`, or the text for an activity without a name.
fn activity_name<'a>(texts: &'a Texts, activity: &'a Activity) -> &'a str {
    activity.name.as_deref().unwrap_or(texts.unnamed_activity)
}

/// Returns the icon that stands in for the remote's picture of an activity of `kind`.
fn picture(kind: ActivityKind) -> ScreenIcon {
    match kind {
        ActivityKind::WatchTv | ActivityKind::SmartTv => ScreenIcon::Television,
        ActivityKind::AppleTv | ActivityKind::RokuTv | ActivityKind::FireTv => {
            ScreenIcon::MonitorPlay
        }
        ActivityKind::WatchMovie => ScreenIcon::FilmStrip,
        ActivityKind::PlayGame => ScreenIcon::GameController,
        ActivityKind::ListenToMusic | ActivityKind::Sonos | ActivityKind::Heos => {
            ScreenIcon::MusicNotes
        }
        ActivityKind::VideoCall => ScreenIcon::VideoCamera,
        ActivityKind::PcTv => ScreenIcon::Desktop,
        ActivityKind::Other => ScreenIcon::Play,
    }
}

/// Returns `text` in capitals as the remote's labels write it. Firmware 4.15.330 sets no locale,
/// so Lua's `string.upper` (`draws/widgets/label.lua`) changes the ASCII letters only, and a
/// letter such as `ü` stays as it is.
fn remote_capitals(text: &str) -> String {
    text.to_ascii_uppercase()
}

/// The labels of the command list among `buttons`, in the order of `reorderActivityButtonMaps` in
/// `appscommon/harmony.lua` of firmware 4.15.330: first the unordered touch screen buttons in the
/// order of `buttons`, then the menu by `IndexInMenu`. Of menu buttons with the same place the last
/// one keeps it, a removed one takes none, and a menu button without a place is left out, where
/// the firmware fails on it. The firmware walks the menu with Lua's `pairs`, whose order Lua
/// leaves open, so the menu's order by place is the order the measured Touch shows.
///
/// A button stands on the list when it is not removed, does something when pressed and has a
/// label. The firmware has no case for a button without a label, and McHarmony draws no empty
/// row.
fn commands(buttons: &[Assignment]) -> Vec<String> {
    let mut unordered = Vec::new();
    let mut menu = BTreeMap::new();
    for assignment in buttons {
        match &assignment.button {
            Button::Screen {
                page: ScreenPage::Menu,
                removed: false,
                position: Some(place),
                ..
            } => {
                menu.insert(*place, assignment);
            }
            Button::Screen {
                page: ScreenPage::Menu,
                removed: false,
                position: None,
                ..
            } => {}
            Button::Screen {
                page: ScreenPage::Menu | ScreenPage::Unordered,
                ..
            } => unordered.push(assignment),
            _ => {}
        }
    }
    unordered
        .into_iter()
        .chain(menu.into_values())
        .filter(|assignment| assignment.press.is_some())
        .filter_map(|assignment| match &assignment.button {
            Button::Screen {
                label: Some(label),
                removed: false,
                ..
            } => Some(command_label(label)),
            _ => None,
        })
        .collect()
}

/// Returns `label` as the remote writes it on the command list, as `newCommandButton` and
/// `newMenuItem` in `juniper/style.lua` do: a space between an ASCII lower case and an ASCII upper
/// case letter, unless the label is one of [`UNSPACED_LABELS`], then the rest after
/// [`COMMAND_LINE_LENGTH`] bytes on a second line without ASCII spaces at its ends, and all of it
/// in [`remote_capitals`]. The first line keeps its bytes as they are. A letter the break cuts in
/// two reads as a replacement character on each line.
fn command_label(label: &str) -> String {
    let spaced = if UNSPACED_LABELS.contains(&label) {
        label.to_owned()
    } else {
        let mut spaced = String::new();
        let mut previous: Option<char> = None;
        for character in label.chars() {
            if previous.is_some_and(|previous| previous.is_ascii_lowercase())
                && character.is_ascii_uppercase()
            {
                spaced.push(' ');
            }
            spaced.push(character);
            previous = Some(character);
        }
        spaced
    };
    let bytes = spaced.as_bytes();
    if bytes.len() <= COMMAND_LINE_LENGTH {
        return remote_capitals(&spaced);
    }
    let (first, rest) = bytes.split_at(COMMAND_LINE_LENGTH);
    let rest = String::from_utf8_lossy(rest);
    remote_capitals(&format!(
        "{}\n{}",
        String::from_utf8_lossy(first),
        rest.trim_matches(|character: char| character.is_ascii_whitespace())
    ))
}

/// The twelve numpad keys, each shown when one of the numpad buttons among `buttons` sends one of
/// its commands.
fn numpad_keys(buttons: &[Assignment]) -> Vec<NumpadKey> {
    let sent: Vec<&str> = buttons
        .iter()
        .filter_map(|assignment| match (&assignment.button, &assignment.press) {
            (
                Button::Screen {
                    page: ScreenPage::Numpad,
                    ..
                },
                Some(Action::Command { command, .. }),
            ) => Some(command.as_str()),
            _ => None,
        })
        .collect();
    NUMPAD_KEYS
        .iter()
        .map(|(label, letters, commands)| NumpadKey {
            label,
            letters: *letters,
            shown: commands.iter().any(|command| sent.contains(command)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcharmony_config::fixtures::{self, LISTEN_TO_MUSIC, TV, WATCH_TV};
    use mcharmony_config::{ACTIVITY_LIST, CONTEXT, ConfigurationFiles, MAP_LIST};

    /// Parses the fixtures with each file of `replacements` replaced by its text.
    fn configuration_with(replacements: &[(&str, &str)]) -> Configuration {
        let all = fixtures::files();
        let files: ConfigurationFiles = all
            .names()
            .map(|name| {
                let text = replacements
                    .iter()
                    .find(|(replaced, _)| *replaced == name)
                    .map_or_else(|| all.get(name).unwrap_or_default(), |(_, text)| *text);
                (name, text)
            })
            .collect();
        Configuration::parse(&files).expect("the configuration parses")
    }

    /// The fixtures as they are.
    fn configuration() -> Configuration {
        configuration_with(&[])
    }

    /// A selected device shows the home screen as the first of the two pages home and favorites,
    /// in the remote's language, with every activity's name broken at its first space and the
    /// picture of its kind.
    #[test]
    fn shows_the_home_screen_for_a_device() {
        assert_eq!(
            screen(&configuration(), Selection::Device(TV), None),
            Screen {
                title: "ACTIVITIES".to_owned(),
                page_count: 2,
                current_page: 0,
                activity_running: false,
                clock: None,
                page: Page::Home(vec![
                    HomeRow {
                        label: "WATCH\nTV".to_owned(),
                        picture: ScreenIcon::Television,
                    },
                    HomeRow {
                        label: "LISTEN\nTO MUSIC".to_owned(),
                        picture: ScreenIcon::MusicNotes,
                    },
                ]),
            }
        );
    }

    /// A remote set to German titles its home screen in German, whatever the window's language.
    #[test]
    fn titles_the_screen_in_the_remote_language() {
        let german = configuration_with(&[(CONTEXT, r#"{"Language":"de-DE"}"#)]);
        assert_eq!(
            screen(&german, Selection::Device(TV), None).title,
            "AKTIONEN"
        );
    }

    /// The activity that owns the favorites and opens on them shows them, as the second of its
    /// pages home, favorites and commands, with the clock it is given.
    #[test]
    fn shows_the_favorites_of_an_activity_that_opens_on_them() {
        let shown = screen(
            &configuration(),
            Selection::Activity(WATCH_TV),
            Some(ClockTime { hour: 7, minute: 5 }),
        );
        assert_eq!(
            shown,
            Screen {
                title: "FAVORITES".to_owned(),
                page_count: 3,
                current_page: 1,
                activity_running: true,
                clock: Some("07:05".to_owned()),
                page: Page::Favorites(vec!["1".to_owned(), "102".to_owned()]),
            }
        );
    }

    /// An activity without favorites and number keys opens on its commands, the second of its two
    /// pages, titled with its name, also when it asks for the number keys.
    #[test]
    fn shows_the_commands_of_an_activity_without_other_pages() {
        let numpad_wanted = configuration_with(&[(
            ACTIVITY_LIST,
            r#"{"Activities":[{"Id-":1000002,"Name":"Listen to Music","StartScreen":"Numpad"}]}"#,
        )]);
        for configuration in [configuration(), numpad_wanted] {
            let shown = screen(&configuration, Selection::Activity(LISTEN_TO_MUSIC), None);
            assert_eq!(
                (
                    shown.title.as_str(),
                    shown.page_count,
                    shown.current_page,
                    shown.page
                ),
                ("LISTEN TO MUSIC", 2, 1, Page::Commands(Vec::new()))
            );
        }
    }

    /// A touch screen button with a press and a label stands on the command list, the unordered
    /// ones first in the order of the map and then the menu in its order, with spaces between
    /// joined words and the rest after 14 characters on a second line without spaces at its ends.
    /// A removed one, one without a press and one of the numpad do not.
    #[test]
    fn lists_the_commands_as_the_remote_labels_them() {
        let configuration = configuration_with(&[
            (
                ACTIVITY_LIST,
                r#"{"Activities":[{"Id-":1000001,"Name":"Watch TV","StartScreen":"Commands"}]}"#,
            ),
            (
                MAP_LIST,
                r#"{"ButtonMaps":[{"__type":"ActivityButtonMap","ActivityId-":1000001,"Buttons":[
                {"__type":"SoftRemoteButton","TextOnRemote":"PageUp","FunctionGroupType":0,"MenuItem":{"IndexInMenu":1},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"PageUp"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"SetUp","FunctionGroupType":36,"MenuItem":{"IndexInMenu":0},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"SetUp"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"Exit","MenuItem":{"IndexInMenu":7},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Exit"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"PictureInPictureMode","FunctionGroupType":0,"MenuItem":{"IndexInMenu":2},"ButtonAction":{"__type":"ButtonClientAction","ActionName":"Pip"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"Channel Guide  Up ","FunctionGroupType":7,"MenuItem":{"IndexInMenu":6},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Guide"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"Red","FunctionGroupType":0,"MenuItem":{"IndexInMenu":3},"ButtonState":4,"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Red"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"Info","FunctionGroupType":0,"MenuItem":{"IndexInMenu":4}},
                {"__type":"SoftRemoteButton","TextOnRemote":"1","FunctionGroupType":2,"MenuItem":{"IndexInMenu":0},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"1"}}]}]}"#,
            ),
        ]);
        let shown = screen(&configuration, Selection::Activity(WATCH_TV), None);
        assert_eq!(shown.title, "WATCH TV");
        assert_eq!(
            shown.page,
            Page::Commands(vec![
                "EXIT".to_owned(),
                "CHANNEL GUIDE \nUP".to_owned(),
                "SETUP".to_owned(),
                "PAGE UP".to_owned(),
                "PICTURE IN PIC\nTURE MODE".to_owned(),
            ])
        );
    }

    /// Of menu buttons with the same `IndexInMenu` the last one stands on the list, a removed one
    /// takes no place, and a menu button without a place is left out.
    #[test]
    fn orders_the_menu_as_the_remote_does() {
        let configuration = configuration_with(&[
            (
                ACTIVITY_LIST,
                r#"{"Activities":[{"Id-":1000001,"Name":"Watch TV","StartScreen":"Commands"}]}"#,
            ),
            (
                MAP_LIST,
                r#"{"ButtonMaps":[{"__type":"ActivityButtonMap","ActivityId-":1000001,"Buttons":[
                {"__type":"SoftRemoteButton","TextOnRemote":"Second","FunctionGroupType":0,"MenuItem":{"IndexInMenu":1},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Second"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"Third","FunctionGroupType":0,"MenuItem":{"IndexInMenu":1},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Third"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"Hidden","FunctionGroupType":0,"ButtonState":4,"MenuItem":{"IndexInMenu":1},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Hidden"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"Nowhere","FunctionGroupType":0,"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Nowhere"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"First","FunctionGroupType":36,"MenuItem":{"IndexInMenu":0},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"First"}}]}]}"#,
            ),
        ]);
        let shown = screen(&configuration, Selection::Activity(WATCH_TV), None);
        assert_eq!(
            shown.page,
            Page::Commands(vec!["FIRST".to_owned(), "THIRD".to_owned()])
        );
    }

    /// A label is spaced and set in capitals on its ASCII letters only, and broken after 14 bytes,
    /// as the firmware's Lua counts them, so that a letter cut in two reads as a replacement
    /// character on both lines.
    #[test]
    fn breaks_and_capitalizes_a_label_as_the_remote_counts_bytes() {
        assert_eq!(command_label("MenüÜbersichtAn"), "MENüÜBERSICH\nT AN");
        assert_eq!(command_label("GrünesLicht"), "GRüNES LICHT");
        assert_eq!(
            command_label("Lautstärken Ändern"),
            "LAUTSTäRKEN \u{fffd}\n\u{fffd}NDERN"
        );
    }

    /// An activity that opens on its number keys shows them as its last page, each key shown
    /// only when a numpad button sends its command, a removed one as well.
    #[test]
    fn shows_the_number_keys_of_an_activity_that_opens_on_them() {
        let configuration = configuration_with(&[
            (
                ACTIVITY_LIST,
                r#"{"Activities":[{"Id-":1000001,"Name":"Watch TV","StartScreen":"Numpad"}]}"#,
            ),
            (
                MAP_LIST,
                r#"{"ButtonMaps":[{"__type":"ActivityButtonMap","ActivityId-":1000001,"Buttons":[
                {"__type":"SoftRemoteButton","TextOnRemote":"2","FunctionGroupType":2,"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"2"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"3","FunctionGroupType":2,"ButtonState":4,"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"3"}},
                {"__type":"SoftRemoteButton","TextOnRemote":"Enter","FunctionGroupType":2,"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"NumberEnter"}}]}]}"#,
            ),
        ]);
        let shown = screen(&configuration, Selection::Activity(WATCH_TV), None);
        assert_eq!(
            (shown.title.as_str(), shown.page_count, shown.current_page),
            ("123", 3, 2)
        );
        let Page::Numpad(keys) = shown.page else {
            panic!("the numpad, not {:?}", shown.page);
        };
        let shown_keys: Vec<_> = keys
            .iter()
            .filter(|key| key.shown)
            .map(|key| (key.label, key.letters))
            .collect();
        assert_eq!(
            shown_keys,
            [("2", Some("ABC")), ("3", Some("DEF")), ("E", None)]
        );
        assert_eq!(keys.len(), 12);
    }

    /// A numpad button gives the activity its numpad page, also when it sends no command of a
    /// key, so that page shows no key.
    #[test]
    fn has_a_numpad_page_for_any_numpad_button() {
        let configuration = configuration_with(&[
            (
                ACTIVITY_LIST,
                r#"{"Activities":[{"Id-":1000001,"Name":"Watch TV","StartScreen":"Numpad"}]}"#,
            ),
            (
                MAP_LIST,
                r#"{"ButtonMaps":[{"__type":"ActivityButtonMap","ActivityId-":1000001,"Buttons":[
                {"__type":"SoftRemoteButton","TextOnRemote":"Input","FunctionGroupType":2,"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Input"}}]}]}"#,
            ),
        ]);
        let shown = screen(&configuration, Selection::Activity(WATCH_TV), None);
        assert_eq!((shown.page_count, shown.current_page), (3, 2));
        let Page::Numpad(keys) = shown.page else {
            panic!("the numpad, not {:?}", shown.page);
        };
        assert!(keys.iter().all(|key| !key.shown));
    }
}
