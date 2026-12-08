//! The window's state, its update function and its view.
//!
//! [`App::update`] and [`App::content`] hold the logic and run in tests without a screen.
//! [`App::view`] only lays out what [`App::content`] decided, through [`crate::layout`].

use std::mem;

use iced::widget::operation;
use iced::{Element, Event, Subscription, Task, Theme, event, keyboard, window};
use mcharmony_config::{Configuration, ConfigurationFiles, Edit, MapOwner, Press};

use crate::backup_file::{self, FileOutcome, OpenedBackup};
use crate::content::{self, Content, Selection, Sidebar, Status};
use crate::editing::{self, Editing, SentCommand};
use crate::folding::{CollapsedSections, SectionKind};
use crate::keys::TouchKey;
use crate::layout;
use crate::picture::{Picture, Pictures};
use crate::remote_read::{self, CancelHandle, ReadOutcome};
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
    /// The title of a detail section of this kind was clicked.
    ToggleSection(SectionKind),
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
    /// The pencil beside the detail's title was clicked, to give the selection a new name.
    StartRename,
    /// The text in the field of the new name changed to this.
    NameChanged(String),
    /// Return was pressed in the field of the new name, or its check mark clicked.
    KeepName,
    /// Esc was pressed, or the cross of the name field or of the editor of a key clicked.
    CancelEditing,
    /// A key of the picture was clicked.
    KeyClicked(TouchKey),
    /// This press of the key in the editor was chosen to send this command, or nothing.
    Assign(Press, Option<SentCommand>),
}

/// Where a shown configuration came from.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    /// A backup file, by its name without its folder, which the header shows.
    Backup(String),
    /// The connected remote, read over USB.
    Remote,
}

/// What happens once the running read of the remote has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterRead {
    /// Nothing more. Every read starts with this.
    Nothing,
    /// The remote is read again, because it was unplugged and plugged in again during the read.
    ReadAgain,
    /// The window closes, because it was asked to close during the read. It stays open when the
    /// read reports that the developer flag may still be set, so that the warning can be read.
    Close,
}

/// The read of the connected remote's configuration.
#[derive(Debug)]
enum ReadState {
    /// No read runs. The state at start.
    Idle,
    /// A read runs.
    Running {
        /// Cancels the read.
        cancel: CancelHandle,
        /// Whether the configuration the read brings is shown. `true` when the read starts, and
        /// `false` once a backup was opened during the read, because the backup wins.
        show_result: bool,
        /// What happens once the read has ended.
        then: AfterRead,
    },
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
    /// Whether the files hold changes that no saved backup holds. `false` when the files are
    /// loaded, `true` after every edit, and `false` again after a backup has been saved.
    unsaved: bool,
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
    /// The kinds of detail section that are collapsed. Starts with none and follows
    /// [`Message::ToggleSection`].
    collapsed: CollapsedSections,
    /// Why the last opening or saving of a backup or the last read of the remote failed, or `None`
    /// after a success and at start.
    problem: Option<&'static str>,
    /// The read of the remote. Starts as [`ReadState::Idle`].
    read: ReadState,
    /// The image handles of every remote's picture, created once.
    pictures: Pictures,
    /// Device pixels per logical pixel of the window's screen. Starts as
    /// [`INITIAL_SCALE_FACTOR`] and follows [`Message::ScaleFactor`].
    scale_factor: f32,
    /// What the window edits. Starts as [`Editing::Nothing`].
    editing: Editing,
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
            collapsed: CollapsedSections::default(),
            problem: None,
            read: ReadState::Idle,
            pictures: Pictures::new(),
            scale_factor: INITIAL_SCALE_FACTOR,
            editing: Editing::Nothing,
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
            Message::Select(selection) => {
                self.selection = Some(selection);
                self.editing = Editing::Nothing;
            }
            Message::ToggleSection(kind) => self.collapsed.toggle(kind),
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
                FileOutcome::Done(()) => {
                    self.problem = None;
                    if let Some(loaded) = &mut self.loaded {
                        loaded.unsaved = false;
                    }
                }
                FileOutcome::Failed => self.problem = Some(self.texts.backup_save_failed),
            },
            Message::RemoteRead(outcome) => return self.finish_read(outcome),
            Message::CloseRequested => return self.close(),
            Message::StartRename => return self.start_rename(),
            Message::NameChanged(text) => self.editing.change_name(text),
            Message::KeepName => {
                if let Some(edit) = self
                    .selection
                    .and_then(|selection| self.editing.keep_name(selection))
                {
                    self.apply(&edit);
                }
            }
            Message::CancelEditing => self.editing = Editing::Nothing,
            Message::KeyClicked(key) => self.open_key(key),
            Message::Assign(press, command) => {
                if let Some(edit) = self
                    .editable_map()
                    .and_then(|map| self.editing.assignment(map, press, command))
                {
                    self.apply(&edit);
                }
            }
        }
        Task::none()
    }

    /// Turns the detail's title into the field of a new name, holding the selection's name, and
    /// returns the task that focuses the field with its text selected.
    fn start_rename(&mut self) -> Task<Message> {
        let Some(name) = self.selection_name().map(str::to_owned) else {
            return Task::none();
        };
        self.editing.start_rename(name);
        operation::focus(layout::NAME_FIELD).chain(operation::select_all(layout::NAME_FIELD))
    }

    /// Opens the editor of the presses of `key` of the shown picture, when the selection has a
    /// button map and the picture names the key.
    fn open_key(&mut self, key: TouchKey) {
        let name = self.picture().and_then(|picture| picture.key_name(key));
        if let (Some(name), Some(_)) = (name, self.editable_map()) {
            self.editing.open_key(key, name);
        }
    }

    /// Returns the name the configuration gives the selection, empty when it gives none, or `None`
    /// when nothing is selected or the configuration does not hold the selection.
    fn selection_name(&self) -> Option<&str> {
        let configuration = &self.loaded.as_ref()?.configuration;
        let name = match self.selection? {
            Selection::Device(id) => &configuration.device(id)?.name,
            Selection::Activity(id) => &configuration.activity(id)?.name,
        };
        Some(name.as_deref().unwrap_or_default())
    }

    /// Returns the button map of the selection when the configuration holds it, which a click
    /// on a key edits, or `None`.
    fn editable_map(&self) -> Option<MapOwner> {
        editing::editable_map(&self.loaded.as_ref()?.configuration, self.selection?)
    }

    /// Returns the picture in the middle of the window: the connected remote's, else the Touch's
    /// while a configuration is shown, else none.
    fn picture(&self) -> Option<Picture> {
        match (&self.remote, &self.loaded) {
            (RemoteState::Identified(info), _) => Some(Picture::of(info.model)),
            (_, Some(_)) => Some(Picture::HarmonyTouch),
            (_, None) => None,
        }
    }

    /// Applies `edit` to the shown files, parses them again and marks them as not saved. An edit
    /// that fails leaves everything as it is, writes the error to standard error and reports
    /// [`Texts::edit_failed`].
    fn apply(&mut self, edit: &Edit) {
        let Some(loaded) = &mut self.loaded else {
            return;
        };
        let edited = loaded.files.apply(edit).and_then(|files| {
            let configuration = Configuration::parse(&files)?;
            Ok((files, configuration))
        });
        match edited {
            Ok((files, configuration)) => {
                loaded.files = files;
                loaded.configuration = configuration;
                loaded.unsaved = true;
                self.problem = None;
            }
            Err(error) => {
                eprintln!("An edit could not be applied: {error}");
                self.problem = Some(self.texts.edit_failed);
            }
        }
    }

    /// Takes the remote's new `state` and reads the configuration of a remote that was just
    /// plugged in, or was connected at start. A remote that stays identified is read once, until it
    /// goes away and comes back. A remote plugged in again during a read is read once that read
    /// has ended, unless the window is closing.
    fn follow_remote(&mut self, state: RemoteState) -> Task<Message> {
        let plugged_in = state.is_identified() && !self.remote.is_identified();
        let present = state.is_identified();
        self.remote = state;
        match &mut self.read {
            ReadState::Idle if plugged_in => self.start_read(),
            ReadState::Running { then, .. } if *then != AfterRead::Close => {
                if plugged_in {
                    *then = AfterRead::ReadAgain;
                } else if !present {
                    *then = AfterRead::Nothing;
                }
                Task::none()
            }
            ReadState::Idle | ReadState::Running { .. } => Task::none(),
        }
    }

    /// Starts a read of the remote and returns it as a task.
    fn start_read(&mut self) -> Task<Message> {
        let (cancel, read) = remote_read::read();
        self.read = ReadState::Running {
            cancel,
            show_result: true,
            then: AfterRead::Nothing,
        };
        Task::perform(read, Message::RemoteRead)
    }

    /// Shows the configuration a finished read brought, unless a backup was opened during the
    /// read, or reports why there is none. Then does what [`AfterRead`] asks for: closing the
    /// window, unless the developer flag may still be set, or reading the remote again.
    fn finish_read(&mut self, outcome: ReadOutcome) -> Task<Message> {
        let ReadState::Running {
            show_result, then, ..
        } = mem::replace(&mut self.read, ReadState::Idle)
        else {
            return Task::none();
        };
        let flag_maybe_set = outcome == ReadOutcome::FlagMaybeSet;
        match outcome {
            ReadOutcome::Read(files) if show_result => {
                self.load_or_report(files, Source::Remote, self.texts.remote_read_failed);
            }
            ReadOutcome::Read(_) | ReadOutcome::Cancelled => {}
            ReadOutcome::Failed => self.problem = Some(self.texts.remote_read_failed),
            ReadOutcome::FlagMaybeSet => self.problem = Some(self.texts.developer_flag_may_be_set),
        }
        match then {
            AfterRead::Close if !flag_maybe_set => iced::exit(),
            AfterRead::ReadAgain => self.start_read(),
            AfterRead::Close | AfterRead::Nothing => Task::none(),
        }
    }

    /// Closes the window at once while no read runs. During a read it cancels the read and keeps
    /// the window open until [`App::finish_read`] learns that the developer flag is cleared.
    fn close(&mut self) -> Task<Message> {
        match &mut self.read {
            ReadState::Running { cancel, then, .. } => {
                cancel.cancel();
                *then = AfterRead::Close;
                Task::none()
            }
            ReadState::Idle => iced::exit(),
        }
    }

    /// Shows the configuration of an opened backup through [`App::load`]. A backup whose
    /// configuration cannot be parsed leaves the shown configuration as it is and reports the
    /// failure. A backup that opens while a read runs wins over the read's configuration.
    fn open_backup(&mut self, outcome: FileOutcome<OpenedBackup>) {
        let backup = match outcome {
            FileOutcome::Cancelled => return,
            FileOutcome::Failed => {
                self.problem = Some(self.texts.backup_open_failed);
                return;
            }
            FileOutcome::Done(backup) => backup,
        };
        let shown = self.load_or_report(
            backup.files,
            Source::Backup(backup.name),
            self.texts.backup_configuration_unreadable,
        );
        if let (true, ReadState::Running { show_result, .. }) = (shown, &mut self.read) {
            *show_result = false;
        }
    }

    /// Shows the configuration parsed from `files`, which came from `source`, through
    /// [`App::load`], and returns whether it is shown. When `files` cannot be parsed, it writes the
    /// error to standard error and reports `problem`.
    fn load_or_report(
        &mut self,
        files: ConfigurationFiles,
        source: Source,
        problem: &'static str,
    ) -> bool {
        match self.load(files, source) {
            Ok(()) => true,
            Err(error) => {
                eprintln!("A configuration could not be parsed: {error}");
                self.problem = Some(problem);
                false
            }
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
            unsaved: false,
        });
        self.editing = Editing::Nothing;
        self.problem = None;
        Ok(())
    }

    /// Decides what the window shows for the remote's state, the configuration and the
    /// selection.
    #[must_use]
    pub fn content(&self) -> Content<'_> {
        let texts = self.texts;
        let status = match &self.remote {
            RemoteState::Identified(_) if matches!(self.read, ReadState::Running { .. }) => {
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
        let picture = self.picture();
        let key_editor = match (self.editing.edited_key(), &self.loaded, self.selection) {
            (Some(edited), Some(loaded), Some(selection)) => {
                content::key_editor(texts, &loaded.configuration, selection, edited)
            }
            _ => None,
        };
        let (sidebar, detail, marked_keys) = match &self.loaded {
            None => (Sidebar::Note(texts.no_configuration), None, Vec::new()),
            Some(loaded) => (
                content::sidebar(texts, &loaded.configuration, self.selection),
                self.selection.and_then(|selection| {
                    content::detail(texts, &loaded.configuration, selection, &self.collapsed)
                }),
                self.selection
                    .map(|selection| content::marked_keys(&loaded.configuration, selection))
                    .unwrap_or_default(),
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
            marked_keys,
            status,
            sidebar,
            detail,
            unsaved: self.loaded.as_ref().is_some_and(|loaded| loaded.unsaved),
            name_draft: self.editing.name_draft(),
            editable_keys: self.editable_map().is_some(),
            key_editor,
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
            event::listen_with(|event, _status, _window| window_message(&event)),
            window::close_requests().map(|_window| Message::CloseRequested),
        ])
    }
}

/// Turns a window's change of scale factor into [`Message::ScaleFactor`] and the Esc key into
/// [`Message::CancelEditing`], and drops every other event. Esc counts even when a text field
/// took it, because the field of a new name takes it to lose its focus.
fn window_message(event: &Event) -> Option<Message> {
    match event {
        Event::Window(window::Event::Rescaled(scale_factor)) => {
            Some(Message::ScaleFactor(*scale_factor))
        }
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            ..
        }) => Some(Message::CancelEditing),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{
        Choice, Detail, DetailRow, Disclosure, KeyEditor, NameDraft, PressChoice, Section,
        SectionBody, SidebarRow,
    };
    use crate::editing::EditedKey;
    use crate::icons::Icon;
    use crate::keys::TouchKey;
    use crate::texts::{ENGLISH, GERMAN};
    use iced::keyboard;
    use iced::theme::{Base, Mode};
    use mcharmony_config::fixtures::{
        self, LISTEN_TO_MUSIC, LISTEN_TO_MUSIC_NAME, RECEIVER, RECEIVER_NAME, TV, TV_NAME,
        WATCH_TV, WATCH_TV_NAME,
    };
    use mcharmony_config::{BACKUP_FILE_EXTENSION, DEVICE_LIST, MAP_LIST};
    use mcharmony_config::{DeviceId, KeyName, Press};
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
            SectionBody::Collapsed => panic!("the section is collapsed"),
        }
    }

    /// The disclosure of an open detail section of `kind`, whose caret points down.
    fn open(kind: SectionKind) -> Disclosure {
        Disclosure {
            kind,
            caret: Icon::CaretDown,
        }
    }

    /// The disclosure of a collapsed detail section of `kind`, whose caret points right.
    fn collapsed(kind: SectionKind) -> Disclosure {
        Disclosure {
            kind,
            caret: Icon::CaretRight,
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
                    disclosure: None,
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
                    disclosure: None,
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
                        disclosure: Some(open(SectionKind::Device)),
                    },
                    Section {
                        icon: Icon::ListBullets,
                        title: ENGLISH.commands_title,
                        body: SectionBody::Rows(
                            ["PowerOn", "PowerOff", "InputHdmi1", "Guide", "ChannelUp"]
                                .map(name_row)
                                .into()
                        ),
                        disclosure: Some(open(SectionKind::Commands)),
                    },
                    Section {
                        icon: Icon::Keyboard,
                        title: ENGLISH.keys_title,
                        body: SectionBody::Rows(vec![row(
                            "ChannelUp",
                            &["Example TV · ChannelUp"]
                        )]),
                        disclosure: Some(open(SectionKind::Keys)),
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
                        disclosure: Some(open(SectionKind::Device)),
                    },
                    Section {
                        icon: Icon::ListBullets,
                        title: ENGLISH.commands_title,
                        body: SectionBody::Note(ENGLISH.no_commands),
                        disclosure: Some(open(SectionKind::Commands)),
                    },
                    Section {
                        icon: Icon::HandTap,
                        title: ENGLISH.screen_title,
                        body: SectionBody::Rows(vec![row(
                            ENGLISH.image_button,
                            &["Unnamed device · Guide"]
                        )]),
                        disclosure: Some(open(SectionKind::Screen)),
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
                    "VolumeMute",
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

    /// Returns the disclosure of each section of `app`'s detail, top to bottom.
    fn disclosures(app: &App) -> Vec<Option<Disclosure>> {
        let detail = app.content().detail.expect("a detail");
        detail
            .sections
            .iter()
            .map(|section| section.disclosure)
            .collect()
    }

    /// A collapsed detail section shows no body and a caret pointing right, while an open one
    /// keeps its rows and its caret pointing down.
    #[test]
    fn shows_a_collapsed_section_as_its_title_only() {
        let mut app = with_backup(Language::English);
        send(&mut app, Message::Select(Selection::Device(TV)));
        send(&mut app, Message::ToggleSection(SectionKind::Commands));
        let detail = app.content().detail.expect("a detail");
        let commands = &detail.sections[1];
        assert_eq!(commands.body, SectionBody::Collapsed);
        assert_eq!(commands.disclosure, Some(collapsed(SectionKind::Commands)));
        let keys = &detail.sections[2];
        assert_eq!(rows(keys), [row("ChannelUp", &["Example TV · ChannelUp"])]);
        assert_eq!(keys.disclosure, Some(open(SectionKind::Keys)));
    }

    /// A kind of section collapsed on one device stays collapsed on an activity and on the next
    /// device, every other kind stays open, and a second click on its title opens it again.
    #[test]
    fn keeps_a_collapsed_kind_of_section_while_the_selection_changes() {
        let mut app = with_backup(Language::English);
        send(&mut app, Message::Select(Selection::Device(TV)));
        send(&mut app, Message::ToggleSection(SectionKind::Commands));
        send(&mut app, Message::ToggleSection(SectionKind::Keys));
        send(&mut app, Message::Select(Selection::Activity(WATCH_TV)));
        assert_eq!(
            disclosures(&app),
            [
                Some(open(SectionKind::Devices)),
                Some(collapsed(SectionKind::Keys)),
                Some(open(SectionKind::Screen)),
                Some(open(SectionKind::Gestures)),
            ]
        );
        send(&mut app, Message::ToggleSection(SectionKind::Keys));
        send(&mut app, Message::Select(Selection::Device(TV)));
        assert_eq!(
            disclosures(&app),
            [
                Some(open(SectionKind::Device)),
                Some(collapsed(SectionKind::Commands)),
                Some(open(SectionKind::Keys)),
            ]
        );
    }

    /// The keys of `app`'s picture that get a focus ring, by their ids in `buttons.json`.
    fn marked_keys(app: &App) -> Vec<&'static str> {
        app.content().marked_keys.iter().map(|key| key.0).collect()
    }

    /// A selected activity marks the keys it assigns, under the names the picture gives them,
    /// and no key it leaves alone or that is no key, such as a gesture.
    #[test]
    fn marks_the_keys_of_a_selected_activity() {
        let mut app = with_backup(Language::English);
        send(&mut app, Message::Select(Selection::Activity(WATCH_TV)));
        assert_eq!(marked_keys(&app), ["volumeUp", "mute"]);
        send(
            &mut app,
            Message::Select(Selection::Activity(LISTEN_TO_MUSIC)),
        );
        assert_eq!(marked_keys(&app), [] as [&str; 0]);
    }

    /// A selected device marks the keys of its own map, and a device without one none.
    #[test]
    fn marks_the_keys_of_a_selected_device() {
        let mut app = with_backup(Language::English);
        send(&mut app, Message::Select(Selection::Device(TV)));
        assert_eq!(marked_keys(&app), ["channelUp"]);
        send(&mut app, Message::Select(Selection::Device(RECEIVER)));
        assert_eq!(marked_keys(&app), [] as [&str; 0]);
    }

    /// A key listed without anything to do stays unmarked, and so does every key while there is no
    /// configuration.
    #[test]
    fn leaves_a_key_without_an_action_unmarked() {
        assert_eq!(marked_keys(&App::new(Language::English)), [] as [&str; 0]);
        let mut app = App::new(Language::English);
        send(
            &mut app,
            Message::BackupOpened(FileOutcome::Done(OpenedBackup {
                name: backup_file_name(BACKUP_STEM),
                files: fixtures::files_with(
                    MAP_LIST,
                    r#"{"ButtonMaps":[{"__type":"ActivityButtonMap","ActivityId-":1000001,"Buttons":[
                        {"__type":"HardRemoteButton","ButtonKey":"VolumeMute","ButtonAction":null},
                        {"__type":"HardRemoteButton","ButtonKey":"Guide","ButtonDoublePressAction":{"__type":"ButtonClientAction","ActionName":"Numpad"}}]}]}"#,
                ),
            })),
        );
        send(&mut app, Message::Select(Selection::Activity(WATCH_TV)));
        assert_eq!(marked_keys(&app), ["guide"]);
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

    /// Returns what happens once the running read of `app` has ended, or `None` while no read
    /// runs.
    fn after_read(app: &App) -> Option<AfterRead> {
        match &app.read {
            ReadState::Idle => None,
            ReadState::Running { then, .. } => Some(*then),
        }
    }

    /// Applies `message` to `app` and returns whether it closes the window: it starts one task,
    /// and that task is no read, because no read runs afterwards.
    fn closes(app: &mut App, message: Message) -> bool {
        app.update(message).units() == 1 && after_read(app).is_none()
    }

    /// Applies `message` to `app` and returns whether it starts a read: it starts one task, and
    /// a read with nothing after it runs afterwards.
    fn starts_a_read(app: &mut App, message: Message) -> bool {
        app.update(message).units() == 1 && after_read(app) == Some(AfterRead::Nothing)
    }

    /// The message that the watcher identified the measured Touch.
    fn plugged_in() -> Message {
        Message::Remote(RemoteState::Identified(touch()))
    }

    /// The message that the watcher saw the remote go away.
    fn unplugged() -> Message {
        Message::Remote(RemoteState::Absent)
    }

    /// A remote that is identified, at start or when plugged in, is read once: the status says so
    /// while the read runs, and the files it brings are shown. It is read again only after it was
    /// unplugged and plugged in again.
    #[test]
    fn reads_the_configuration_once_per_connection() {
        let mut app = App::new(Language::German);
        assert!(starts_a_read(&mut app, plugged_in()));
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
        assert_eq!(app.update(plugged_in()).units(), 0);
        assert_eq!(after_read(&app), None);
        send(&mut app, unplugged());
        assert!(starts_a_read(&mut app, plugged_in()));
    }

    /// A remote that is connected but could not be identified is not read.
    #[test]
    fn does_not_read_an_unreadable_remote() {
        let mut app = App::new(Language::English);
        assert_eq!(
            app.update(Message::Remote(RemoteState::Unreadable)).units(),
            0
        );
        assert_eq!(after_read(&app), None);
    }

    /// The configuration read from the remote replaces an opened backup.
    #[test]
    fn replaces_an_opened_backup_with_the_remote_configuration() {
        let mut app = with_backup(Language::English);
        send(&mut app, plugged_in());
        send(
            &mut app,
            Message::RemoteRead(ReadOutcome::Read(fixtures::files())),
        );
        let content = app.content();
        assert_eq!(content.backup_name, None);
        assert!(content.can_save);
        assert_eq!(app.loaded.map(|loaded| loaded.source), Some(Source::Remote));
    }

    /// A backup opened while a read runs wins: the read's configuration is not shown.
    #[test]
    fn keeps_a_backup_opened_during_a_read() {
        let mut app = App::new(Language::English);
        send(&mut app, plugged_in());
        send(
            &mut app,
            Message::BackupOpened(FileOutcome::Done(OpenedBackup {
                name: backup_file_name(BACKUP_STEM),
                files: fixtures::files(),
            })),
        );
        send(
            &mut app,
            Message::RemoteRead(ReadOutcome::Read(fixtures::files())),
        );
        assert_eq!(
            app.content().backup_name,
            Some(backup_file_name(BACKUP_STEM).as_str())
        );
        assert_eq!(after_read(&app), None);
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
            send(&mut app, unplugged());
            send(&mut app, plugged_in());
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
    /// that read has ended, and a remote that goes away again meanwhile is not.
    #[test]
    fn reads_a_remote_plugged_in_again_during_a_read() {
        let mut app = App::new(Language::English);
        send(&mut app, plugged_in());
        send(&mut app, unplugged());
        assert_eq!(app.update(plugged_in()).units(), 0);
        assert_eq!(after_read(&app), Some(AfterRead::ReadAgain));
        assert!(starts_a_read(
            &mut app,
            Message::RemoteRead(ReadOutcome::Failed)
        ));
        send(&mut app, unplugged());
        send(&mut app, plugged_in());
        send(&mut app, unplugged());
        assert_eq!(after_read(&app), Some(AfterRead::Nothing));
    }

    /// Without a read the window closes at once. During a read a request to close cancels the
    /// read, keeps the window open and starts no other read, and the window closes once the read
    /// has ended.
    #[test]
    fn keeps_the_window_open_until_a_read_has_ended() {
        let mut app = App::new(Language::English);
        assert!(closes(&mut app, Message::CloseRequested));
        send(&mut app, plugged_in());
        assert_eq!(app.update(Message::CloseRequested).units(), 0);
        assert_eq!(after_read(&app), Some(AfterRead::Close));
        send(&mut app, unplugged());
        send(&mut app, plugged_in());
        assert_eq!(after_read(&app), Some(AfterRead::Close));
        assert!(closes(
            &mut app,
            Message::RemoteRead(ReadOutcome::Cancelled)
        ));
    }

    /// When the read that ends after a request to close reports that the flag may still be set,
    /// the window stays open with the warning, and a later request closes it.
    #[test]
    fn stays_open_when_the_flag_may_still_be_set() {
        let mut app = App::new(Language::English);
        send(&mut app, plugged_in());
        send(&mut app, Message::CloseRequested);
        assert_eq!(
            app.update(Message::RemoteRead(ReadOutcome::FlagMaybeSet))
                .units(),
            0
        );
        assert_eq!(
            app.content().problem,
            Some(ENGLISH.developer_flag_may_be_set)
        );
        assert!(closes(&mut app, Message::CloseRequested));
    }

    /// A failed save is reported, a canceled one changes nothing, and a successful one clears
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

    /// The key `guide`, which no map of the fixtures assigns.
    const GUIDE: TouchKey = TouchKey("guide");

    /// The key `mute`, which the map of Watch TV assigns a press and a long press.
    const MUTE: TouchKey = TouchKey("mute");

    /// An app in English with the fixtures opened and `selection` selected.
    fn selecting(selection: Selection) -> App {
        let mut app = with_backup(Language::English);
        send(&mut app, Message::Select(selection));
        app
    }

    /// Returns the name the parsed files of `app` give the activity Watch TV, the name a saved
    /// backup would hold.
    fn stored_activity_name(app: &App) -> Option<String> {
        let loaded = app.loaded.as_ref().expect("a configuration");
        Configuration::parse(&loaded.files)
            .expect("the files parse")
            .activity(WATCH_TV)
            .and_then(|activity| activity.name.clone())
    }

    /// The pencil turns the title into a field holding the name, and Return with a new name in it
    /// renames the activity in the files a backup saves, in the title and in the sidebar, and
    /// marks the configuration as not saved.
    #[test]
    fn renames_the_selected_activity() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        assert!(!app.content().unsaved);
        send(&mut app, Message::StartRename);
        assert_eq!(
            app.content().name_draft,
            Some(NameDraft {
                text: WATCH_TV_NAME,
                can_keep: true
            })
        );
        send(&mut app, Message::NameChanged("Cinema".to_owned()));
        send(&mut app, Message::KeepName);
        let content = app.content();
        assert_eq!(content.name_draft, None);
        assert_eq!(content.detail.map(|detail| detail.title), Some("Cinema"));
        assert!(content.unsaved);
        assert_eq!(stored_activity_name(&app).as_deref(), Some("Cinema"));
    }

    /// A device is renamed the same way.
    #[test]
    fn renames_the_selected_device() {
        let mut app = selecting(Selection::Device(TV));
        send(&mut app, Message::StartRename);
        send(&mut app, Message::NameChanged("Living room".to_owned()));
        send(&mut app, Message::KeepName);
        assert_eq!(
            app.content().detail.map(|detail| detail.title),
            Some("Living room")
        );
    }

    /// Esc, and choosing another row, discard a new name and leave the configuration as it is.
    #[test]
    fn discards_a_new_name() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        for leave in [
            Message::CancelEditing,
            Message::Select(Selection::Activity(WATCH_TV)),
        ] {
            send(&mut app, Message::StartRename);
            send(&mut app, Message::NameChanged("Cinema".to_owned()));
            send(&mut app, leave);
            let content = app.content();
            assert_eq!(content.name_draft, None);
            assert_eq!(
                content.detail.map(|detail| detail.title),
                Some(WATCH_TV_NAME)
            );
            assert!(!content.unsaved);
        }
    }

    /// A name of nothing but white space cannot be kept: Return leaves the field open and the
    /// name as it was.
    #[test]
    fn keeps_the_field_open_for_an_empty_name() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        send(&mut app, Message::StartRename);
        send(&mut app, Message::NameChanged("  ".to_owned()));
        assert_eq!(
            app.content().name_draft,
            Some(NameDraft {
                text: "  ",
                can_keep: false
            })
        );
        send(&mut app, Message::KeepName);
        assert!(app.content().name_draft.is_some());
        assert_eq!(stored_activity_name(&app).as_deref(), Some(WATCH_TV_NAME));
    }

    /// The choice that makes a press do nothing.
    fn nothing() -> Choice {
        Choice {
            command: None,
            label: ENGLISH.nothing_assigned.to_owned(),
        }
    }

    /// The message that makes `press` of the edited key send `command` of `device`.
    fn assign(press: Press, device: DeviceId, command: &str) -> Message {
        Message::Assign(press, Some((device, command.to_owned())))
    }

    /// The choice that makes a press send `command` of `device`, called `device_name`.
    fn command(device: DeviceId, device_name: &str, command: &str) -> Choice {
        Choice {
            command: Some((device, command.to_owned())),
            label: format!("{device_name} · {command}"),
        }
    }

    /// Returns the editor of a key that `app` shows, which must be open.
    fn key_editor(app: &App) -> KeyEditor<'_> {
        app.content().key_editor.expect("a key editor")
    }

    /// A click on a key of an activity with a button map opens the editor of that key: its name,
    /// and for every press what it does now and every command of the activity's devices it can
    /// send instead.
    #[test]
    fn opens_the_editor_of_a_clicked_key() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        assert!(app.content().editable_keys);
        send(&mut app, Message::KeyClicked(GUIDE));
        let editor = key_editor(&app);
        assert_eq!(
            editor.key,
            EditedKey {
                key: GUIDE,
                name: KeyName::of("Guide").expect("a key of the Touch")
            }
        );
        assert_eq!(editor.title, "Key Guide");
        let options: Vec<_> = [nothing()].into_iter().chain(watch_tv_commands()).collect();
        assert_eq!(
            editor.presses,
            [
                PressChoice {
                    press: Press::Short,
                    label: ENGLISH.short_press_label,
                    current: nothing(),
                    enabled: true,
                    options,
                },
                PressChoice {
                    press: Press::Long,
                    label: ENGLISH.long_press_label,
                    current: nothing(),
                    enabled: false,
                    options: Vec::new(),
                },
                PressChoice {
                    press: Press::Double,
                    label: ENGLISH.double_press_label,
                    current: nothing(),
                    enabled: false,
                    options: Vec::new(),
                },
            ]
        );
    }

    /// Every command of the devices of Watch TV, the TV's first, as the editor of a key offers
    /// them.
    fn watch_tv_commands() -> Vec<Choice> {
        ["PowerOn", "PowerOff", "InputHdmi1", "Guide", "ChannelUp"]
            .map(|name| command(TV, TV_NAME, name))
            .into_iter()
            .chain(
                ["PowerToggle", "VolumeUp", "VolumeDown", "Mute"]
                    .map(|name| command(RECEIVER, RECEIVER_NAME, name)),
            )
            .collect()
    }

    /// Once the key has a press, its long and double press can be chosen, and its press no longer
    /// offers nothing while the long press does something.
    #[test]
    fn offers_a_long_and_a_double_press_beside_a_press() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        send(&mut app, Message::KeyClicked(GUIDE));
        send(&mut app, assign(Press::Short, TV, "Guide"));
        let enabled: Vec<_> = key_editor(&app)
            .presses
            .iter()
            .map(|choice| choice.enabled)
            .collect();
        assert_eq!(enabled, [true, true, true]);
        send(&mut app, assign(Press::Long, TV, "ChannelUp"));
        assert_eq!(key_editor(&app).presses[0].options, watch_tv_commands());
    }

    /// The editor shows what the presses of an assigned key do now, and a device's key offers
    /// only the device's own commands.
    #[test]
    fn shows_what_the_presses_of_a_key_do() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        send(&mut app, Message::KeyClicked(MUTE));
        let current: Vec<_> = key_editor(&app)
            .presses
            .into_iter()
            .map(|choice| choice.current)
            .collect();
        assert_eq!(
            current,
            [
                command(RECEIVER, RECEIVER_NAME, "Mute"),
                command(RECEIVER, RECEIVER_NAME, "VolumeDown"),
                nothing(),
            ]
        );
        let mut app = selecting(Selection::Device(TV));
        send(&mut app, Message::KeyClicked(GUIDE));
        let tv_commands = fixtures::files();
        let tv_commands = Configuration::parse(&tv_commands)
            .expect("the fixtures parse")
            .device(TV)
            .map_or(0, |tv| tv.commands.len());
        let nothing_choices = [nothing()].len();
        assert_eq!(
            key_editor(&app).presses[0].options.len(),
            nothing_choices + tv_commands
        );
    }

    /// Choosing a command for a press assigns it in the files a backup saves: the key gets its
    /// ring, the detail lists it, the editor shows it, and the configuration is not saved.
    #[test]
    fn assigns_a_command_to_a_press() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        send(&mut app, Message::KeyClicked(GUIDE));
        send(&mut app, assign(Press::Short, TV, "Guide"));
        assert_eq!(marked_keys(&app), ["volumeUp", "mute", "guide"]);
        assert_eq!(
            key_editor(&app).presses[0].current,
            command(TV, TV_NAME, "Guide")
        );
        let content = app.content();
        assert!(content.unsaved);
        let detail = content.detail.expect("a detail");
        assert!(rows(&detail.sections[1]).contains(&row("Guide", &["Example TV · Guide"])));
    }

    /// Choosing nothing for a press removes what it did, and a key left without a press loses its
    /// ring.
    #[test]
    fn removes_what_a_press_does() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        send(&mut app, Message::KeyClicked(MUTE));
        send(&mut app, Message::Assign(Press::Long, None));
        assert_eq!(key_editor(&app).presses[1].current, nothing());
        send(&mut app, Message::Assign(Press::Short, None));
        assert_eq!(marked_keys(&app), ["volumeUp"]);
        assert!(app.content().unsaved);
    }

    /// A long press of a kind McHarmony does not know counts as doing something, as it does for
    /// the remote and for an edit: the press offers no nothing beside it, and the long press shows
    /// that it does something unknown.
    #[test]
    fn counts_a_long_press_of_an_unknown_kind() {
        let mut app = App::new(Language::English);
        send(
            &mut app,
            Message::BackupOpened(FileOutcome::Done(OpenedBackup {
                name: backup_file_name(BACKUP_STEM),
                files: fixtures::files_with(
                    MAP_LIST,
                    r#"{"ButtonMaps":[{"__type":"ActivityButtonMap","ActivityId-":1000001,"Buttons":[
                        {"__type":"HardRemoteButton","ButtonKey":"Guide","ButtonAction":{"__type":"ButtonCommandAction","DeviceId-":3000001,"CommandName":"Guide"},"ButtonLongPressAction":{"__type":"ButtonSequenceAction"}}]}]}"#,
                ),
            })),
        );
        send(&mut app, Message::Select(Selection::Activity(WATCH_TV)));
        send(&mut app, Message::KeyClicked(GUIDE));
        let editor = key_editor(&app);
        assert_eq!(editor.presses[0].options, watch_tv_commands());
        assert_eq!(editor.presses[1].current.label, ENGLISH.unknown_action);
        send(&mut app, Message::Assign(Press::Short, None));
        assert_eq!(app.content().problem, Some(ENGLISH.edit_failed));
    }

    /// An edit the configuration refuses, such as removing the press of a key beside its long
    /// press, leaves the configuration as it is and reports [`Texts::edit_failed`].
    #[test]
    fn reports_an_edit_that_cannot_be_made() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        send(&mut app, Message::KeyClicked(MUTE));
        send(&mut app, Message::Assign(Press::Short, None));
        let content = app.content();
        assert_eq!(content.problem, Some(ENGLISH.edit_failed));
        assert!(!content.unsaved);
        assert_eq!(
            key_editor(&app).presses[0].current,
            command(RECEIVER, RECEIVER_NAME, "Mute")
        );
    }

    /// The keys of a device without a button map cannot be clicked, so a click opens nothing.
    #[test]
    fn opens_no_editor_without_a_button_map() {
        let mut app = selecting(Selection::Device(RECEIVER));
        assert!(!app.content().editable_keys);
        send(&mut app, Message::KeyClicked(GUIDE));
        assert_eq!(app.content().key_editor, None);
    }

    /// Esc, choosing another row and opening a backup close the editor of a key.
    #[test]
    fn closes_the_editor_of_a_key() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        for leave in [
            Message::CancelEditing,
            Message::Select(Selection::Device(TV)),
            Message::BackupOpened(FileOutcome::Done(OpenedBackup {
                name: backup_file_name(BACKUP_STEM),
                files: fixtures::files(),
            })),
        ] {
            send(&mut app, Message::KeyClicked(GUIDE));
            assert!(app.content().key_editor.is_some());
            send(&mut app, leave);
            assert_eq!(app.content().key_editor, None);
        }
    }

    /// A saved backup holds the changes, so the configuration counts as saved again, and so does a
    /// configuration opened afterwards.
    #[test]
    fn counts_a_saved_change_as_saved() {
        let mut app = selecting(Selection::Activity(WATCH_TV));
        send(&mut app, Message::StartRename);
        send(&mut app, Message::NameChanged("Cinema".to_owned()));
        send(&mut app, Message::KeepName);
        send(&mut app, Message::BackupSaved(FileOutcome::Cancelled));
        assert!(app.content().unsaved);
        send(&mut app, Message::BackupSaved(FileOutcome::Done(())));
        assert!(!app.content().unsaved);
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

    /// Returns the event of pressing `key` without a modifier.
    fn key_press(key: keyboard::Key) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        })
    }

    /// A change of the scale factor and the Esc key become messages, and every other event is
    /// dropped.
    #[test]
    fn turns_a_rescale_and_esc_into_messages() {
        assert!(matches!(
            window_message(&Event::Window(window::Event::Rescaled(2.0))),
            Some(Message::ScaleFactor(scale)) if (scale - 2.0).abs() < f32::EPSILON
        ));
        assert!(matches!(
            window_message(&key_press(keyboard::Key::Named(
                keyboard::key::Named::Escape
            ))),
            Some(Message::CancelEditing)
        ));
        assert!(window_message(&Event::Window(window::Event::Focused)).is_none());
        assert!(
            window_message(&key_press(keyboard::Key::Named(
                keyboard::key::Named::Enter
            )))
            .is_none()
        );
    }
}
