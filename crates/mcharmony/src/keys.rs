//! Which key of the Touch's picture a button of the configuration names.
//!
//! The configuration names a physical key by its `ButtonKey`, such as `VolumeMute`, and the
//! picture names it by its `id` in `model/touch/renders/buttons.json`, such as `mute`.
//! [`KEY_NAMES`] pairs the two for every key of the picture. The names are the key codes the
//! Touch's firmware 4.15.330 uses in its own key test, which lays out the same 29 keys.
//!
//! Only a key of the remote has a place in the picture. A touch screen button and a gesture are
//! drawn nowhere, so [`touch_key`] returns `None` for them by their kind, whatever their name. A key
//! name the table does not hold, such as a key of another Harmony remote, also has no place. The
//! detail column still lists every one of them.

use mcharmony_config::Button;

use crate::picture::TOUCH_KEY_COUNT;

/// A key of the Touch's picture, named by its `id` in `model/touch/renders/buttons.json`, which
/// also names its layer files and its focus ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TouchKey(pub &'static str);

/// Every key of the Touch's picture with the `ButtonKey` the configuration names it by, in the
/// order of `buttons.json`.
///
/// `PowerOffActivity`, `Favorites` and `Home` run fixed functions of the remote. The measured
/// configuration assigns none of them, so they stay unmarked unless a configuration does.
const KEY_NAMES: [(&str, TouchKey); TOUCH_KEY_COUNT] = [
    ("PowerOffActivity", TouchKey("off")),
    ("Rewind", TouchKey("rewind")),
    ("FastForward", TouchKey("fastForward")),
    ("Record", TouchKey("record")),
    ("Stop", TouchKey("stop")),
    ("Play", TouchKey("play")),
    ("Pause", TouchKey("pause")),
    ("Favorites", TouchKey("favorite")),
    ("Home", TouchKey("home")),
    ("Exit", TouchKey("exit")),
    ("Menu", TouchKey("menu")),
    ("VolumeUp", TouchKey("volumeUp")),
    ("VolumeDown", TouchKey("volumeDown")),
    ("ChannelUp", TouchKey("channelUp")),
    ("ChannelDown", TouchKey("channelDown")),
    ("DirectionUp", TouchKey("up")),
    ("DirectionLeft", TouchKey("left")),
    ("DirectionRight", TouchKey("right")),
    ("DirectionDown", TouchKey("down")),
    ("Select", TouchKey("ok")),
    ("VolumeMute", TouchKey("mute")),
    ("PrevChannel", TouchKey("back")),
    ("DVR", TouchKey("dvr")),
    ("Guide", TouchKey("guide")),
    ("Info", TouchKey("info")),
    ("Red", TouchKey("red")),
    ("Green", TouchKey("green")),
    ("Yellow", TouchKey("yellow")),
    ("Blue", TouchKey("blue")),
];

/// Returns the key of the picture that `button` names, or `None` for a touch screen button, a
/// gesture, and a key whose name [`KEY_NAMES`] does not hold.
#[must_use]
pub fn touch_key(button: &Button) -> Option<TouchKey> {
    let Button::Key(name) = button else {
        return None;
    };
    KEY_NAMES
        .iter()
        .find(|(key_name, _)| key_name == name)
        .map(|(_, key)| *key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::Picture;
    use iced::Size;
    use mcharmony_protocol::fixtures::{TOUCH_GESTURE_NAMES, TOUCH_KEY_NAMES};

    /// Returns the key of the picture that the configuration's key `name` names.
    fn key_named(name: &str) -> Option<TouchKey> {
        touch_key(&Button::Key(name.to_owned()))
    }

    /// Every key the measured Touch's configuration names has a place in the picture.
    #[test]
    fn places_every_key_of_the_measured_configuration() {
        let unplaced: Vec<_> = TOUCH_KEY_NAMES
            .into_iter()
            .filter(|name| key_named(name).is_none())
            .collect();
        assert_eq!(unplaced, [] as [&str; 0]);
    }

    /// Keys whose names differ from their picture's id land on the key the firmware's key test
    /// puts there.
    #[test]
    fn places_keys_whose_names_differ_from_the_picture() {
        for (name, key) in [
            ("Select", "ok"),
            ("VolumeMute", "mute"),
            ("PrevChannel", "back"),
            ("DVR", "dvr"),
            ("DirectionUp", "up"),
            ("PowerOffActivity", "off"),
            ("Favorites", "favorite"),
        ] {
            assert_eq!(key_named(name), Some(TouchKey(key)), "{name}");
        }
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
        };
        assert_eq!(touch_key(&screen), None);
    }

    /// Every key of the picture is named once: the table holds as many entries as the picture has
    /// keys, each naming a key the picture has, no two the same key.
    #[test]
    fn names_every_key_of_the_picture_once() {
        let slot = Size::new(f32::MAX, f32::MAX);
        let mut keys: Vec<_> = KEY_NAMES.iter().map(|(_, key)| key.0).collect();
        let missing: Vec<_> = keys
            .iter()
            .filter(|key| {
                Picture::HarmonyTouch
                    .focus_rings(&[TouchKey(key)], slot)
                    .strokes
                    .is_empty()
            })
            .collect();
        assert_eq!(missing, [] as [&&str; 0]);
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), TOUCH_KEY_COUNT);
    }

    /// A key name the Touch does not use has no place.
    #[test]
    fn places_no_unknown_key() {
        assert_eq!(key_named("NumberEnter"), None);
    }
}
