//! The window's state, its update function and its view.
//!
//! [`App::update`] and [`App::content`] hold the logic and run in tests without a screen.
//! [`App::view`] only lays out what [`App::content`] decided.

use iced::widget::{Space, column, container, image, responsive, row, stack, text};
use iced::{Color, Element, Event, Fill, Padding, Subscription, Task, Theme, event, window};

use crate::picture::{Picture, Pictures};
use crate::texts::{Language, Texts};
use crate::watcher::{self, RemoteState};

/// Font size of a notice and of the rows that describe the remote.
const TEXT_SIZE: f32 = 18.0;

/// Space in logical pixels between a label and its value, and between two rows.
const SPACING: f32 = 12.0;

/// Space in logical pixels between the window's edge and its content, and between the picture of
/// the remote and the rows beside it.
const PADDING: f32 = 24.0;

/// The window's only theme. McHarmony has no light theme, so the window is dark whatever the
/// system appearance is. [`App::theme`] hands it to iced.
const THEME: Theme = Theme::Dark;

/// Color the window draws behind the transparent display area of a remote's picture. It shows a
/// screen that is switched off, which is black and sits darker than the background of [`THEME`].
const SCREEN_OFF_COLOR: Color = Color::BLACK;

/// Device pixels per logical pixel until the window reports its own. 1 picks the smallest render
/// that suits the window, and the first report replaces it before the picture matters.
const INITIAL_SCALE_FACTOR: f32 = 1.0;

/// The messages the window reacts to.
#[derive(Clone, Debug)]
pub enum Message {
    /// The watcher saw the remote's state change.
    Remote(RemoteState),
    /// The window's screen has this many device pixels per logical pixel, either at start or
    /// after the window moved to another screen.
    ScaleFactor(f32),
}

/// What the window shows, decided without drawing it.
#[derive(Debug, PartialEq, Eq)]
pub enum Content<'a> {
    /// A single sentence, such as that no remote is connected.
    Notice(&'a str),
    /// The connected remote: its picture and rows of a label and a value that describe it.
    Remote {
        /// The picture of the remote's model.
        picture: Picture,
        /// The rows beside the picture.
        rows: Vec<(&'a str, &'a str)>,
    },
}

/// The state of the window.
#[derive(Debug)]
pub struct App {
    /// The texts in the language the system asks for.
    texts: &'static Texts,
    /// The last state the watcher reported. Starts as [`RemoteState::Absent`].
    remote: RemoteState,
    /// The image handles of every remote's picture, created once.
    pictures: Pictures,
    /// Device pixels per logical pixel of the window's screen. Starts as
    /// [`INITIAL_SCALE_FACTOR`] and follows [`Message::ScaleFactor`].
    scale_factor: f32,
}

impl App {
    /// Creates the window's state with the texts of `language` and no remote connected.
    #[must_use]
    pub fn new(language: Language) -> Self {
        Self {
            texts: language.texts(),
            remote: RemoteState::default(),
            pictures: Pictures::new(),
            scale_factor: INITIAL_SCALE_FACTOR,
        }
    }

    /// Creates the window's state like [`App::new`] and asks the window for its scale factor,
    /// which arrives as [`Message::ScaleFactor`].
    pub fn boot(language: Language) -> (Self, Task<Message>) {
        let ask = window::oldest()
            .and_then(window::scale_factor)
            .map(Message::ScaleFactor);
        (Self::new(language), ask)
    }

    /// Applies `message` to the state.
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Remote(state) => self.remote = state,
            Message::ScaleFactor(scale_factor) => self.scale_factor = scale_factor,
        }
    }

    /// Decides what the window shows for the remote's state.
    #[must_use]
    pub fn content(&self) -> Content<'_> {
        match &self.remote {
            RemoteState::Absent => Content::Notice(self.texts.no_remote),
            RemoteState::Unreadable => Content::Notice(self.texts.unreadable_remote),
            RemoteState::UsbUnavailable => Content::Notice(self.texts.usb_unavailable),
            RemoteState::Identified(info) => Content::Remote {
                picture: Picture::of(info.model),
                rows: vec![
                    (self.texts.model_label, info.model.name()),
                    (self.texts.firmware_label, &info.firmware),
                ],
            },
        }
    }

    /// Returns the window's title.
    #[must_use]
    pub fn title(&self) -> String {
        self.texts.window_title.to_owned()
    }

    /// Returns the window's theme, which is [`THEME`] in every state.
    ///
    /// iced follows the system appearance only when the theme function returns no theme, so
    /// returning one here keeps the window and its title bar dark with the system set to light.
    /// It takes the state only because iced hands it to every theme function.
    #[must_use]
    pub fn theme(_state: &Self) -> Theme {
        THEME
    }

    /// Lays out [`App::content`]. A notice sits in the middle of the window. A connected remote's
    /// picture sits at the window's left edge and fills its height, scaling with the window, with
    /// the screen drawn behind its display area. The rows sit beside it.
    #[must_use]
    pub fn view(&self) -> Element<'_, Message> {
        match self.content() {
            Content::Notice(notice) => container(text(notice).size(TEXT_SIZE)).center(Fill).into(),
            Content::Remote { picture, rows } => {
                let picture = responsive(move |slot| {
                    let placement = picture.placement(slot);
                    let screen = container(
                        Space::new()
                            .width(placement.display.width)
                            .height(placement.display.height),
                    )
                    .style(|_theme: &Theme| {
                        container::Style::default().background(SCREEN_OFF_COLOR)
                    });
                    let screen = container(screen).padding(Padding {
                        top: placement.display.y,
                        left: placement.display.x,
                        ..Padding::ZERO
                    });
                    let remote = image(self.pictures.handle(picture, slot, self.scale_factor))
                        .width(placement.size.width)
                        .height(placement.size.height);
                    container(
                        stack![screen, remote]
                            .width(placement.size.width)
                            .height(placement.size.height),
                    )
                    .center_y(Fill)
                    .into()
                });
                let rows = column(rows.into_iter().map(|(label, value)| {
                    row![text(label).size(TEXT_SIZE), text(value).size(TEXT_SIZE)]
                        .spacing(SPACING)
                        .into()
                }))
                .spacing(SPACING);
                row![picture, container(rows).center_y(Fill)]
                    .spacing(PADDING)
                    .padding(PADDING)
                    .into()
            }
        }
    }

    /// Listens to the watcher and to changes of the window's scale factor for as long as the
    /// window is open, whatever the state. It takes the state only because iced hands it to every
    /// subscription function.
    pub fn subscription(_state: &Self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(watcher::states).map(Message::Remote),
            event::listen_with(|event, _status, _window| rescaled(&event)),
        ])
    }
}

/// Turns a window's change of scale factor into [`Message::ScaleFactor`] and drops every other
/// event.
fn rescaled(event: &Event) -> Option<Message> {
    match event {
        Event::Window(window::Event::Rescaled(scale_factor)) => {
            Some(Message::ScaleFactor(*scale_factor))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::{ENGLISH, GERMAN};
    use iced::theme::{Base, Mode};
    use mcharmony_protocol::fixtures::{TOUCH_FIRMWARE, touch};

    /// The window starts by saying that no remote is connected.
    #[test]
    fn says_that_no_remote_is_connected_at_start() {
        let app = App::new(Language::English);
        assert_eq!(app.content(), Content::Notice(ENGLISH.no_remote));
    }

    /// An identified Touch is shown with its picture, its model and its firmware.
    #[test]
    fn shows_picture_model_and_firmware_of_a_plugged_remote() {
        let mut app = App::new(Language::English);
        app.update(Message::Remote(RemoteState::Identified(touch())));
        assert_eq!(
            app.content(),
            Content::Remote {
                picture: Picture::HarmonyTouch,
                rows: vec![
                    (ENGLISH.model_label, touch().model.name()),
                    (ENGLISH.firmware_label, TOUCH_FIRMWARE),
                ],
            }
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
            Content::Remote {
                picture: Picture::HarmonyTouch,
                rows: vec![
                    (GERMAN.model_label, touch().model.name()),
                    (GERMAN.firmware_label, TOUCH_FIRMWARE),
                ],
            }
        );
    }

    /// The scale factor starts at its initial value and follows every report of the window.
    #[test]
    fn follows_the_scale_factor_of_the_window() {
        let mut app = App::new(Language::English);
        assert!((app.scale_factor - INITIAL_SCALE_FACTOR).abs() < f32::EPSILON);
        app.update(Message::ScaleFactor(2.0));
        assert!((app.scale_factor - 2.0).abs() < f32::EPSILON);
    }

    /// The window is dark in every state, because McHarmony has no light theme.
    #[test]
    fn uses_a_dark_theme_in_every_state() {
        let mut app = App::new(Language::English);
        assert_eq!(App::theme(&app).mode(), Mode::Dark);
        app.update(Message::Remote(RemoteState::Identified(touch())));
        assert_eq!(App::theme(&app).mode(), Mode::Dark);
    }

    /// Only a change of the scale factor becomes a message.
    #[test]
    fn turns_only_a_rescale_into_a_message() {
        assert!(matches!(
            rescaled(&Event::Window(window::Event::Rescaled(2.0))),
            Some(Message::ScaleFactor(scale)) if (scale - 2.0).abs() < f32::EPSILON
        ));
        assert!(rescaled(&Event::Window(window::Event::Focused)).is_none());
    }
}
