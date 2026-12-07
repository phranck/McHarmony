//! The window's typeface, Barlow, built into the binary so that every text looks the same on
//! macOS and Linux, whatever fonts the system has.
//!
//! The files come from Google's font repository and are under the SIL Open Font License 1.1,
//! which `assets/fonts/barlow/OFL.txt` holds.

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

/// The font files the window loads at start: Barlow Regular for [`BODY`] and Barlow Bold for
/// [`TITLE`]. A weight the window asks for without its file here is drawn by a fallback font.
pub const FILES: [&[u8]; 2] = [
    include_bytes!("../assets/fonts/barlow/Barlow-Regular.ttf"),
    include_bytes!("../assets/fonts/barlow/Barlow-Bold.ttf"),
];
