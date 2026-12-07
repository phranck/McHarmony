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

/// How far the color of a section title moves from iced's dimmed text color toward the color of
/// ordinary text: `0.0` keeps the dimmed color, `1.0` gives the ordinary text color, and `0.5`
/// sits halfway between them.
const SECTION_TITLE_TEXT_SHARE: f32 = 0.5;

/// The color of a section title's text and of its icon: halfway, by [`SECTION_TITLE_TEXT_SHARE`],
/// between the dimmed text color of [`THEME`] (`text::secondary`) and its ordinary text color, so
/// that a title reads lighter than a dimmed note and still stands apart from a row's name.
pub static SECTION_TITLE_COLOR: LazyLock<Color> = LazyLock::new(|| {
    let palette = THEME.extended_palette();
    mix(
        palette.secondary.base.color,
        palette.background.base.text,
        SECTION_TITLE_TEXT_SHARE,
    )
});

/// Returns the color `share` of the way from `from` to `to`, channel by channel, with the opacity
/// of `from`: `0.0` gives `from`, `1.0` gives `to`.
pub fn mix(from: Color, to: Color, share: f32) -> Color {
    Color {
        r: from.r + (to.r - from.r) * share,
        g: from.g + (to.g - from.g) * share,
        b: from.b + (to.b - from.b) * share,
        ..from
    }
}

/// Returns the window's theme, [`THEME`].
pub fn window_theme() -> Theme {
    THEME.clone()
}
