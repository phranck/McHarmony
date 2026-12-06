//! The window's state, its update function and its view.
//!
//! [`App::update`] and [`App::content`] hold the logic and run in tests without a screen.
//! [`App::view`] only lays out what [`App::content`] decided.

use iced::widget::{column, container, row, text};
use iced::{Element, Fill, Subscription};
use mcharmony_protocol::SysInfo;

use crate::texts::{Language, Texts};
use crate::watcher::{self, RemoteEvent};

/// Font size of a notice and of the rows that describe the remote.
const TEXT_SIZE: f32 = 18.0;

/// Space in logical pixels between a label and its value, and between two rows.
const SPACING: f32 = 12.0;

/// What the app knows about the remote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Connection {
    /// No Harmony Touch is connected. The state at start, until the watcher reports otherwise.
    #[default]
    None,
    /// A Harmony Touch is connected and identified itself.
    Identified(SysInfo),
    /// A Harmony Touch is connected but could not be read.
    Unreadable,
}

/// The messages the window reacts to.
#[derive(Clone, Debug)]
pub enum Message {
    /// The watcher saw the remote appear, disappear or fail to answer.
    Remote(RemoteEvent),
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
    /// What is known about the remote. Starts as [`Connection::None`].
    connection: Connection,
}

impl App {
    /// Creates the window's state with the texts of `language` and no remote connected.
    #[must_use]
    pub fn new(language: Language) -> Self {
        Self {
            texts: language.texts(),
            connection: Connection::default(),
        }
    }

    /// Applies `message` to the state.
    pub fn update(&mut self, message: Message) {
        let Message::Remote(event) = message;
        self.connection = match event {
            RemoteEvent::Connected(info) => Connection::Identified(info),
            RemoteEvent::Unreadable => Connection::Unreadable,
            RemoteEvent::Disconnected => Connection::None,
        };
    }

    /// Decides what the window shows for the current connection.
    #[must_use]
    pub fn content(&self) -> Content<'_> {
        match &self.connection {
            Connection::None => Content::Notice(self.texts.no_remote),
            Connection::Unreadable => Content::Notice(self.texts.unreadable_remote),
            Connection::Identified(info) => Content::Rows(vec![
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
        Subscription::run(watcher::events).map(Message::Remote)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::{ENGLISH, GERMAN};
    use mcharmony_protocol::Model;

    /// The system information of a Harmony Touch with firmware 4.15.330.
    fn touch() -> SysInfo {
        SysInfo {
            model: Model::HarmonyTouch,
            firmware: "4.15.330".to_owned(),
        }
    }

    #[test]
    fn says_that_no_remote_is_connected_at_start() {
        let app = App::new(Language::English);
        assert_eq!(app.content(), Content::Notice(ENGLISH.no_remote));
    }

    #[test]
    fn shows_model_and_firmware_of_a_plugged_remote() {
        let mut app = App::new(Language::English);
        app.update(Message::Remote(RemoteEvent::Connected(touch())));
        assert_eq!(
            app.content(),
            Content::Rows(vec![("Model", "Harmony Touch"), ("Firmware", "4.15.330")])
        );
    }

    #[test]
    fn says_that_no_remote_is_connected_after_unplugging() {
        let mut app = App::new(Language::German);
        app.update(Message::Remote(RemoteEvent::Connected(touch())));
        app.update(Message::Remote(RemoteEvent::Disconnected));
        assert_eq!(app.content(), Content::Notice(GERMAN.no_remote));
    }

    #[test]
    fn says_that_a_remote_could_not_be_read() {
        let mut app = App::new(Language::English);
        app.update(Message::Remote(RemoteEvent::Unreadable));
        assert_eq!(app.content(), Content::Notice(ENGLISH.unreadable_remote));
    }

    #[test]
    fn labels_the_rows_in_the_chosen_language() {
        let mut app = App::new(Language::German);
        app.update(Message::Remote(RemoteEvent::Connected(touch())));
        assert_eq!(
            app.content(),
            Content::Rows(vec![("Modell", "Harmony Touch"), ("Firmware", "4.15.330")])
        );
    }
}
