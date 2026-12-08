//! The names of the Touch's physical keys, which an edit of a key's assignment takes.

use std::fmt;

include!(concat!(env!("OUT_DIR"), "/touch_keys.rs"));

/// The name of a physical key of the Touch as its configuration gives it in `ButtonKey`, such as
/// `VolumeUp`. Only the names of the Touch's keys make one, so an edit cannot name a key the
/// remote does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyName(&'static str);

impl KeyName {
    /// Returns the key named `name`, or `None` when the Touch has no physical key of that name.
    #[must_use]
    pub fn of(name: &str) -> Option<Self> {
        TOUCH_KEY_NAMES
            .iter()
            .find(|known| **known == name)
            .map(|known| Self(known))
    }

    /// Returns the name, as `ButtonKey` gives it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for KeyName {
    /// Writes the name as `ButtonKey` gives it.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key of the Touch has a name, and a name the Touch has no key for, such as the enter key
    /// of a number pad, has none.
    #[test]
    fn names_only_the_keys_of_the_touch() {
        assert_eq!(
            KeyName::of("VolumeUp").map(KeyName::as_str),
            Some("VolumeUp")
        );
        assert_eq!(KeyName::of("NumberEnter"), None);
        assert_eq!(KeyName::of(""), None);
    }
}
