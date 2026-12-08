//! The window's icons: Phosphor Icons in the duotone weight, built into the binary.
//!
//! The files come from Phosphor's repository (`phosphor-icons/core`, `assets/duotone`) and are
//! under the MIT License, which `assets/icons/phosphor/LICENSE` holds. Each file draws its shapes
//! in one color and its secondary layer at the opacity the file sets, so a tint keeps the duotone
//! look.

use iced::widget::svg;

/// Expands to the path of the duotone file of the Phosphor icon `$name`, such as `devices`,
/// relative to this source file. The folder and the weight's file suffix are written here once,
/// and every icon file goes through it.
macro_rules! duotone_file {
    ($name:literal) => {
        concat!("../assets/icons/phosphor/", $name, "-duotone.svg")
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
    /// `pencil-simple`: a pencil, for renaming a device or an activity.
    Pencil,
    /// `check`: a check mark, for keeping a new name.
    Check,
    /// `x`: a cross, for discarding a new name and for closing the editor of a key.
    Close,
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
            Self::Pencil => include_bytes!(duotone_file!("pencil-simple")),
            Self::Check => include_bytes!(duotone_file!("check")),
            Self::Close => include_bytes!(duotone_file!("x")),
        }
    }

    /// Returns the handle by which iced draws the icon. It borrows the built-in file, so making
    /// one copies nothing.
    pub fn handle(self) -> svg::Handle {
        svg::Handle::from_memory(self.file())
    }
}
