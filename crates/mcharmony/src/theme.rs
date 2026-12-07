//! The window's theme: iced's dark palette with the blue of the Touch's color key as its accent.

use std::sync::LazyLock;

use iced::theme::Palette;
use iced::{Color, Theme};

include!(concat!(env!("OUT_DIR"), "/touch_colors.rs"));

/// The name iced shows for the theme.
const NAME: &str = "McHarmony";

/// The accent color of the window: the fill of a selected sidebar row and of every other element
/// iced draws in the theme's primary color. It is the base color of the blue key's bar, which
/// the build reads from the Touch's 3D model.
pub const ACCENT: Color = BLUE_KEY_COLOR;

/// The color of text on [`ACCENT`]: the window's own text color, light like the text beside it.
/// iced would pick a dark text on a bright accent, so a control on the accent sets this one.
pub const ACCENT_TEXT: Color = Palette::DARK.text;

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
