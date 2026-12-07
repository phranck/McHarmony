//! The window's theme: iced's dark palette with the green of the Touch's color key as its accent.

use std::sync::LazyLock;

use iced::theme::Palette;
use iced::{Color, Theme};

include!(concat!(env!("OUT_DIR"), "/touch_colors.rs"));

/// The name iced shows for the theme.
const NAME: &str = "McHarmony";

/// The accent color of the window: the fill of a selected sidebar row and of every other element
/// iced draws in the theme's primary color. It is the base color of the green key's bar, which
/// the build reads from the Touch's 3D model.
pub const ACCENT: Color = GREEN_KEY_COLOR;

/// The color of the label of a filled control, a button or a selected sidebar row: white, on
/// every fill. iced would pick a dark text on a bright fill such as [`ACCENT`], so every filled
/// control sets this one.
pub const CONTROL_LABEL_COLOR: Color = Color::WHITE;

/// The window's only theme: iced's dark palette with [`ACCENT`] as its primary color. McHarmony
/// has no light theme, so the window is dark whatever the system appearance is.
static THEME: LazyLock<Theme> = LazyLock::new(|| {
    Theme::custom(
        NAME,
        Palette {
            primary: ACCENT,
            ..Palette::DARK
        },
    )
});

/// Returns the window's theme, [`THEME`].
pub fn window_theme() -> Theme {
    THEME.clone()
}
