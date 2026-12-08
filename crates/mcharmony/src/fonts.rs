//! The window's typeface, Barlow, built into the binary so that every text looks the same on
//! macOS and Linux, whatever fonts the system has.
//!
//! The files come from Google's font repository and are under the SIL Open Font License 1.1,
//! which `assets/fonts/barlow/OFL.txt` holds.

use std::sync::LazyLock;

use iced::{Font, font};

/// The family name the Barlow files declare, by which iced finds them once they are loaded.
const FAMILY: &str = "Barlow";

/// Barlow in its regular weight, the window's default font for every text.
pub const BODY: Font = Font::with_name(FAMILY);

/// Barlow in bold, for titles such as a section's or the selection's name.
pub const TITLE: Font = Font {
    weight: font::Weight::Bold,
    ..BODY
};

/// Barlow in semibold, for the label of a filled control: a button's text and the name in a
/// selected sidebar row.
pub const CONTROL_LABEL: Font = Font {
    weight: font::Weight::Semibold,
    ..BODY
};

/// Barlow in its light weight, for the texts on the remote's screen, which the remote sets in a
/// light weight of its own font.
pub const SCREEN: Font = Font {
    weight: font::Weight::Light,
    ..BODY
};

/// Barlow in its medium weight, for the texts on the remote's screen that the remote sets in the
/// medium weight 500 of its own font: a favorite's small dial number, and a numpad key's digit and
/// letters (`FONT_500_6PT`, `FONT_700_14PT` and `FONT_700_5PT` in `juniper/style.lua` of firmware
/// 4.15.330, which all ask for weight 500).
pub const SCREEN_MEDIUM: Font = Font {
    weight: font::Weight::Medium,
    ..BODY
};

/// Expands to the path of the Barlow file `$file`, relative to this source file. The folder is
/// written here once, and every `include_bytes!` of a Barlow file goes through it.
macro_rules! barlow_file {
    ($file:literal) => {
        concat!("../assets/fonts/barlow/", $file)
    };
}

/// The file of Barlow Regular, the weight of [`BODY`].
const REGULAR_FILE: &[u8] = include_bytes!(barlow_file!("Barlow-Regular.ttf"));

/// The file of Barlow in semibold, `Barlow-SemiBold.ttf`, the weight of [`CONTROL_LABEL`].
const SEMIBOLD_FILE: &[u8] = include_bytes!(barlow_file!("Barlow-SemiBold.ttf"));

/// The file of Barlow Bold, the weight of [`TITLE`].
const BOLD_FILE: &[u8] = include_bytes!(barlow_file!("Barlow-Bold.ttf"));

/// The file of Barlow Light, the weight of [`SCREEN`].
const LIGHT_FILE: &[u8] = include_bytes!(barlow_file!("Barlow-Light.ttf"));

/// The file of Barlow Medium, the weight of [`SCREEN_MEDIUM`].
const MEDIUM_FILE: &[u8] = include_bytes!(barlow_file!("Barlow-Medium.ttf"));

/// The font files the window loads at start. A weight the window asks for without its file here
/// is drawn by a fallback font.
pub const FILES: [&[u8]; 5] = [
    REGULAR_FILE,
    SEMIBOLD_FILE,
    BOLD_FILE,
    LIGHT_FILE,
    MEDIUM_FILE,
];

/// Returns how far the middle of the capital letters of the font in `file` sits below the middle
/// of its line, as a share of the font size. A negative value means above.
///
/// iced's text layout centers the box from the font's ascender down to its descender in the line,
/// so the middle of that box is the line's middle. The capital letters reach from the baseline up
/// to the cap height, which is less than the ascender, so their middle sits lower by half of
/// ascender plus descender minus cap height (the descender counts negative). The value comes from
/// the font file's own tables: `head` for the units per em, `hhea` or `OS/2` for the ascender and
/// descender, the one the font marks for use, as iced's layout picks it, and `OS/2` for the cap
/// height.
///
/// # Panics
///
/// Panics when `file` is not a font with a cap height, which no built-in Barlow file is.
fn cap_center_drop_of(file: &[u8]) -> f32 {
    let face = ttf_parser::Face::parse(file, 0).expect("the built-in Barlow file parses");
    let capital_height = face
        .capital_height()
        .expect("Barlow's OS/2 table names its cap height");
    let ascender = f32::from(face.ascender());
    let descender = f32::from(face.descender());
    ((ascender + descender - f32::from(capital_height)) / 2.0) / f32::from(face.units_per_em())
}

/// How far the middle of [`BODY`]'s capital letters sits below the middle of its line, as a share
/// of the font size. A control shifts its text up by this share of the text size to center the
/// capitals.
pub static CAP_CENTER_DROP: LazyLock<f32> = LazyLock::new(|| cap_center_drop_of(REGULAR_FILE));

/// How far the middle of [`SCREEN`]'s capital letters sits below the middle of its line, as a
/// share of the font size. The drawing of the remote's screen uses it to set the capitals where
/// the remote's own font puts them.
pub static SCREEN_CAP_CENTER_DROP: LazyLock<f32> = LazyLock::new(|| cap_center_drop_of(LIGHT_FILE));

/// How far the middle of [`SCREEN_MEDIUM`]'s capital letters sits below the middle of its line, as
/// a share of the font size, used as [`SCREEN_CAP_CENTER_DROP`] is.
pub static SCREEN_MEDIUM_CAP_CENTER_DROP: LazyLock<f32> =
    LazyLock::new(|| cap_center_drop_of(MEDIUM_FILE));

#[cfg(test)]
mod tests {
    use super::*;

    /// The middle of Barlow's capitals sits below the middle of the line, by less than a tenth of
    /// the font size: the ascender is taller than the cap height, and the shift stays a small one.
    #[test]
    fn capitals_sit_slightly_below_the_middle_of_the_line() {
        assert!(
            *CAP_CENTER_DROP > 0.0 && *CAP_CENTER_DROP < 0.1,
            "{}",
            *CAP_CENTER_DROP
        );
    }
}
