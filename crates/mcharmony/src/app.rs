//! The window's state, its update function and its view.
//!
//! [`App::update`] and [`App::content`] hold the logic and run in tests without a screen.
//! [`App::view`] only lays out what [`App::content`] decided.

use iced::widget::{column, container, row, text};
use iced::{Element, Fill, Subscription};

use crate::texts::{Language, Texts};
use crate::watcher::{self, RemoteState};

/// Font size of a notice and of the rows that describe the remote.
const TEXT_SIZE: f32 = 18.0;

/// Space in logical pixels between a label and its value, and between two rows.
const SPACING: f32 = 12.0;

/// The messages the window reacts to.
#[derive(Clone, Debug)]
pub enum Message {
    /// The watcher saw the remote's state change.
    Remote(RemoteState),
}

/// What the window shows, decided without drawing it.
#[derive(Debug, PartialEq, Eq)]
pub enum Content<'a> {
    /// A single sentence, such as that no remote is connected.
    Notice(&'a str),
    /// Rows of a label and a value that describe the connected remote.
    Rows(Vec<(&'a str, &'a str)>),
}

/// The state of the window.
#[derive(Debug)]
pub struct App {
    /// The texts in the language the system asks for.
    texts: &'static Texts,
    /// The last state the watcher reported. Starts as [`RemoteState::Absent`].
    remote: RemoteState,
}

impl App {
    /// Creates the window's state with the texts of `language` and no remote connected.
    #[must_use]
    pub fn new(language: Language) -> Self {
        Self {
            texts: language.texts(),
            remote: RemoteState::default(),
        }
    }

    /// Applies `message` to the state.
    pub fn update(&mut self, message: Message) {
        let Message::Remote(state) = message;
        self.remote = state;
    }

    /// Decides what the window shows for the remote's state.
    #[must_use]
    pub fn content(&self) -> Content<'_> {
        match &self.remote {
            RemoteState::Absent => Content::Notice(self.texts.no_remote),
            RemoteState::Unreadable => Content::Notice(self.texts.unreadable_remote),
            RemoteState::UsbUnavailable => Content::Notice(self.texts.usb_unavailable),
            RemoteState::Identified(info) => Content::Rows(vec![
                (self.texts.model_label, info.model.name()),
                (self.texts.firmware_label, &info.firmware),
            ]),
        }
    }

    /// Returns the window's title.
    #[must_use]
    pub fn title(&self) -> String {
        self.texts.window_title.to_owned()
    }

    /// Lays out [`App::content`] in the middle of the window.
    #[must_use]
    pub fn view(&self) -> Element<'_, Message> {
        let body: Element<'_, Message> = match self.content() {
            Content::Notice(notice) => text(notice).size(TEXT_SIZE).into(),
            Content::Rows(rows) => column(rows.into_iter().map(|(label, value)| {
                row![text(label).size(TEXT_SIZE), text(value).size(TEXT_SIZE)]
                    .spacing(SPACING)
                    .into()
            }))
            .spacing(SPACING)
            .into(),
        };
        container(body).center(Fill).into()
    }

    /// Listens to the watcher for as long as the window is open, whatever the state. It takes
    /// the state only because iced hands it to every subscription function.
    pub fn subscription(_state: &Self) -> Subscription<Message> {
        Subscription::run(watcher::states).map(Message::Remote)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::{ENGLISH, GERMAN};
    use mcharmony_protocol::fixtures::{TOUCH_FIRMWARE, touch};

    /// The window starts by saying that no remote is connected.
    #[test]
    fn says_that_no_remote_is_connected_at_start() {
        let app = App::new(Language::English);
        assert_eq!(app.content(), Content::Notice(ENGLISH.no_remote));
    }

    /// An identified remote is shown with its model and firmware.
    #[test]
    fn shows_model_and_firmware_of_a_plugged_remote() {
        let mut app = App::new(Language::English);
        app.update(Message::Remote(RemoteState::Identified(touch())));
        assert_eq!(
            app.content(),
            Content::Rows(vec![
                (ENGLISH.model_label, touch().model.name()),
                (ENGLISH.firmware_label, TOUCH_FIRMWARE),
            ])
        );
    }

    /// After unplugging, the window says again that no remote is connected.
    #[test]
    fn says_that_no_remote_is_connected_after_unplugging() {
        let mut app = App::new(Language::German);
        app.update(Message::Remote(RemoteState::Identified(touch())));
        app.update(Message::Remote(RemoteState::Absent));
        assert_eq!(app.content(), Content::Notice(GERMAN.no_remote));
    }

    /// A remote that did not answer is reported as unreadable.
    #[test]
    fn says_that_a_remote_could_not_be_read() {
        let mut app = App::new(Language::English);
        app.update(Message::Remote(RemoteState::Unreadable));
        assert_eq!(app.content(), Content::Notice(ENGLISH.unreadable_remote));
    }

    /// Without USB access the window says so instead of claiming that a remote is connected.
    #[test]
    fn says_that_usb_devices_cannot_be_accessed() {
        let mut app = App::new(Language::German);
        app.update(Message::Remote(RemoteState::UsbUnavailable));
        assert_eq!(app.content(), Content::Notice(GERMAN.usb_unavailable));
    }

    /// The labels of the rows come from the chosen language's table.
    #[test]
    fn labels_the_rows_in_the_chosen_language() {
        let mut app = App::new(Language::German);
        app.update(Message::Remote(RemoteState::Identified(touch())));
        assert_eq!(
            app.content(),
            Content::Rows(vec![
                (GERMAN.model_label, touch().model.name()),
                (GERMAN.firmware_label, TOUCH_FIRMWARE),
            ])
        );
    }
}
