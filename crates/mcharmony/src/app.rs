//! The window's state, its update function and its view.
//!
//! [`App::update`] and [`App::content`] hold the logic and run in tests without a screen.
//! [`App::view`] only lays out what [`App::content`] decided, through [`crate::layout`].

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::{Element, Event, Subscription, Task, Theme, event, window};
use mcharmony_config::{Configuration, ConfigurationFiles};

use crate::backup_file::{self, FileOutcome, OpenedBackup};
use crate::content::{self, Content, Selection, Sidebar, Status};
use crate::layout;
use crate::picture::{Picture, Pictures};
use crate::remote_read::{self, ReadOutcome};
use crate::texts::{Language, Texts};
use crate::theme;
use crate::watcher::{self, RemoteState};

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
    /// A row of the sidebar was clicked.
    Select(Selection),
    /// The button that opens a backup was pressed.
    OpenBackup,
    /// The open panel closed, with the backup it read or why it read none.
    BackupOpened(FileOutcome<OpenedBackup>),
    /// The button that saves a backup was pressed.
    SaveBackup,
    /// The save panel closed, with whether the backup was written.
    BackupSaved(FileOutcome<()>),
    /// The read of the remote's configuration ended.
    RemoteRead(ReadOutcome),
    /// The window was asked to close.
    CloseRequested,
}

/// Where a shown configuration came from.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    /// A backup file, by its name without its folder, which the header shows.
    Backup(String),
    /// The connected remote, read over USB.
    Remote,
}

/// A configuration the window shows, with the files it was parsed from.
#[derive(Debug)]
struct Loaded {
    /// The files as the Touch sent them, which a saved backup holds.
    files: ConfigurationFiles,
    /// The configuration parsed from [`Loaded::files`].
    configuration: Configuration,
    /// Where the files came from.
    source: Source,
}

/// The state of the window.
#[derive(Debug)]
pub struct App {
    /// The texts in the language the system asks for.
    texts: &'static Texts,
    /// The last state the watcher reported. Starts as [`RemoteState::Absent`].
    remote: RemoteState,
    /// The configuration shown, or `None` until a backup has been opened or a remote read.
    loaded: Option<Loaded>,
    /// The selected device or activity, or `None` while there is nothing to select.
    selection: Option<Selection>,
    /// Why the last opening or saving of a backup or the last read of the remote failed, or `None`
    /// after a success and at start.
    problem: Option<&'static str>,
    /// The cancel flag of the running read of the remote, or `None` while no read runs.
    reading: Option<Arc<AtomicBool>>,
    /// Whether the connected remote still has to be read. Set when the watcher reports an
    /// identified remote, once per connection, and cleared when its read starts or the remote goes
    /// away. Starts as `false`.
    read_due: bool,
    /// Whether the window was asked to close during a read, so that it closes once the read has
    /// cleared the developer flag. Starts as `false`.
    closing: bool,
    /// The image handles of every remote's picture, created once.
    pictures: Pictures,
    /// Device pixels per logical pixel of the window's screen. Starts as
    /// [`INITIAL_SCALE_FACTOR`] and follows [`Message::ScaleFactor`].
    scale_factor: f32,
}

impl App {
    /// Creates the window's state with the texts of `language`, no remote connected and no
    /// configuration.
    #[must_use]
    pub fn new(language: Language) -> Self {
        Self {
            texts: language.texts(),
            remote: RemoteState::default(),
            loaded: None,
            selection: None,
            problem: None,
            reading: None,
            read_due: false,
            closing: false,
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

    /// Applies `message` to the state and returns the work it starts: the open or save panel,
    /// the read of the remote, closing the window, or nothing.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Remote(state) => return self.follow_remote(state),
            Message::ScaleFactor(scale_factor) => self.scale_factor = scale_factor,
            Message::Select(selection) => self.selection = Some(selection),
            Message::OpenBackup => {
                return Task::perform(backup_file::open(self.texts), Message::BackupOpened);
            }
            Message::BackupOpened(outcome) => self.open_backup(outcome),
            Message::SaveBackup => {
                if let Some(loaded) = &self.loaded {
                    return Task::perform(
                        backup_file::save(self.texts, loaded.files.clone()),
                        Message::BackupSaved,
                    );
                }
            }
            Message::BackupSaved(outcome) => match outcome {
                FileOutcome::Cancelled => {}
                FileOutcome::Done(()) => self.problem = None,
                FileOutcome::Failed => self.problem = Some(self.texts.backup_save_failed),
            },
            Message::RemoteRead(outcome) => return self.finish_read(outcome),
            Message::CloseRequested => return self.close(),
        }
        Task::none()
    }

    /// Takes the remote's new `state` and reads the configuration of a remote that was just
    /// identified. A remote that stays identified is read once, until it goes away and comes back.
    fn follow_remote(&mut self, state: RemoteState) -> Task<Message> {
        let identified = |state: &RemoteState| matches!(state, RemoteState::Identified(_));
        self.read_due = identified(&state) && (self.read_due || !identified(&self.remote));
        self.remote = state;
        self.start_due_read()
    }

    /// Starts the read of the remote when one is due, no read runs and the window is not closing,
    /// and returns it as a task. Returns no task otherwise.
    fn start_due_read(&mut self) -> Task<Message> {
        if !self.read_due || self.reading.is_some() || self.closing {
            return Task::none();
        }
        self.read_due = false;
        let cancel = Arc::new(AtomicBool::new(false));
        self.reading = Some(Arc::clone(&cancel));
        Task::perform(remote_read::read(cancel), Message::RemoteRead)
    }

    /// Shows the configuration a finished read brought through [`App::load`], or reports why there
    /// is none. Then closes the window when it was asked to close during the read, or starts the
    /// read of a remote that was plugged in again meanwhile.
    fn finish_read(&mut self, outcome: ReadOutcome) -> Task<Message> {
        self.reading = None;
        match outcome {
            ReadOutcome::Read(files) => {
                if let Err(error) = self.load(files, Source::Remote) {
                    eprintln!("The remote's configuration could not be parsed: {error}");
                    self.problem = Some(self.texts.remote_read_failed);
                }
            }
            ReadOutcome::Cancelled => {}
            ReadOutcome::Failed => self.problem = Some(self.texts.remote_read_failed),
            ReadOutcome::FlagMaybeSet => self.problem = Some(self.texts.developer_flag_may_be_set),
        }
        if self.closing {
            return iced::exit();
        }
        self.start_due_read()
    }

    /// Closes the window at once while no read runs. During a read it cancels the read and keeps
    /// the window open until [`App::finish_read`] learns that the developer flag is cleared.
    fn close(&mut self) -> Task<Message> {
        match &self.reading {
            Some(cancel) => {
                cancel.store(true, Ordering::SeqCst);
                self.closing = true;
                Task::none()
            }
            None => iced::exit(),
        }
    }

    /// Shows the configuration of an opened backup through [`App::load`]. A backup whose
    /// configuration cannot be parsed leaves the shown configuration as it is and reports the
    /// failure.
    fn open_backup(&mut self, outcome: FileOutcome<OpenedBackup>) {
        let backup = match outcome {
            FileOutcome::Cancelled => return,
            FileOutcome::Failed => {
                self.problem = Some(self.texts.backup_open_failed);
                return;
            }
            FileOutcome::Done(backup) => backup,
        };
        if let Err(error) = self.load(backup.files, Source::Backup(backup.name)) {
            eprintln!("The backup's configuration could not be parsed: {error}");
            self.problem = Some(self.texts.backup_configuration_unreadable);
        }
    }

    /// Shows the configuration parsed from `files`, which came from `source`, selects its first
    /// entry and clears the report of an earlier failure. Every way a configuration reaches the
    /// window goes through here: an opened backup, and the read of the remote.
    ///
    /// # Errors
    ///
    /// Returns the parser's error when `files` cannot be parsed, and leaves the shown
    /// configuration, the selection and the report as they are.
    fn load(
        &mut self,
        files: ConfigurationFiles,
        source: Source,
    ) -> Result<(), mcharmony_config::Error> {
        let configuration = Configuration::parse(&files)?;
        self.selection = content::first_selection(&configuration);
        self.loaded = Some(Loaded {
            files,
            configuration,
            source,
        });
        self.problem = None;
        Ok(())
    }

    /// Decides what the window shows for the remote's state, the configuration and the
    /// selection.
    #[must_use]
    pub fn content(&self) -> Content<'_> {
        let texts = self.texts;
        let status = match &self.remote {
            RemoteState::Identified(_) if self.reading.is_some() => {
                Status::Notice(texts.reading_configuration)
            }
            RemoteState::Absent => Status::Notice(texts.no_remote),
            RemoteState::Unreadable => Status::Notice(texts.unreadable_remote),
            RemoteState::UsbUnavailable => Status::Notice(texts.usb_unavailable),
            RemoteState::Identified(info) => Status::Remote(vec![
                (texts.model_label, info.model.name()),
                (texts.firmware_label, &info.firmware),
            ]),
        };
        let picture = match (&self.remote, &self.loaded) {
            (RemoteState::Identified(info), _) => Some(Picture::of(info.model)),
            (_, Some(_)) => Some(Picture::HarmonyTouch),
            (_, None) => None,
        };
        let (sidebar, detail) = match &self.loaded {
            None => (Sidebar::Note(texts.no_configuration), None),
            Some(loaded) => (
                content::sidebar(texts, &loaded.configuration, self.selection),
                self.selection
                    .and_then(|selection| content::detail(texts, &loaded.configuration, selection)),
            ),
        };
        Content {
            can_save: self.loaded.is_some(),
            backup_name: self
                .loaded
                .as_ref()
                .and_then(|loaded| match &loaded.source {
                    Source::Backup(name) => Some(name.as_str()),
                    Source::Remote => None,
                }),
            problem: self.problem,
            picture,
            status,
            sidebar,
            detail,
        }
    }

    /// Returns the window's title.
    #[must_use]
    pub fn title(&self) -> String {
        self.texts.window_title.to_owned()
    }

    /// Returns the window's theme, [`theme::window_theme`] in every state.
    ///
    /// iced follows the system appearance only when the theme function returns no theme, so
    /// returning one here keeps the window and its title bar dark with the system set to light.
    /// It takes the state only because iced hands it to every theme function.
    #[must_use]
    pub fn theme(_state: &Self) -> Theme {
        theme::window_theme()
    }

    /// Lays out [`App::content`] with the texts of the top bar and the remote's pictures.
    #[must_use]
    pub fn view(&self) -> Element<'_, Message> {
        layout::window(
            self.content(),
            self.texts,
            &self.pictures,
            self.scale_factor,
        )
    }

    /// Listens to the watcher, to changes of the window's scale factor and to requests to close
    /// the window for as long as it is open, whatever the state. It takes the state only because
    /// iced hands it to every subscription function.
    ///
    /// The window closes only through [`Message::CloseRequested`], because `main` turns off
    /// iced's own closing, so that a read can clear the developer flag first.
    pub fn subscription(_state: &Self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(watcher::states).map(Message::Remote),
            event::listen_with(|event, _status, _window| rescaled(&event)),
            window::close_requests().map(|_window| Message::CloseRequested),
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
    use crate::content::{Detail, DetailRow, Section, SectionBody, SidebarRow};
    use crate::icons::Icon;
    use crate::texts::{ENGLISH, GERMAN};
    use iced::theme::{Base, Mode};
    use mcharmony_config::fixtures::{
        self, LISTEN_TO_MUSIC, LISTEN_TO_MUSIC_NAME, RECEIVER, RECEIVER_NAME, TV, TV_NAME,
        WATCH_TV, WATCH_TV_NAME,
    };
    use mcharmony_config::{BACKUP_FILE_EXTENSION, DEVICE_LIST, MAP_LIST};
    use mcharmony_protocol::fixtures::{TOUCH_FIRMWARE, touch};

    /// Name of the backup file the tests open, before its extension.
    const BACKUP_STEM: &str = "Example";

    /// Name of a backup file without a configuration, before its extension.
    const EMPTY_BACKUP_STEM: &str = "Empty";

    /// Returns the name of the backup file `stem` with the extension of every backup.
    fn backup_file_name(stem: &str) -> String {
        format!("{stem}.{BACKUP_FILE_EXTENSION}")
    }

    /// Applies `message` to `app` and drops the task it starts, which a test does not run.
    fn send(app: &mut App, message: Message) {
        drop(app.update(message));
    }

    /// An app in `language` with the configuration fixtures opened as a backup.
    fn with_backup(language: Language) -> App {
        let mut app = App::new(language);
        send(
            &mut app,
            Message::BackupOpened(FileOutcome::Done(OpenedBackup {
                name: backup_file_name(BACKUP_STEM),
                files: fixtures::files(),
            })),
        );
        app
    }

    /// Returns the rows of `section`, which must show rows rather than a note.
    fn rows<'a, Row>(section: &'a Section<'_, Row>) -> &'a [Row] {
        match &section.body {
            SectionBody::Rows(rows) => rows,
            SectionBody::Note(note) => panic!("the section shows the note {note:?}"),
        }
    }

    /// A detail row of only a name.
    fn name_row(name: &str) -> DetailRow {
        DetailRow {
            label: name.to_owned(),
            lines: Vec::new(),
        }
    }

    /// A detail row of a label and its lines.
    fn row(label: &str, lines: &[&str]) -> DetailRow {
        DetailRow {
            label: label.to_owned(),
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
        }
    }

    /// The window starts by saying that no remote is connected, with no picture, a note in the
    /// sidebar and nothing to save.
    #[test]
    fn says_that_no_remote_is_connected_at_start() {
        let app = App::new(Language::English);
        let content = app.content();
        assert_eq!(content.status, Status::Notice(ENGLISH.no_remote));
        assert_eq!(content.picture, None);
        assert_eq!(content.sidebar, Sidebar::Note(ENGLISH.no_configuration));
        assert!(!content.can_save);
    }

    /// An identified Touch is shown with its picture, and with its model and its firmware once
    /// its configuration has been read.
    #[test]
    fn shows_picture_model_and_firmware_of_a_plugged_remote() {
        let mut app = App::new(Language::English);
        send(&mut app, Message::Remote(RemoteState::Identified(touch())));
        send(&mut app, Message::RemoteRead(ReadOutcome::Failed));
        let content = app.content();
        assert_eq!(content.picture, Some(Picture::HarmonyTouch));
        assert_eq!(
            content.status,
            Status::Remote(vec![
                (ENGLISH.model_label, touch().model.name()),
                (ENGLISH.firmware_label, TOUCH_FIRMWARE),
            ])
        );
    }

    /// After unplugging, the window says again that no remote is connected.
    #[test]
    fn says_that_no_remote_is_connected_after_unplugging() {
        let mut app = App::new(Language::German);
        send(&mut app, Message::Remote(RemoteState::Identified(touch())));
        send(&mut app, Message::Remote(RemoteState::Absent));
        assert_eq!(app.content().status, Status::Notice(GERMAN.no_remote));
    }

    /// A remote that did not answer is reported as unreadable.
    #[test]
    fn says_that_a_remote_could_not_be_read() {
        let mut app = App::new(Language::English);
        send(&mut app, Message::Remote(RemoteState::Unreadable));
        assert_eq!(
            app.content().status,
            Status::Notice(ENGLISH.unreadable_remote)
        );
    }

    /// Without USB access the window says so instead of claiming that a remote is connected.
    #[test]
    fn says_that_usb_devices_cannot_be_accessed() {
        let mut app = App::new(Language::German);
        send(&mut app, Message::Remote(RemoteState::UsbUnavailable));
        assert_eq!(app.content().status, Status::Notice(GERMAN.usb_unavailable));
    }

    /// An opened backup lists its devices and activities in the sidebar, selects the first
    /// device, shows the Touch and can be saved again.
    #[test]
    fn lists_devices_and_activities_of_an_opened_backup() {
        let app = with_backup(Language::English);
        let content = app.content();
        assert_eq!(
            content.sidebar,
            Sidebar::Sections(vec![
                Section {
                    icon: Icon::Devices,
                    title: ENGLISH.devices_title,
                    body: SectionBody::Rows(vec![
                        SidebarRow {
                            name: RECEIVER_NAME,
                            selection: Selection::Device(RECEIVER),
                            is_selected: true,
                        },
                        SidebarRow {
                            name: TV_NAME,
                            selection: Selection::Device(TV),
                            is_selected: false,
                        },
                    ]),
                },
                Section {
                    icon: Icon::Play,
                    title: ENGLISH.activities_title,
                    body: SectionBody::Rows(vec![
                        SidebarRow {
                            name: WATCH_TV_NAME,
                            selection: Selection::Activity(WATCH_TV),
                            is_selected: false,
                        },
                        SidebarRow {
                            name: LISTEN_TO_MUSIC_NAME,
                            selection: Selection::Activity(LISTEN_TO_MUSIC),
                            is_selected: false,
                        },
                    ]),
                },
            ])
        );
        assert_eq!(content.picture, Some(Picture::HarmonyTouch));
        assert_eq!(
            content.backup_name,
            Some(backup_file_name(BACKUP_STEM).as_str())
        );
        assert!(content.can_save);
    }

    /// A device's detail names what it is, lists its commands, and what its own keys do.
    #[test]
    fn shows_the_commands_of_a_selected_device() {
        let mut app = with_backup(Language::English);
        send(&mut app, Message::Select(Selection::Device(TV)));
        assert_eq!(
            app.content().detail,
            Some(Detail {
                title: TV_NAME,
                sections: vec![
                    Section {
                        icon: Icon::Info,
                        title: ENGLISH.device_title,
                        body: SectionBody::Rows(vec![
                            row(ENGLISH.manufacturer_label, &["Example"]),
                            row(ENGLISH.model_label, &["TV-100"]),
                            row(ENGLISH.kind_label, &["Television"]),
                        ]),
                    },
                    Section {
                        icon: Icon::ListBullets,
                        title: ENGLISH.commands_title,
                        body: SectionBody::Rows(
                            ["PowerOn", "PowerOff", "InputHdmi1", "Guide", "ChannelUp"]
                                .map(name_row)
                                .into()
                        ),
                    },
                    Section {
                        icon: Icon::Keyboard,
                        title: ENGLISH.keys_title,
                        body: SectionBody::Rows(vec![row(
                            "ChannelUp",
                            &["Example TV · ChannelUp"]
                        )]),
                    },
                ],
            })
        );
    }

    /// A device without a name and a manufacturer is shown by the text for an unnamed device with
    /// the facts the configuration gives, and a touch screen button without a label by the text
    /// for a button with an image.
    #[test]
    fn shows_what_is_known_of_an_incomplete_device() {
        let mut app = App::new(Language::English);
        let without_names = fixtures::files_with(
            DEVICE_LIST,
            r#"{"DevicesWithFeatures":[{"Device":{"Id-":3000001,"Model":"TV-100"}}]}"#,
        );
        let incomplete: ConfigurationFiles = without_names
            .names()
            .map(|name| {
                let text = if name == MAP_LIST {
                    r#"{"ButtonMaps":[{"__type":"DeviceButtonMap","DeviceId-":3000001,"Buttons":[{"__type":"SoftRemoteButton","ImageId-":5,"MenuItem":{"IndexInMenu":0},"ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Guide"}}]}]}"#
                } else {
                    without_names.get(name).unwrap_or_default()
                };
                (name, text)
            })
            .collect();
        send(
            &mut app,
            Message::BackupOpened(FileOutcome::Done(OpenedBackup {
                name: backup_file_name(BACKUP_STEM),
                files: incomplete,
            })),
        );
        let content = app.content();
        let Sidebar::Sections(sections) = content.sidebar else {
            panic!("the sidebar shows sections");
        };
        let names: Vec<_> = rows(&sections[0]).iter().map(|row| row.name).collect();
        assert_eq!(names, [ENGLISH.unnamed_device]);
        assert_eq!(
            content.detail,
            Some(Detail {
                title: ENGLISH.unnamed_device,
                sections: vec![
                    Section {
                        icon: Icon::Info,
                        title: ENGLISH.device_title,
                        body: SectionBody::Rows(vec![row(ENGLISH.model_label, &["TV-100"])]),
                    },
                    Section {
                        icon: Icon::ListBullets,
                        title: ENGLISH.commands_title,
                        body: SectionBody::Note(ENGLISH.no_commands),
                    },
                    Section {
                        icon: Icon::HandTap,
                        title: ENGLISH.screen_title,
                        body: SectionBody::Rows(vec![row(
                            ENGLISH.image_button,
                            &["Unnamed device · Guide"]
                        )]),
                    },
                ],
            })
        );
    }

    /// An activity's detail lists its devices, and its keys, touch screen buttons in menu order,
    /// and gestures with every press.
    #[test]
    fn shows_the_devices_and_buttons_of_a_selected_activity() {
        let mut app = with_backup(Language::German);
        send(&mut app, Message::Select(Selection::Activity(WATCH_TV)));
        let detail = app.content().detail.expect("a detail");
        assert_eq!(detail.title, WATCH_TV_NAME);
        let titles: Vec<_> = detail
            .sections
            .iter()
            .map(|section| (section.icon, section.title))
            .collect();
        assert_eq!(
            titles,
            [
                (Icon::Devices, GERMAN.devices_title),
                (Icon::Keyboard, GERMAN.keys_title),
                (Icon::HandTap, GERMAN.screen_title),
                (Icon::HandSwipeRight, GERMAN.gestures_title)
            ]
        );
        assert_eq!(
            rows(&detail.sections[0]),
            [name_row(TV_NAME), name_row(RECEIVER_NAME)]
        );
        assert_eq!(
            rows(&detail.sections[1]),
            [
                row("VolumeUp", &["Example Receiver · VolumeUp"]),
                row(
                    "Mute",
                    &[
                        "Example Receiver · Mute",
                        "Langer Druck: Example Receiver · VolumeDown"
                    ]
                ),
            ]
        );
        assert_eq!(
            rows(&detail.sections[2]),
            [
                row("Guide", &["Example TV · Guide"]),
                row("Channel +", &["Example TV · ChannelUp"]),
                row("Numbers", &["Fernbedienung: Numpad"]),
            ]
        );
        assert_eq!(
            rows(&detail.sections[3]),
            [row(
                "SwipeUp",
                &[
                    "Example TV · ChannelUp",
                    "Doppelter Druck: Example TV · Guide"
                ]
            )]
        );
    }

    /// A row that is clicked becomes the selection, and only that row is marked.
    #[test]
    fn marks_the_clicked_row() {
        let mut app = with_backup(Language::English);
        send(
            &mut app,
            Message::Select(Selection::Activity(LISTEN_TO_MUSIC)),
        );
        let Sidebar::Sections(sections) = app.content().sidebar else {
            panic!("the sidebar shows sections");
        };
        let selected: Vec<_> = sections
            .iter()
            .flat_map(|section| rows(section))
            .filter(|row| row.is_selected)
            .map(|row| row.name)
            .collect();
        assert_eq!(selected, [LISTEN_TO_MUSIC_NAME]);
    }

    /// A file that cannot be opened, and a backup whose configuration cannot be read, are
    /// reported each with its own text and leave the shown configuration as it is.
    #[test]
    fn reports_a_backup_that_cannot_be_opened() {
        let mut app = with_backup(Language::English);
        send(&mut app, Message::BackupOpened(FileOutcome::Failed));
        assert_eq!(app.content().problem, Some(ENGLISH.backup_open_failed));
        send(
            &mut app,
            Message::BackupOpened(FileOutcome::Done(OpenedBackup {
                name: backup_file_name(EMPTY_BACKUP_STEM),
                files: ConfigurationFiles::default(),
            })),
        );
        let content = app.content();
        assert_eq!(
            content.problem,
            Some(ENGLISH.backup_configuration_unreadable)
        );
        assert_eq!(
            content.backup_name,
            Some(backup_file_name(BACKUP_STEM).as_str())
        );
    }

    /// The cancel flag of the running read of `app`.
    fn cancel_flag(app: &App) -> Arc<AtomicBool> {
        Arc::clone(app.reading.as_ref().expect("a read runs"))
    }

    /// A remote that is identified, at start or when plugged in, is read once: the status says so
    /// while the read runs, and the files it brings are shown. It is read again only after it was
    /// unplugged and plugged in again.
    #[test]
    fn reads_the_configuration_once_per_connection() {
        let mut app = App::new(Language::German);
        assert_eq!(
            app.update(Message::Remote(RemoteState::Identified(touch())))
                .units(),
            1
        );
        assert_eq!(
            app.content().status,
            Status::Notice(GERMAN.reading_configuration)
        );
        assert_eq!(
            app.update(Message::RemoteRead(ReadOutcome::Read(fixtures::files())))
                .units(),
            0
        );
        let content = app.content();
        assert_eq!(
            content.detail.map(|detail| detail.title),
            Some(RECEIVER_NAME)
        );
        assert_eq!(content.backup_name, None);
        assert_eq!(
            app.update(Message::Remote(RemoteState::Identified(touch())))
                .units(),
            0
        );
        send(&mut app, Message::Remote(RemoteState::Absent));
        assert_eq!(
            app.update(Message::Remote(RemoteState::Identified(touch())))
                .units(),
            1
        );
    }

    /// A remote that is connected but could not be identified is not read.
    #[test]
    fn does_not_read_an_unreadable_remote() {
        let mut app = App::new(Language::English);
        assert_eq!(
            app.update(Message::Remote(RemoteState::Unreadable)).units(),
            0
        );
        assert!(app.reading.is_none());
    }

    /// The configuration read from the remote replaces an opened backup.
    #[test]
    fn replaces_an_opened_backup_with_the_remote_configuration() {
        let mut app = with_backup(Language::English);
        send(&mut app, Message::Remote(RemoteState::Identified(touch())));
        send(
            &mut app,
            Message::RemoteRead(ReadOutcome::Read(fixtures::files())),
        );
        let content = app.content();
        assert_eq!(content.backup_name, None);
        assert!(content.can_save);
        assert_eq!(app.loaded.map(|loaded| loaded.source), Some(Source::Remote));
    }

    /// A failed read, files that cannot be parsed and a flag that may still be set are reported
    /// each with its own text, and leave the shown configuration as it is.
    #[test]
    fn reports_a_failed_read() {
        let mut app = with_backup(Language::English);
        for (outcome, problem) in [
            (ReadOutcome::Failed, ENGLISH.remote_read_failed),
            (
                ReadOutcome::Read(ConfigurationFiles::default()),
                ENGLISH.remote_read_failed,
            ),
            (ReadOutcome::FlagMaybeSet, ENGLISH.developer_flag_may_be_set),
        ] {
            send(&mut app, Message::Remote(RemoteState::Absent));
            send(&mut app, Message::Remote(RemoteState::Identified(touch())));
            send(&mut app, Message::RemoteRead(outcome));
            let content = app.content();
            assert_eq!(content.problem, Some(problem));
            assert_eq!(
                content.backup_name,
                Some(backup_file_name(BACKUP_STEM).as_str())
            );
            assert_eq!(
                content.status,
                Status::Remote(vec![
                    (ENGLISH.model_label, touch().model.name()),
                    (ENGLISH.firmware_label, TOUCH_FIRMWARE),
                ])
            );
        }
    }

    /// A remote plugged in again while the read of its last connection still runs is read once
    /// that read has ended.
    #[test]
    fn reads_a_remote_plugged_in_again_during_a_read() {
        let mut app = App::new(Language::English);
        send(&mut app, Message::Remote(RemoteState::Identified(touch())));
        send(&mut app, Message::Remote(RemoteState::Absent));
        assert_eq!(
            app.update(Message::Remote(RemoteState::Identified(touch())))
                .units(),
            0
        );
        assert_eq!(
            app.update(Message::RemoteRead(ReadOutcome::Failed)).units(),
            1
        );
        assert!(app.reading.is_some());
    }

    /// Without a read the window closes at once. During a read a request to close cancels the
    /// read, keeps the window open and starts no other read, and the window closes once the read
    /// has ended.
    #[test]
    fn keeps_the_window_open_until_a_read_has_ended() {
        let mut app = App::new(Language::English);
        assert_eq!(app.update(Message::CloseRequested).units(), 1);
        send(&mut app, Message::Remote(RemoteState::Identified(touch())));
        let cancel = cancel_flag(&app);
        assert_eq!(app.update(Message::CloseRequested).units(), 0);
        assert!(cancel.load(Ordering::SeqCst));
        send(&mut app, Message::Remote(RemoteState::Absent));
        send(&mut app, Message::Remote(RemoteState::Identified(touch())));
        assert!(Arc::ptr_eq(&cancel, &cancel_flag(&app)));
        assert_eq!(
            app.update(Message::RemoteRead(ReadOutcome::Cancelled))
                .units(),
            1
        );
        assert!(app.reading.is_none());
    }

    /// A failed save is reported, a cancelled one changes nothing, and a successful one clears
    /// the report.
    #[test]
    fn reports_a_backup_that_cannot_be_saved() {
        let mut app = with_backup(Language::German);
        send(&mut app, Message::BackupSaved(FileOutcome::Failed));
        assert_eq!(app.content().problem, Some(GERMAN.backup_save_failed));
        send(&mut app, Message::BackupSaved(FileOutcome::Cancelled));
        assert_eq!(app.content().problem, Some(GERMAN.backup_save_failed));
        send(&mut app, Message::BackupSaved(FileOutcome::Done(())));
        assert_eq!(app.content().problem, None);
    }

    /// The scale factor starts at its initial value and follows every report of the window.
    #[test]
    fn follows_the_scale_factor_of_the_window() {
        let mut app = App::new(Language::English);
        assert!((app.scale_factor - INITIAL_SCALE_FACTOR).abs() < f32::EPSILON);
        send(&mut app, Message::ScaleFactor(2.0));
        assert!((app.scale_factor - 2.0).abs() < f32::EPSILON);
    }

    /// The window is dark in every state, because McHarmony has no light theme.
    #[test]
    fn uses_a_dark_theme_in_every_state() {
        let mut app = App::new(Language::English);
        assert_eq!(App::theme(&app).mode(), Mode::Dark);
        send(&mut app, Message::Remote(RemoteState::Identified(touch())));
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
