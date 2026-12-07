//! McHarmony programs a Logitech Harmony Touch from the desktop, without an account and without
//! the internet. This binary opens its window.

mod app;
mod texts;
mod watcher;

use app::App;
use texts::Language;

/// Width of the window at start, in logical pixels.
const WINDOW_WIDTH: f32 = 480.0;

/// Height of the window at start, in logical pixels.
const WINDOW_HEIGHT: f32 = 240.0;

/// Opens the window in the system's language and runs it until it is closed.
fn main() -> iced::Result {
    let language = Language::system();
    iced::application(move || App::new(language), App::update, App::view)
        .title(App::title)
        .subscription(App::subscription)
        .window_size((WINDOW_WIDTH, WINDOW_HEIGHT))
        .run()
}
