//! Which key of the Touch's picture a button of the configuration names.
//!
//! The configuration names a physical key by its `ButtonKey`, such as `VolumeMute`, and the
//! picture names it by its `id` in `model/touch/renders/buttons.json`, such as `mute`. Every key
//! of `buttons.json` also carries its `ButtonKey` as `name`, which `Key.name` in
//! `model/touch/layout.py` holds, so [`touch_key`] looks the key up by that name.
//!
//! Only a key of the remote has a place in the picture. A touch screen button and a gesture are
//! drawn nowhere, so [`touch_key`] returns `None` for them by their kind, whatever their name. A key
//! name the picture does not have, such as a key of another Harmony remote, also has no place. The
//! detail column still lists every one of them.

use mcharmony_config::Button;

use crate::picture::Picture;

/// A key of the Touch's picture, named by its `id` in `model/touch/renders/buttons.json`, which
/// also names its layer files and its focus ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TouchKey(pub &'static str);

/// Returns the key of the Touch's picture that `button` names, or `None` for a touch screen
/// button, a gesture, and a key the picture does not have.
#[must_use]
pub fn touch_key(button: &Button) -> Option<TouchKey> {
    let Button::Key(name) = button else {
        return None;
    };
    Picture::HarmonyTouch.key_named(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcharmony_config::ScreenPage;
    use mcharmony_protocol::fixtures::{TOUCH_GESTURE_NAMES, TOUCH_KEY_NAMES};

    /// Every key the measured Touch's configuration names has a place in the picture.
    #[test]
    fn places_every_key_of_the_measured_configuration() {
        let unplaced: Vec<_> = TOUCH_KEY_NAMES
            .into_iter()
            .filter(|name| touch_key(&Button::Key((*name).to_owned())).is_none())
            .collect();
        assert_eq!(unplaced, [] as [&str; 0]);
    }

    /// Gestures and touch screen buttons have no key in the picture, even where a name matches a
    /// key's.
    #[test]
    fn places_no_gesture_and_no_screen_button() {
        for name in TOUCH_GESTURE_NAMES.into_iter().chain(["VolumeUp"]) {
            assert_eq!(touch_key(&Button::Gesture(name.to_owned())), None);
        }
        let screen = Button::Screen {
            label: Some("VolumeUp".to_owned()),
            position: Some(0),
            page: ScreenPage::Commands,
            removed: false,
        };
        assert_eq!(touch_key(&screen), None);
    }
}
