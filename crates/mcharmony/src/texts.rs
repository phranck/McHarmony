//! Every text the window shows, in English and German.
//!
//! Each language is one value of [`Texts`], so a table that lacks a text does not compile.

/// The app's name, the same in every language.
const APP_NAME: &str = "McHarmony";

/// The name of the remote McHarmony programs, the same in every language.
const REMOTE_NAME: &str = "Harmony Touch";

/// The name of a backup file's type in the open and save panels, the same in every language.
const BACKUP_FILE_TYPE: &str = "McHarmony Backup";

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
    /// Shown in place of the remote's state while its configuration is being read.
    pub reading_configuration: &'static str,
    /// Shown in the top bar when the configuration could not be read from the remote, or what it
    /// sent could not be understood.
    pub remote_read_failed: &'static str,
    /// Shown in the top bar when the read could not clear the developer flag, so the remote may
    /// stay in developer mode until a later read clears it.
    pub developer_flag_may_be_set: &'static str,
    /// Shown when the system gives no access to USB devices, so no remote can be looked for.
    pub usb_unavailable: &'static str,
    /// Label in front of a model name: the connected remote's in the header, and a device's in its
    /// detail.
    pub model_label: &'static str,
    /// Label in front of the remote's firmware version.
    pub firmware_label: &'static str,
    /// The button in the top bar that opens a backup file.
    pub open_backup: &'static str,
    /// The button in the top bar that saves the shown configuration as a backup file.
    pub save_backup: &'static str,
    /// Label in the top bar in front of the name of the opened backup file.
    pub backup_label: &'static str,
    /// Shown in the top bar when a chosen file is no backup or cannot be read.
    pub backup_open_failed: &'static str,
    /// Shown in the top bar when a file is a backup but the configuration it holds cannot be
    /// read.
    pub backup_configuration_unreadable: &'static str,
    /// Shown in the top bar when a backup file could not be written.
    pub backup_save_failed: &'static str,
    /// Name the save panel suggests for a new backup file, before its extension.
    pub backup_file_name: &'static str,
    /// Name of the file type in the open and save panels, which offer only backup files.
    pub backup_file_type: &'static str,
    /// Shown in the sidebar while there is no configuration to show.
    pub no_configuration: &'static str,
    /// Title of the sidebar section with the devices, and of the detail section with the devices
    /// an activity uses.
    pub devices_title: &'static str,
    /// Title of the sidebar section with the activities.
    pub activities_title: &'static str,
    /// Shown in the sidebar's device section when the configuration holds no device.
    pub no_devices: &'static str,
    /// Shown in the sidebar's activity section when the configuration holds no activity.
    pub no_activities: &'static str,
    /// Title of the detail section that describes a device.
    pub device_title: &'static str,
    /// Label in front of a device's manufacturer.
    pub manufacturer_label: &'static str,
    /// Label in front of the kind of a device, such as television.
    pub kind_label: &'static str,
    /// Title of the detail section with a device's commands.
    pub commands_title: &'static str,
    /// Shown in the commands section of a device without commands.
    pub no_commands: &'static str,
    /// Shown in the devices section of an activity that uses no device.
    pub no_activity_devices: &'static str,
    /// Title of the detail section with the physical keys and what they do.
    pub keys_title: &'static str,
    /// Title of the detail section with the buttons on the touch screen and what they do.
    pub screen_title: &'static str,
    /// Title of the detail section with the gestures on the touch screen and what they do.
    pub gestures_title: &'static str,
    /// Label in front of what a long press does.
    pub long_press_label: &'static str,
    /// Label in front of what a double press does.
    pub double_press_label: &'static str,
    /// Label in front of a function of the remote itself that a button runs, such as `Numpad`.
    pub remote_function_label: &'static str,
    /// Stands for a device that a button refers to but the configuration does not hold.
    pub unknown_device: &'static str,
    /// Describes a press whose action is of a kind McHarmony does not know.
    pub unknown_action: &'static str,
    /// Stands for the name of a device whose name the configuration does not give.
    pub unnamed_device: &'static str,
    /// Stands for the name of an activity whose name the configuration does not give.
    pub unnamed_activity: &'static str,
    /// Names a touch screen button that shows an image instead of a label.
    pub image_button: &'static str,
    /// Stands between a label and what follows it, such as `Long press` and the action.
    pub label_separator: &'static str,
    /// Stands between a device's name and the command a button sends to it.
    pub command_separator: &'static str,
    /// Shown in the top bar after the backup's name while the shown configuration has changes
    /// that no backup holds yet.
    pub unsaved: &'static str,
    /// Shown in the top bar when a change to the configuration could not be made.
    pub edit_failed: &'static str,
    /// Shown below the field in which a device or an activity gets a new name.
    pub rename_hint: &'static str,
    /// Label in front of a key's name in the title of the editor of its presses.
    pub key_label: &'static str,
    /// Stands between [`Texts::key_label`] and the key's name in the title of the editor of its
    /// presses.
    pub key_title_separator: &'static str,
    /// Label of the choice for what a press of a key does.
    pub short_press_label: &'static str,
    /// The choice that makes a press of a key do nothing.
    pub nothing_assigned: &'static str,
}

/// The English texts.
pub const ENGLISH: Texts = Texts {
    window_title: APP_NAME,
    no_remote: "No remote is connected.",
    unreadable_remote: "A remote is connected, but it could not be read. Unplug it and plug it in again.",
    reading_configuration: "Reading the configuration…",
    remote_read_failed: "The configuration could not be read from the remote.",
    developer_flag_may_be_set: "The remote may still be in developer mode. Unplug it and plug it in again, so that McHarmony reads it again and turns developer mode off.",
    usb_unavailable: "USB devices cannot be accessed, so McHarmony cannot look for a remote.",
    model_label: "Model",
    firmware_label: "Firmware",
    open_backup: "Open Backup…",
    save_backup: "Save Backup…",
    backup_label: "Backup",
    backup_open_failed: "The file could not be opened as a McHarmony backup.",
    backup_configuration_unreadable: "The backup's configuration could not be read.",
    backup_save_failed: "The backup could not be saved.",
    backup_file_name: REMOTE_NAME,
    backup_file_type: BACKUP_FILE_TYPE,
    no_configuration: "Devices and activities appear here once a remote has been read or a backup has been opened.",
    devices_title: "Devices",
    activities_title: "Activities",
    no_devices: "The configuration holds no devices.",
    no_activities: "The configuration holds no activities.",
    device_title: "Device",
    manufacturer_label: "Manufacturer",
    kind_label: "Type",
    commands_title: "Commands",
    no_commands: "The device has no commands.",
    no_activity_devices: "The activity uses no devices.",
    keys_title: "Keys",
    screen_title: "Touch screen",
    gestures_title: "Gestures",
    long_press_label: "Long press",
    double_press_label: "Double press",
    remote_function_label: "Remote",
    unknown_device: "Unknown device",
    unknown_action: "Unknown action",
    unnamed_device: "Unnamed device",
    unnamed_activity: "Unnamed activity",
    image_button: "Button with an image",
    label_separator: ": ",
    command_separator: " · ",
    unsaved: "Not saved",
    edit_failed: "The change could not be made.",
    rename_hint: "Return keeps the new name, Esc discards it.",
    key_label: "Key",
    key_title_separator: " ",
    short_press_label: "Press",
    nothing_assigned: "Nothing",
};

/// The German texts.
pub const GERMAN: Texts = Texts {
    window_title: APP_NAME,
    no_remote: "Keine Fernbedienung angeschlossen.",
    unreadable_remote: "Eine Fernbedienung ist angeschlossen, konnte aber nicht gelesen werden. Zieh sie ab und steck sie wieder ein.",
    reading_configuration: "Konfiguration wird gelesen…",
    remote_read_failed: "Die Konfiguration konnte nicht von der Fernbedienung gelesen werden.",
    developer_flag_may_be_set: "Die Fernbedienung ist vielleicht noch im Entwicklermodus. Zieh sie ab und steck sie wieder ein, damit McHarmony sie erneut liest und den Entwicklermodus ausschaltet.",
    usb_unavailable: "Auf USB-Geräte kann nicht zugegriffen werden, deshalb kann McHarmony keine Fernbedienung suchen.",
    model_label: "Modell",
    firmware_label: "Firmware",
    open_backup: "Backup öffnen…",
    save_backup: "Backup speichern…",
    backup_label: "Backup",
    backup_open_failed: "Die Datei konnte nicht als McHarmony-Backup geöffnet werden.",
    backup_configuration_unreadable: "Die Konfiguration des Backups konnte nicht gelesen werden.",
    backup_save_failed: "Das Backup konnte nicht gespeichert werden.",
    backup_file_name: REMOTE_NAME,
    backup_file_type: BACKUP_FILE_TYPE,
    no_configuration: "Geräte und Aktivitäten erscheinen hier, sobald eine Fernbedienung gelesen oder ein Backup geöffnet wurde.",
    devices_title: "Geräte",
    activities_title: "Aktivitäten",
    no_devices: "Die Konfiguration enthält keine Geräte.",
    no_activities: "Die Konfiguration enthält keine Aktivitäten.",
    device_title: "Gerät",
    manufacturer_label: "Hersteller",
    kind_label: "Typ",
    commands_title: "Befehle",
    no_commands: "Das Gerät hat keine Befehle.",
    no_activity_devices: "Die Aktivität verwendet keine Geräte.",
    keys_title: "Tasten",
    screen_title: "Touchscreen",
    gestures_title: "Gesten",
    long_press_label: "Langer Druck",
    double_press_label: "Doppelter Druck",
    remote_function_label: "Fernbedienung",
    unknown_device: "Unbekanntes Gerät",
    unknown_action: "Unbekannte Aktion",
    unnamed_device: "Unbenanntes Gerät",
    unnamed_activity: "Unbenannte Aktivität",
    image_button: "Button mit Bild",
    label_separator: ": ",
    command_separator: " · ",
    unsaved: "Nicht gespeichert",
    edit_failed: "Die Änderung konnte nicht vorgenommen werden.",
    rename_hint: "Return übernimmt den neuen Namen, Esc verwirft ihn.",
    key_label: "Taste",
    key_title_separator: " ",
    short_press_label: "Druck",
    nothing_assigned: "Nichts",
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
