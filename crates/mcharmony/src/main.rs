//! McHarmony programs a Logitech Harmony Touch from the desktop, without an account and without
//! the internet. This binary opens its window.

mod app;
mod picture;
mod texts;
mod watcher;

use app::App;
use texts::Language;

/// Width of the window at start, in logical pixels. It leaves room for the remote's picture and
/// the rows beside it.
const WINDOW_WIDTH: f32 = 560.0;

/// Height of the window at start, in logical pixels. The remote's picture fills it apart from the
/// padding, so it shows the Touch at about 700 points high.
const WINDOW_HEIGHT: f32 = 760.0;

/// Opens the window in the system's language and the dark theme, and runs it until it is closed.
fn main() -> iced::Result {
    let language = Language::system();
    iced::application(move || App::boot(language), App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .window_size((WINDOW_WIDTH, WINDOW_HEIGHT))
        .run()
}
