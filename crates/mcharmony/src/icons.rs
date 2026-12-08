//! The window's icons, Phosphor Icons built into the binary: [`Icon`] in the duotone weight for the
//! window itself, and [`ScreenIcon`] in the regular weight for the remote's screen.
//!
//! The files come from Phosphor's repository (`phosphor-icons/core`, `assets/duotone` and
//! `assets/regular`) and are under the MIT License, which `assets/icons/phosphor/LICENSE` holds.
//! Each duotone file draws its shapes in one color and its secondary layer at the opacity the file
//! sets, so a tint keeps the duotone look. A regular file draws its outlines in one color.

use iced::widget::svg;

/// Expands to the path of the duotone file of the Phosphor icon `$name`, such as `devices`,
/// relative to this source file. The folder and the weight's file suffix are written here once,
/// and every icon file goes through it.
macro_rules! duotone_file {
    ($name:literal) => {
        concat!("../assets/icons/phosphor/", $name, "-duotone.svg")
    };
}

/// Expands to the path of the regular file of the Phosphor icon `$name`, such as `television`,
/// relative to this source file, named as in Phosphor's `assets/regular`.
macro_rules! regular_file {
    ($name:literal) => {
        concat!("../assets/icons/phosphor/", $name, ".svg")
    };
}

/// An icon the window draws, named after its Phosphor icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// `devices`: a phone in front of a monitor, for a set of devices.
    Devices,
    /// `play`: a play triangle, for activities, which play something.
    Play,
    /// `info`: an i in a circle, for the facts about a device.
    Info,
    /// `list-bullets`: a bulleted list, for a device's commands.
    ListBullets,
    /// `keyboard`: a keyboard, for the remote's physical keys.
    Keyboard,
    /// `hand-tap`: a hand tapping, for the buttons on the touch screen.
    HandTap,
    /// `hand-swipe-right`: a hand swiping, for the gestures.
    HandSwipeRight,
    /// `caret-down`: a triangle pointing down, for a section that is open.
    CaretDown,
    /// `caret-right`: a triangle pointing right, for a section that is collapsed.
    CaretRight,
}

impl Icon {
    /// Returns the SVG file of the icon, as the binary holds it.
    fn file(self) -> &'static [u8] {
        match self {
            Self::Devices => include_bytes!(duotone_file!("devices")),
            Self::Play => include_bytes!(duotone_file!("play")),
            Self::Info => include_bytes!(duotone_file!("info")),
            Self::ListBullets => {
                include_bytes!(duotone_file!("list-bullets"))
            }
            Self::Keyboard => include_bytes!(duotone_file!("keyboard")),
            Self::HandTap => include_bytes!(duotone_file!("hand-tap")),
            Self::HandSwipeRight => {
                include_bytes!(duotone_file!("hand-swipe-right"))
            }
            Self::CaretDown => include_bytes!(duotone_file!("caret-down")),
            Self::CaretRight => include_bytes!(duotone_file!("caret-right")),
        }
    }

    /// Returns the handle by which iced draws the icon. It borrows the built-in file, so making
    /// one copies nothing.
    pub fn handle(self) -> svg::Handle {
        svg::Handle::from_memory(self.file())
    }
}

/// An icon on the remote's screen, named after its Phosphor icon. Each stands in for a picture of
/// the remote's firmware, which stays out of McHarmony.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenIcon {
    /// `television`, for an activity that watches TV.
    Television,
    /// `monitor-play`, for an activity that watches a streaming box.
    MonitorPlay,
    /// `film-strip`, for an activity that watches a movie.
    FilmStrip,
    /// `game-controller`, for an activity that plays a game.
    GameController,
    /// `music-notes`, for an activity that plays music.
    MusicNotes,
    /// `video-camera`, for an activity that makes a video call.
    VideoCamera,
    /// `desktop`, for an activity that watches TV on a computer.
    Desktop,
    /// `play`, for an activity of any other kind.
    Play,
    /// `battery-charging`, the battery in the header.
    BatteryCharging,
    /// `arrows-left-right`, the button in the footer that flips to the devices.
    ArrowsLeftRight,
    /// `caret-up`, the gesture arrow in the footer while an activity runs.
    CaretUp,
    /// `list`, the menu button in the footer.
    List,
}

impl ScreenIcon {
    /// Returns the SVG file of the icon, as the binary holds it.
    fn file(self) -> &'static [u8] {
        match self {
            Self::Television => include_bytes!(regular_file!("television")),
            Self::MonitorPlay => include_bytes!(regular_file!("monitor-play")),
            Self::FilmStrip => include_bytes!(regular_file!("film-strip")),
            Self::GameController => include_bytes!(regular_file!("game-controller")),
            Self::MusicNotes => include_bytes!(regular_file!("music-notes")),
            Self::VideoCamera => include_bytes!(regular_file!("video-camera")),
            Self::Desktop => include_bytes!(regular_file!("desktop")),
            Self::Play => include_bytes!(regular_file!("play")),
            Self::BatteryCharging => include_bytes!(regular_file!("battery-charging")),
            Self::ArrowsLeftRight => include_bytes!(regular_file!("arrows-left-right")),
            Self::CaretUp => include_bytes!(regular_file!("caret-up")),
            Self::List => include_bytes!(regular_file!("list")),
        }
    }

    /// Returns the handle by which iced draws the icon. It borrows the built-in file, so making
    /// one copies nothing.
    pub fn handle(self) -> svg::Handle {
        svg::Handle::from_memory(self.file())
    }
}
