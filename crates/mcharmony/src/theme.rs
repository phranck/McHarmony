//! The window's appearance: iced's dark palette with the green of the Touch's color key as its
//! accent, and every color the window derives from it. [`crate::layout`] places widgets and takes
//! each color from here.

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

/// Color the window draws behind the transparent display area of a remote's picture. It shows a
/// screen that is switched off, which is black and sits darker than the background of the theme.
pub const SCREEN_OFF_COLOR: Color = Color::BLACK;

/// Color of the ring around the key whose presses the editor beside the picture shows. It is
/// white, so that it stands out from the [`ACCENT`] rings of the assigned keys.
pub const EDITED_KEY_COLOR: Color = Color::WHITE;

/// Color of the shadow under the editor of a key, which lifts it above the columns it covers:
/// black at a little more than half opacity.
pub const POPOVER_SHADOW_COLOR: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.55);

/// How much darker the header is than the window's background, as the share of brightness it
/// loses: `0.0` keeps the background's color, `1.0` makes it black.
const HEADER_DARKENING: f32 = 0.25;

/// How much darker the body of a section card is than the window's background, as the share of
/// brightness it loses, subtler than [`HEADER_DARKENING`]: `0.0` keeps the background's color,
/// `1.0` makes it black.
const SECTION_BODY_DARKENING: f32 = 0.08;

/// How much lighter the title band of a section card is than the window's background, as the
/// share of the way to white it moves: `0.0` keeps the background's color, `1.0` makes it white.
const SECTION_TITLE_LIGHTENING: f32 = 0.06;

/// How far the color of a section title moves from iced's dimmed text color toward the color of
/// ordinary text: `0.0` keeps the dimmed color, `1.0` gives the ordinary text color, and `0.5`
/// sits halfway between them.
const SECTION_TITLE_TEXT_SHARE: f32 = 0.5;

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

/// Returns the window's theme, [`THEME`].
pub fn window_theme() -> Theme {
    THEME.clone()
}

/// Returns the background of the header in `theme`: the window's background darkened by
/// [`HEADER_DARKENING`].
pub fn header_background(theme: &Theme) -> Color {
    darker(window_background(theme), HEADER_DARKENING)
}

/// Returns the background of a section card's title band in `theme`: the window's background
/// lightened by [`SECTION_TITLE_LIGHTENING`].
pub fn section_title_background(theme: &Theme) -> Color {
    lighter(window_background(theme), SECTION_TITLE_LIGHTENING)
}

/// Returns the background of a section card's body in `theme`: the window's background darkened
/// by [`SECTION_BODY_DARKENING`].
pub fn section_body_background(theme: &Theme) -> Color {
    darker(window_background(theme), SECTION_BODY_DARKENING)
}

/// Returns the window's background color in `theme`, the color the header and the section cards
/// are shaded from.
fn window_background(theme: &Theme) -> Color {
    theme.extended_palette().background.base.color
}

/// Returns `color` lightened by `share`, the share of the way to white it moves, keeping its
/// opacity: `0.0` keeps `color`, `1.0` gives white.
fn lighter(color: Color, share: f32) -> Color {
    mix(color, Color::WHITE, share)
}

/// Returns `color` darkened by `share`, the share of its brightness it loses, keeping its
/// opacity: `0.0` keeps `color`, `1.0` gives black.
fn darker(color: Color, share: f32) -> Color {
    mix(color, Color::BLACK, share)
}

/// Returns the color `share` of the way from `from` to `to`, channel by channel, with the opacity
/// of `from`: `0.0` gives `from`, `1.0` gives `to`.
fn mix(from: Color, to: Color, share: f32) -> Color {
    Color {
        r: from.r + (to.r - from.r) * share,
        g: from.g + (to.g - from.g) * share,
        b: from.b + (to.b - from.b) * share,
        ..from
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The largest difference per channel that still counts as the same color, far below one
    /// step of an 8 bit channel.
    const TOLERANCE: f32 = 1e-6;

    /// A half transparent mid gray, whose opacity the shading must keep.
    const GRAY: Color = Color::from_rgba(0.4, 0.5, 0.6, 0.5);

    /// Asserts that `actual` and `expected` agree in every channel and in their opacity.
    fn assert_same(actual: Color, expected: Color) {
        for (got, want) in [
            (actual.r, expected.r),
            (actual.g, expected.g),
            (actual.b, expected.b),
            (actual.a, expected.a),
        ] {
            assert!((got - want).abs() < TOLERANCE, "{actual:?} != {expected:?}");
        }
    }

    /// Lightening moves each channel by its share of the way to white and keeps the opacity.
    #[test]
    fn lightens_toward_white() {
        assert_same(lighter(GRAY, 0.5), Color::from_rgba(0.7, 0.75, 0.8, 0.5));
        assert_same(lighter(GRAY, 0.0), GRAY);
        assert_same(lighter(GRAY, 1.0), Color::from_rgba(1.0, 1.0, 1.0, 0.5));
    }

    /// Darkening takes its share of each channel's brightness away and keeps the opacity.
    #[test]
    fn darkens_toward_black() {
        assert_same(darker(GRAY, 0.5), Color::from_rgba(0.2, 0.25, 0.3, 0.5));
        assert_same(darker(GRAY, 0.0), GRAY);
        assert_same(darker(GRAY, 1.0), Color::from_rgba(0.0, 0.0, 0.0, 0.5));
    }
}
