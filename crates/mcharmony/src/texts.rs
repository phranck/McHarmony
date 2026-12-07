//! Every text the window shows, in English and German.
//!
//! Each language is one value of [`Texts`], so a table that lacks a text does not compile.

/// The app's name, the same in every language.
const APP_NAME: &str = "McHarmony";

/// Primary language subtag of German in a locale such as `de-DE` or `de_AT`.
const GERMAN_SUBTAG: &str = "de";

/// Characters that separate a locale's primary language subtag from the rest.
const LOCALE_SEPARATORS: [char; 3] = ['-', '_', '.'];

/// The languages the interface comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// English, the fallback for every system language other than German.
    English,
    /// German, chosen for every locale whose language is `de`.
    German,
}

impl Language {
    /// Chooses the language for a system locale such as `de-DE`, `en_US` or `de_AT.UTF-8`.
    ///
    /// Returns [`Language::German`] when the locale's language subtag is `de`, in any case, and
    /// [`Language::English`] for every other locale and when no locale is known.
    #[must_use]
    pub fn from_locale(locale: Option<&str>) -> Self {
        let subtag = locale
            .and_then(|locale| locale.split(LOCALE_SEPARATORS).next())
            .unwrap_or_default();
        if subtag.eq_ignore_ascii_case(GERMAN_SUBTAG) {
            Self::German
        } else {
            Self::English
        }
    }

    /// Chooses the language from the system's locale.
    #[must_use]
    pub fn system() -> Self {
        Self::from_locale(sys_locale::get_locale().as_deref())
    }

    /// Returns the texts of this language.
    #[must_use]
    pub const fn texts(self) -> &'static Texts {
        match self {
            Self::English => &ENGLISH,
            Self::German => &GERMAN,
        }
    }
}

/// The texts of the window in one language.
#[derive(Debug)]
pub struct Texts {
    /// The window's title.
    pub window_title: &'static str,
    /// Shown while no Harmony Touch is connected.
    pub no_remote: &'static str,
    /// Shown when a Harmony Touch is connected but did not answer the handshake or the read of
    /// its system information.
    pub unreadable_remote: &'static str,
    /// Shown when the system gives no access to USB devices, so no remote can be looked for.
    pub usb_unavailable: &'static str,
    /// Label in front of the remote's model name.
    pub model_label: &'static str,
    /// Label in front of the remote's firmware version.
    pub firmware_label: &'static str,
}

/// The English texts.
pub const ENGLISH: Texts = Texts {
    window_title: APP_NAME,
    no_remote: "No remote is connected.",
    unreadable_remote: "A remote is connected, but it could not be read. Unplug it and plug it in again.",
    usb_unavailable: "USB devices cannot be accessed, so McHarmony cannot look for a remote.",
    model_label: "Model",
    firmware_label: "Firmware",
};

/// The German texts.
pub const GERMAN: Texts = Texts {
    window_title: APP_NAME,
    no_remote: "Keine Fernbedienung angeschlossen.",
    unreadable_remote: "Eine Fernbedienung ist angeschlossen, konnte aber nicht gelesen werden. Zieh sie ab und steck sie wieder ein.",
    usb_unavailable: "Auf USB-Geräte kann nicht zugegriffen werden, deshalb kann McHarmony keine Fernbedienung suchen.",
    model_label: "Modell",
    firmware_label: "Firmware",
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Every locale whose language subtag is `de`, in any case and with any region, is German.
    #[test]
    fn chooses_german_for_every_german_locale() {
        for locale in ["de", "de-DE", "de_AT", "DE-ch", "de_DE.UTF-8"] {
            assert_eq!(
                Language::from_locale(Some(locale)),
                Language::German,
                "{locale}"
            );
        }
    }

    /// Every other locale, a subtag that only starts with `de`, and no locale at all give English.
    #[test]
    fn falls_back_to_english() {
        for locale in [Some("en-US"), Some("fr-FR"), Some("dex"), Some(""), None] {
            assert_eq!(
                Language::from_locale(locale),
                Language::English,
                "{locale:?}"
            );
        }
    }
}
