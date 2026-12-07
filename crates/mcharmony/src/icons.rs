//! The window's icons: Phosphor Icons in the duotone weight, built into the binary.
//!
//! The files come from Phosphor's repository (`phosphor-icons/core`, `assets/duotone`) and are
//! under the MIT License, which `assets/icons/phosphor/LICENSE` holds. Each file draws its shapes
//! in one color and its secondary layer at the opacity the file sets, so a tint keeps the duotone
//! look.

use iced::widget::svg;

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
}

impl Icon {
    /// Returns the SVG file of the icon, as the binary holds it.
    fn file(self) -> &'static [u8] {
        match self {
            Self::Devices => include_bytes!("../assets/icons/phosphor/devices-duotone.svg"),
            Self::Play => include_bytes!("../assets/icons/phosphor/play-duotone.svg"),
            Self::Info => include_bytes!("../assets/icons/phosphor/info-duotone.svg"),
            Self::ListBullets => {
                include_bytes!("../assets/icons/phosphor/list-bullets-duotone.svg")
            }
            Self::Keyboard => include_bytes!("../assets/icons/phosphor/keyboard-duotone.svg"),
            Self::HandTap => include_bytes!("../assets/icons/phosphor/hand-tap-duotone.svg"),
            Self::HandSwipeRight => {
                include_bytes!("../assets/icons/phosphor/hand-swipe-right-duotone.svg")
            }
        }
    }

    /// Returns the handle by which iced draws the icon. It borrows the built-in file, so making
    /// one copies nothing.
    pub fn handle(self) -> svg::Handle {
        svg::Handle::from_memory(self.file())
    }
}
