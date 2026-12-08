//! McHarmony programs a Logitech Harmony Touch from the desktop, without an account and without
//! the internet. This binary opens its window.

mod app;
mod backup_file;
mod clock;
mod content;
mod folding;
mod fonts;
mod icons;
mod keys;
mod layout;
mod picture;
mod remote_read;
mod screen;
mod screen_drawing;
mod screen_symbols;
mod texts;
mod theme;
mod thread_stream;
mod watcher;

use std::env;
use std::process::ExitCode;

use app::App;
use texts::Language;

/// Width of the window at start, in logical pixels. It leaves room for the sidebar, the remote's
/// picture and the detail column.
const WINDOW_WIDTH: f32 = 1100.0;

/// Height of the window at start, in logical pixels. The remote's picture fills it apart from the
/// top bar and the padding, so it shows the Touch at about 650 points high.
const WINDOW_HEIGHT: f32 = 760.0;

/// Opens the window, or reads the remote as the child process [`remote_read`] describes when the
/// only argument is [`remote_read::READ_REMOTE_ARGUMENT`].
fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    if let (Some(argument), None) = (arguments.next(), arguments.next())
        && argument == remote_read::READ_REMOTE_ARGUMENT
    {
        return remote_read::serve();
    }
    match open_window() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("The window could not be opened: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Opens the window in the system's language, the dark theme and the Barlow font, and runs it
/// until it is closed. A request to close goes to [`App::update`] instead of closing the window at
/// once, so that a running read of the remote can end first.
///
/// # Errors
///
/// Returns iced's error when the window cannot be opened or run.
fn open_window() -> iced::Result {
    let language = Language::system();
    let application = iced::application(move || App::boot(language), App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .exit_on_close_request(false)
        .window_size((WINDOW_WIDTH, WINDOW_HEIGHT))
        .default_font(fonts::BODY);
    fonts::FILES
        .into_iter()
        .fold(application, iced::Application::font)
        .run()
}
