//! Reading the remote's configuration files over the hlapi channel.
//!
//! The steps follow `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, section "Reading the
//! configuration". The firmware answers a file request only while the developer flag
//! [`FLAG_PATH`] is set, and otherwise refuses it with the status code `594`. A read therefore
//! sets the flag, reads the files and clears the flag again.
//!
//! Once a read has tried to set the flag, it clears it on every path, an error, a cancel and a
//! panic included, and reads it back to confirm. The clear always runs in a new session that
//! first drops every report still waiting. A read that failed can leave data packets behind,
//! which would otherwise pass for the clear's answers. [`reset_developer_flag`] runs the same
//! clear on its own.
//!
//! A file request only reads. The firmware's handler answers `get` with the file and leaves
//! writing to `put`, which this module never sends.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use crate::capture::mask;
use crate::error::Error;
use crate::hid::HidTransport;
use crate::hlapi::{self, RESULT_KEY, check_success, form_of, parse_answer, without_padding};
use crate::session::{ANSWER_TIMEOUT, BurstEnd, Session};
use crate::transport::Transport;
use crate::{HidApi, open_touch};

/// The hlapi request that reads one file, before its parameters. The firmware registers its
/// handler as `connect.jsonfiletransfer?get`.
const FILE_REQUEST: &str = "vnd.logitech.connect/vnd.logitech.jsonfiletransfer?get";

/// The parameter of [`FILE_REQUEST`] that names the directory the file lies in.
const PATH_PARAMETER: &str = "path";

/// The parameter of [`FILE_REQUEST`] that names the file.
const FILE_PARAMETER: &str = "file";

/// The directory of the configuration files, as [`PATH_PARAMETER`] names it. The firmware keeps
/// them in `/data/resources`.
pub(crate) const RESOURCES_PATH: &str = "resources";

/// The file that lists every resource of the configuration.
pub(crate) const INDEX_FILE: &str = "index.json";

/// The developer flag. While it holds [`FLAG_SET`], the firmware answers file requests.
pub(crate) const FLAG_PATH: &str = "/tde/enable";

/// What a read writes to [`FLAG_PATH`] before the first file request: the text `1`, as Freebeam
/// writes it.
const FLAG_SET: &str = "1";

/// What a read writes to [`FLAG_PATH`] after the last file request: the text `0`, as Freebeam
/// writes it. It is also the only value the confirming read accepts.
const FLAG_CLEARED: &str = "0";

/// The key of a resource's type in an entry of `index.json`.
const TYPE_KEY: &str = "type";

/// The type of a JSON resource in `index.json`.
const JSON_TYPE: &str = "application/json";

/// What the file name of a JSON resource adds to the resource's name in `index.json`.
const JSON_EXTENSION: &str = ".json";

/// The type of an image in `index.json`. The firmware 4.15.330 names a file only for this type and
/// [`JSON_TYPE`], so a read leaves a resource of any other type out.
const IMAGE_TYPE: &str = "image/png";

/// What the file name of an image adds to the resource's name in `index.json`. The firmware's
/// resource manager stores an [`IMAGE_TYPE`] resource under its name with this extension.
pub(crate) const IMAGE_EXTENSION: &str = ".png";

/// The eight bytes every PNG file starts with.
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The last twelve bytes of every PNG file: the `IEND` chunk, with its length 0, its type and its
/// checksum.
const PNG_END: &[u8] = b"\0\0\0\0IEND\xaeB`\x82";

/// One configuration file as the remote sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationFile {
    /// The name the file was requested under, such as `index.json` or `ActivityList.json`. It may
    /// hold an id of the account or of a device.
    pub name: String,
    /// The file's text, exactly as the remote's answer carries it in [`RESULT_KEY`].
    pub content: String,
}

/// One image of the configuration as the remote sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationImage {
    /// The name the image was requested under: its name in `index.json` with
    /// [`IMAGE_EXTENSION`]. It may hold the account id or a station id.
    pub name: String,
    /// The PNG file, byte for byte.
    pub content: Vec<u8>,
}

/// Everything a read of the configuration brings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteConfiguration {
    /// `index.json` first, then every JSON resource it lists, in the order of their names.
    pub files: Vec<ConfigurationFile>,
    /// Every image `index.json` lists, in the order of their names.
    pub images: Vec<ConfigurationImage>,
}

/// The remote's answer to the request for one image, kept to find out how the remote encodes an
/// image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageAnswer {
    /// The name the image was requested under: its name in `index.json` with
    /// [`IMAGE_EXTENSION`]. It may hold the account id or a station id.
    pub name: String,
    /// The whole answer, `Response,` included, byte for byte as it arrived and not parsed.
    pub answer: Vec<u8>,
}

/// What went wrong while reading the configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigurationError {
    /// Talking to the remote failed. When this happens after the flag was set, the flag has been
    /// cleared and confirmed.
    #[error(transparent)]
    Protocol(#[from] Error),

    /// The read was cancelled. When the flag was set, it has been cleared and confirmed.
    #[error("the read was cancelled")]
    Cancelled,

    /// `index.json` is not an object whose values are JSON texts.
    #[error("index.json is not an object of resources")]
    InvalidIndex,

    /// An answer carries its [`RESULT_KEY`] in another form than text.
    #[error("an answer carries its result as {form}, not as text")]
    UnexpectedResult {
        /// The form the result has, as [`form_of`] names it.
        form: &'static str,
    },

    /// An image did not arrive as a complete PNG: its result holds a character that is no byte,
    /// or the bytes lack the PNG signature or the closing `IEND` chunk.
    #[error("the image {name} did not arrive as a complete PNG")]
    InvalidImage {
        /// The image's file name, masked as [`mask`] masks it, because it may hold the account id.
        name: String,
    },

    /// Clearing the flag or reading it back failed, so the flag may still be set.
    #[error("clearing {FLAG_PATH} failed, so it may still be set: {0}")]
    ClearFailed(#[source] Error),

    /// The flag holds another value than [`FLAG_CLEARED`] after it was cleared.
    #[error("{FLAG_PATH} holds {value:?} after it was cleared")]
    FlagStillSet {
        /// The value the flag holds, as [`flag_text`] reads it.
        value: String,
    },
}

/// Opens the first Harmony Touch in `api`'s device list and reads its configuration: `index.json`,
/// every JSON resource it lists and every image it lists, as [`RemoteConfiguration`] orders them.
///
/// Sets the developer flag [`FLAG_PATH`] for the read and clears it afterwards, as the module
/// documentation describes. `cancel` stops the read before the next file. `progress` receives
/// one line per step for the console, with every part that may name the account or the remote
/// masked.
///
/// # Errors
///
/// Returns [`ConfigurationError::Protocol`] with every error of opening the device, the handshake,
/// `/sys/sysinfo`, the flag and the file requests, and the other variants of
/// [`ConfigurationError`] as they describe. [`ConfigurationError::ClearFailed`] and
/// [`ConfigurationError::FlagStillSet`] mean the flag may still be set, and they take precedence
/// over an earlier error, which `progress` has then received.
///
/// # Panics
///
/// Resumes a panic of the read, `progress` included, once the flag has been cleared. When the
/// clear fails after such a panic, it returns the clear's error instead.
pub fn read_configuration(
    api: &HidApi,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<RemoteConfiguration, ConfigurationError> {
    let (mut session, _) = open_touch(api)?;
    read_with_flag(&mut session, cancel, progress)
}

/// Opens the first Harmony Touch in `api`'s device list, reads `index.json` and requests the
/// first image it lists, in the order of the names, and returns the remote's answer to that
/// request unparsed. It returns `None` when `index.json` lists no image.
///
/// Sets and clears the developer flag [`FLAG_PATH`] exactly as [`read_configuration`] does, and
/// sends nothing else but the handshake, `/sys/sysinfo` and the two file requests. `cancel` and
/// `progress` work as there.
///
/// # Errors
///
/// As [`read_configuration`], without [`ConfigurationError::InvalidImage`], because the answer
/// is not checked.
///
/// # Panics
///
/// As [`read_configuration`].
pub fn capture_image_answer(
    api: &HidApi,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<Option<ImageAnswer>, ConfigurationError> {
    let (mut session, _) = open_touch(api)?;
    with_flag(&mut session, cancel, progress, request_first_image)
}

/// Opens the first Harmony Touch in `api`'s device list, clears the developer flag
/// [`FLAG_PATH`] in a new session, as [`clear_in_new_session`] describes, and returns the value
/// the flag held before. It sends nothing but the handshake, the reads of the flag and the write
/// of [`FLAG_CLEARED`]. `progress` receives one line per step for the console.
///
/// # Errors
///
/// Returns [`ConfigurationError::ClearFailed`] when the device cannot be opened, and the errors of
/// [`clear_in_new_session`].
pub fn reset_developer_flag(
    api: &HidApi,
    mut progress: impl FnMut(&str),
) -> Result<String, ConfigurationError> {
    let transport = HidTransport::open(api).map_err(ConfigurationError::ClearFailed)?;
    clear_in_new_session(&mut Session::before_handshake(transport), &mut progress)
}

/// Reads the configuration on a connected `session`, as [`read_configuration`] describes.
///
/// # Errors
///
/// As [`read_configuration`].
///
/// # Panics
///
/// As [`read_configuration`].
fn read_with_flag<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<RemoteConfiguration, ConfigurationError> {
    with_flag(session, cancel, progress, read_files)
}

/// Runs `read` on a connected `session` while the developer flag is set, and clears the flag
/// afterwards, as the module documentation describes. This is the only place that sets the flag.
///
/// Reads [`FLAG_PATH`] first and writes nothing when that fails or `cancel` is already set. The
/// part that sets the flag and runs `read` runs under [`panic::catch_unwind`], so that the clear
/// also runs after a panic.
///
/// # Errors
///
/// As [`read_configuration`], with the errors of `read` in place of those of the file requests.
///
/// # Panics
///
/// As [`read_configuration`].
fn with_flag<T: Transport, Progress: FnMut(&str), Read>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    mut progress: Progress,
    read: impl FnOnce(&mut Session<T>, &AtomicBool, &mut Progress) -> Result<Read, ConfigurationError>,
) -> Result<Read, ConfigurationError> {
    let before = session.read_file(FLAG_PATH)?;
    progress(&format!("{FLAG_PATH} holds {:?}", flag_text(&before)));
    stop_when_cancelled(cancel)?;
    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        let result =
            set_flag(session, &mut progress).and_then(|()| read(session, cancel, &mut progress));
        if let Err(error) = &result {
            progress(&format!("the read stopped: {error}"));
        }
        result
    }));
    clear_in_new_session(session, &mut progress)?;
    result.unwrap_or_else(|payload| panic::resume_unwind(payload))
}

/// Writes [`FLAG_SET`] to [`FLAG_PATH`].
///
/// # Errors
///
/// Returns [`ConfigurationError::Protocol`] when the write fails.
fn set_flag<T: Transport>(
    session: &mut Session<T>,
    progress: &mut impl FnMut(&str),
) -> Result<(), ConfigurationError> {
    session.write_file(
        FLAG_PATH,
        FLAG_SET.as_bytes(),
        BurstEnd::Plain,
        ANSWER_TIMEOUT,
    )?;
    progress(&format!("{FLAG_PATH} set"));
    Ok(())
}

/// Reads `index.json`, returns it with the resources it lists, and reports how many of each type
/// it lists.
///
/// # Errors
///
/// Returns the errors of [`read_file`] and [`Resources::listed_in`].
fn read_index<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(&str),
) -> Result<(ConfigurationFile, Resources), ConfigurationError> {
    let index = read_file(session, cancel, INDEX_FILE)?;
    let resources = Resources::listed_in(&index.content)?;
    progress(&format!(
        "{INDEX_FILE} lists {} JSON resources and {} images",
        resources.json_files.len(),
        resources.image_files.len()
    ));
    Ok((index, resources))
}

/// Reads `index.json`, then requests the first image it lists, checking `cancel` before each
/// request, and returns the image's answer as it arrived, or `None` when `index.json` lists no
/// image.
///
/// # Errors
///
/// Returns [`ConfigurationError::Cancelled`] once `cancel` is set, the errors of [`read_index`],
/// and [`ConfigurationError::Protocol`] with the errors of [`request_file`].
fn request_first_image<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(&str),
) -> Result<Option<ImageAnswer>, ConfigurationError> {
    let (_, resources) = read_index(session, cancel, progress)?;
    let Some(name) = resources.image_files.into_iter().next() else {
        return Ok(None);
    };
    stop_when_cancelled(cancel)?;
    let answer = request_file(session, &name)?;
    progress(&size_line(&name, answer.len()));
    Ok(Some(ImageAnswer { name, answer }))
}

/// Reads `index.json`, every JSON resource it lists and then every image it lists, checking
/// `cancel` before each file.
///
/// # Errors
///
/// Returns [`ConfigurationError::Cancelled`] once `cancel` is set, and the errors of
/// [`read_index`], [`read_file`] and [`read_image`].
fn read_files<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(&str),
) -> Result<RemoteConfiguration, ConfigurationError> {
    let (index, resources) = read_index(session, cancel, progress)?;
    let mut files = vec![index];
    for name in resources.json_files {
        let file = read_file(session, cancel, &name)?;
        progress(&size_line(&file.name, file.content.len()));
        files.push(file);
    }
    let mut images = Vec::new();
    for name in resources.image_files {
        let image = read_image(session, cancel, &name)?;
        progress(&size_line(&image.name, image.content.len()));
        images.push(image);
    }
    Ok(RemoteConfiguration { files, images })
}

/// Returns the progress line that names a file that arrived and its `size` in bytes, with the
/// file's `name` masked, because it may hold an id.
fn size_line(name: &str, size: usize) -> String {
    format!("{}: {size} bytes", mask(name))
}

/// Requests `name` unless `cancel` is set, and returns the file the answer carries as text. Bytes
/// of the answer that are not UTF-8 become replacement characters.
///
/// # Errors
///
/// As [`read_result`].
fn read_file<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    name: &str,
) -> Result<ConfigurationFile, ConfigurationError> {
    let content = read_result(session, cancel, name, |answer| {
        String::from_utf8_lossy(answer).into_owned()
    })?;
    Ok(ConfigurationFile {
        name: name.to_owned(),
        content,
    })
}

/// Requests the image `name` unless `cancel` is set, and returns its bytes.
///
/// The answer carries the image as a JSON text in [`RESULT_KEY`]. The answer's bytes are read as
/// [`byte_text`] reads them, so that each byte of the text, and each escape `\u00XX`, gives back
/// one byte of the image.
///
/// # Errors
///
/// Returns the errors of [`read_result`], and [`ConfigurationError::InvalidImage`] when the text
/// holds a character beyond `U+00FF` or the bytes are not a complete PNG, as
/// [`is_complete_png`] checks it.
fn read_image<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    name: &str,
) -> Result<ConfigurationImage, ConfigurationError> {
    let text = read_result(session, cancel, name, byte_text)?;
    text.chars()
        .map(|character| u8::try_from(character).ok())
        .collect::<Option<Vec<u8>>>()
        .filter(|content| is_complete_png(content))
        .map(|content| ConfigurationImage {
            name: name.to_owned(),
            content,
        })
        .ok_or_else(|| ConfigurationError::InvalidImage { name: mask(name) })
}

/// Requests `name` in [`RESOURCES_PATH`] unless `cancel` is set, turns the answer's bytes into
/// text with `as_text`, and returns the text the answer carries in [`RESULT_KEY`].
///
/// # Errors
///
/// Returns [`ConfigurationError::Cancelled`] when `cancel` is set,
/// [`ConfigurationError::Protocol`] with the errors of [`request_file`], [`parse_answer`] and
/// [`check_success`], and [`ConfigurationError::UnexpectedResult`] when the result is not text.
fn read_result<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    name: &str,
    as_text: fn(&[u8]) -> String,
) -> Result<String, ConfigurationError> {
    stop_when_cancelled(cancel)?;
    let answer = parse_answer(&as_text(&request_file(session, name)?))?;
    check_success(&answer)?;
    match answer.get(RESULT_KEY) {
        Some(Value::String(content)) => Ok(content.clone()),
        other => Err(ConfigurationError::UnexpectedResult {
            form: form_of(other),
        }),
    }
}

/// Returns `bytes` as text with one character per byte, the character with the byte's number, so
/// that bytes which are not UTF-8 survive the JSON parser and come back with `u8::try_from`.
fn byte_text(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

/// Returns whether `bytes` start with [`PNG_SIGNATURE`] and end with [`PNG_END`], so that an image
/// whose bytes were changed on the way or cut off is not taken for the remote's file.
fn is_complete_png(bytes: &[u8]) -> bool {
    bytes.starts_with(PNG_SIGNATURE) && bytes.ends_with(PNG_END)
}

/// Checks whether the read may go on.
///
/// # Errors
///
/// Returns [`ConfigurationError::Cancelled`] when `cancel` is set, which happens when the person
/// stops the tool, and nothing otherwise.
fn stop_when_cancelled(cancel: &AtomicBool) -> Result<(), ConfigurationError> {
    if cancel.load(Ordering::SeqCst) {
        Err(ConfigurationError::Cancelled)
    } else {
        Ok(())
    }
}

/// Returns the progress line that says how many waiting reports the new session for the clear
/// dropped.
fn dropped_reports_line(dropped: usize) -> String {
    format!("new session for the clear, {dropped} pending reports dropped")
}

/// Starts `session` anew, reads [`FLAG_PATH`], writes [`FLAG_CLEARED`] to it, reads it back to
/// confirm it, and returns the value the flag held before, as [`flag_text`] reads it.
///
/// [`Session::restart`] drops every report still waiting before the handshake, so that packets a
/// failed exchange left behind cannot pass for an answer. `progress` receives how many reports
/// were dropped and the flag's value before and after, but only once every step of the clear has
/// run or failed, so that a `progress` that panics can never skip the write of [`FLAG_CLEARED`].
///
/// # Errors
///
/// Returns [`ConfigurationError::ClearFailed`] when the restart, a read or the write fails, and
/// the error of [`confirm_cleared`].
fn clear_in_new_session<T: Transport>(
    session: &mut Session<T>,
    progress: &mut impl FnMut(&str),
) -> Result<String, ConfigurationError> {
    let mut lines = Vec::new();
    let cleared = clear(session, &mut lines);
    for line in &lines {
        progress(line);
    }
    cleared
}

/// Runs the steps of [`clear_in_new_session`] without calling anything outside the protocol, and
/// adds a progress line to `lines` for each step that succeeded.
///
/// # Errors
///
/// As [`clear_in_new_session`].
fn clear<T: Transport>(
    session: &mut Session<T>,
    lines: &mut Vec<String>,
) -> Result<String, ConfigurationError> {
    let dropped = session.restart().map_err(ConfigurationError::ClearFailed)?;
    lines.push(dropped_reports_line(dropped));
    let before = session
        .read_file(FLAG_PATH)
        .map_err(ConfigurationError::ClearFailed)?;
    let before = flag_text(&before);
    lines.push(format!("{FLAG_PATH} holds {before:?} before the clear"));
    let after = session
        .write_file(
            FLAG_PATH,
            FLAG_CLEARED.as_bytes(),
            BurstEnd::Plain,
            ANSWER_TIMEOUT,
        )
        .and_then(|()| session.read_file(FLAG_PATH))
        .map_err(ConfigurationError::ClearFailed)?;
    confirm_cleared(&after)?;
    lines.push(format!(
        "{FLAG_PATH} holds {FLAG_CLEARED:?} after the clear"
    ));
    Ok(before)
}

/// The file names of the resources `index.json` lists, by type.
#[derive(Debug, Default, PartialEq, Eq)]
struct Resources {
    /// The resources of [`JSON_TYPE`], each with [`JSON_EXTENSION`], in the order of their names.
    json_files: Vec<String>,
    /// The resources of [`IMAGE_TYPE`], each with [`IMAGE_EXTENSION`], in the order of their
    /// names.
    image_files: Vec<String>,
}

impl Resources {
    /// Returns the file names of the resources `index` lists.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationError::InvalidIndex`] when `index` is not a JSON object whose
    /// values are JSON texts.
    fn listed_in(index: &str) -> Result<Self, ConfigurationError> {
        let Ok(Value::Object(entries)) = serde_json::from_str(index) else {
            return Err(ConfigurationError::InvalidIndex);
        };
        let mut resources = Self::default();
        for (name, entry) in &entries {
            let entry: Value = entry
                .as_str()
                .and_then(|text| serde_json::from_str(text).ok())
                .ok_or(ConfigurationError::InvalidIndex)?;
            match entry.get(TYPE_KEY).and_then(Value::as_str) {
                Some(JSON_TYPE) => resources.json_files.push(format!("{name}{JSON_EXTENSION}")),
                Some(IMAGE_TYPE) => resources
                    .image_files
                    .push(format!("{name}{IMAGE_EXTENSION}")),
                _ => {}
            }
        }
        Ok(resources)
    }
}

/// Checks that the flag `value` read back is [`FLAG_CLEARED`].
///
/// # Errors
///
/// Returns [`ConfigurationError::FlagStillSet`] with the value otherwise.
fn confirm_cleared(value: &[u8]) -> Result<(), ConfigurationError> {
    let value = flag_text(value);
    if value == FLAG_CLEARED {
        Ok(())
    } else {
        Err(ConfigurationError::FlagStillSet { value })
    }
}

/// Returns the flag `value` as text, without the padding [`without_padding`] removes.
fn flag_text(value: &[u8]) -> String {
    without_padding(&String::from_utf8_lossy(value)).to_owned()
}

/// Returns the text of the hlapi request that reads `file` from the directory `path`.
pub(crate) fn file_request(path: &str, file: &str) -> String {
    format!("{FILE_REQUEST}&{PATH_PARAMETER}={path}&{FILE_PARAMETER}={file}")
}

/// Asks the remote for `file` in [`RESOURCES_PATH`] and returns its answer, unparsed and byte for
/// byte as it arrived.
///
/// # Errors
///
/// Returns the errors of [`hlapi::exchange_bytes`].
pub(crate) fn request_file<T: Transport>(
    session: &mut Session<T>,
    file: &str,
) -> Result<Vec<u8>, Error> {
    hlapi::exchange_bytes(
        session,
        &file_request(RESOURCES_PATH, file),
        BurstEnd::Plain,
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::capture::MASK;
    use crate::fake::FakeRemote;
    use crate::fixtures::{
        TOUCH_INDEX, TOUCH_INDEX_IMAGE_COUNT, TOUCH_INDEX_JSON_FILES, TOUCH_PRODUCTION_MODE_ANSWER,
    };
    use crate::frame::{
        self, COMMAND_OFFSET, Command, READ_MODE, RefusalCode, SERVICE, WRITE_MODE,
        decode_parameters,
    };
    use crate::hlapi::{ERROR_CODE_KEY, HLAPI_PATH, RESPONSE_PREFIX, SUCCESS_CODE};

    /// What the test's `progress` panics with in [`clears_the_flag_when_the_read_panics`].
    const PANIC_MESSAGE: &str = "progress panicked";

    /// Returns a successful hlapi answer that carries `result` in [`RESULT_KEY`].
    fn success_answer(result: &Value) -> String {
        format!(
            "{RESPONSE_PREFIX}{}",
            json!({ ERROR_CODE_KEY: SUCCESS_CODE, RESULT_KEY: result })
        )
    }

    /// What Freebeam's log shows of the first data packet of its request for `index.json`: the
    /// first 46 of 62 bytes.
    const LOGGED_FIRST_PACKET: &str = "vnd.logitech.connect/vnd.logitech.jsonfiletran";

    /// The second data packet of Freebeam's request for `index.json`, logged in full.
    const LOGGED_SECOND_PACKET: &str = "sources&file=index.json";

    /// The length of Freebeam's request for `index.json`, as its open for writing announced it.
    const LOGGED_REQUEST_LENGTH: usize = 85;

    /// The bytes of a full data packet.
    const PACKET_PAYLOAD: usize = 62;

    /// An invented `index.json` in the form the protocol document shows: three JSON resources,
    /// one of them named by an invented device id, and one image, whose entries are JSON texts.
    const INDEX: &str = r#"{"Settings":"{\"type\":\"application\\\/json\",\"etag\":\"7a8b\"}","0123456789abcdef01234567":"{\"type\":\"image\\\/png\",\"etag\":\"5e6f\"}","CD_1234567":"{\"type\":\"application\\\/json\",\"etag\":\"9c0d\"}","ActivityList":"{\"etag\":\"1a2b\",\"type\":\"application\\\/json\"}"}"#;

    /// An invented `ActivityList.json`.
    const ACTIVITY_LIST: &str = r#"{"Activities":[]}"#;

    /// The file name of the resource of [`INDEX`] that holds the invented device id.
    const DEVICE_FILE: &str = "CD_1234567.json";

    /// The invented device id in [`DEVICE_FILE`], which no progress line may show.
    const DEVICE_ID: &str = "1234567";

    /// An invented device file.
    const DEVICE: &str = r#"{"Device":{}}"#;

    /// An invented `Settings.json`.
    const SETTINGS: &str = r#"{"Language":"en"}"#;

    /// The status code the Touch answers a file request with while the flag is not set.
    const PRODUCTION_MODE_CODE: &str = "594";

    /// The files the fake remote holds, by name, in the order a read requests them.
    const FILES: [(&str, &str); 4] = [
        (INDEX_FILE, INDEX),
        ("ActivityList.json", ACTIVITY_LIST),
        (DEVICE_FILE, DEVICE),
        ("Settings.json", SETTINGS),
    ];

    /// The file name of the image [`INDEX`] lists.
    const IMAGE_FILE: &str = "0123456789abcdef01234567.png";

    /// An invented PNG of the shape the checks look at: the signature, the length and type of a
    /// first chunk, bytes that a JSON string escapes or that are not UTF-8, and the closing
    /// `IEND` chunk. It holds NUL bytes, so a copy that stops at the first NUL is incomplete.
    const IMAGE: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\"\\/\x7f\x80\xff\0\0\0\0IEND\xaeB`\x82";

    /// The last byte a JSON encoder writes as an escape `\u00XX`, because it is a control
    /// character.
    const LAST_CONTROL_BYTE: u8 = 0x1F;

    /// Returns a successful hlapi answer that carries `bytes` in [`RESULT_KEY`], written the way
    /// a JSON encoder writes a string that it does not check for UTF-8: `"`, `\` and `/` with a
    /// backslash before them, a control byte up to [`LAST_CONTROL_BYTE`] as `\u00XX`, and every
    /// other byte unchanged. Whether the Touch's encoder writes a file this way is open, as the
    /// protocol document says under "How McHarmony reads the configuration".
    fn byte_answer(bytes: &[u8]) -> Vec<u8> {
        let mut answer = format!(
            "{RESPONSE_PREFIX}{{\"{ERROR_CODE_KEY}\":\"{SUCCESS_CODE}\",\"{RESULT_KEY}\":\""
        )
        .into_bytes();
        for &byte in bytes {
            match byte {
                b'"' | b'\\' | b'/' => answer.extend([b'\\', byte]),
                0..=LAST_CONTROL_BYTE => answer.extend(format!("\\u{byte:04x}").bytes()),
                _ => answer.push(byte),
            }
        }
        answer.extend(b"\"}");
        answer
    }

    /// Returns the answer of a remote that holds [`FILES`] and [`IMAGE`] to the file `request`:
    /// a file as text in [`RESULT_KEY`], and the image as [`byte_answer`] writes it.
    fn answer_with_file(request: &str) -> Vec<u8> {
        if request == file_request(RESOURCES_PATH, IMAGE_FILE) {
            return byte_answer(IMAGE);
        }
        let content = FILES
            .into_iter()
            .find(|(name, _)| request == file_request(RESOURCES_PATH, name))
            .map(|(_, content)| content)
            .expect("a request for a file the remote holds");
        success_answer(&json!(content)).into_bytes()
    }

    /// Returns a session with a remote whose flag holds [`FLAG_CLEARED`] and that answers file
    /// requests with `responder`.
    fn flag_session<Answer: Into<Vec<u8>>>(
        remote: FakeRemote,
        responder: impl FnMut(&str) -> Answer + 'static,
    ) -> Session<FakeRemote> {
        let remote = remote
            .with_file(FLAG_PATH, FLAG_CLEARED.as_bytes())
            .with_hlapi(responder);
        Session::connect(remote).unwrap()
    }

    /// Returns the mode of every open of [`FLAG_PATH`] the session sent, in order.
    fn flag_opens(session: &Session<FakeRemote>) -> Vec<String> {
        session
            .transport()
            .sent
            .iter()
            .filter(|sent| {
                sent.first() == Some(&SERVICE) && sent[COMMAND_OFFSET] == Command::Open.byte()
            })
            .filter_map(|open| match decode_parameters(open).unwrap().as_slice() {
                [frame::Value::Text(path), frame::Value::Text(mode), ..] if path == FLAG_PATH => {
                    Some(mode.clone())
                }
                _ => None,
            })
            .collect()
    }

    /// Returns what the session wrote, with each request to `/sys/hlapi` cut to its file name.
    fn written(session: &Session<FakeRemote>) -> Vec<(String, String)> {
        let request_start = file_request(RESOURCES_PATH, "");
        session
            .transport()
            .written
            .iter()
            .map(|(path, content)| {
                let content = String::from_utf8_lossy(content);
                let content = content.strip_prefix(&request_start).unwrap_or(&content);
                (path.clone(), content.to_owned())
            })
            .collect()
    }

    /// The modes of the opens of [`FLAG_PATH`] in a read that set the flag and cleared it: the
    /// read before setting, the set, and in the clear's new session the read, the write and the
    /// read back.
    const CLEARED_OPENS: [&str; 5] = [READ_MODE, WRITE_MODE, READ_MODE, WRITE_MODE, READ_MODE];

    /// Runs a read whose `progress` panics on every call from the line `first_panic` on, and
    /// returns what the session wrote. The panic reaches the caller.
    fn written_with_panicking_progress(first_panic: &str) -> Vec<(String, String)> {
        let mut session = flag_session(FakeRemote::default(), answer_with_file);
        let mut panicking = false;
        let payload = panic::catch_unwind(AssertUnwindSafe(|| {
            read_with_flag(&mut session, &AtomicBool::new(false), |line| {
                panicking |= line == first_panic;
                if panicking {
                    panic::panic_any(PANIC_MESSAGE);
                }
            })
        }))
        .expect_err("the panic reaches the caller");
        assert_eq!(payload.downcast_ref::<&str>(), Some(&PANIC_MESSAGE));
        written(&session)
    }

    /// A `progress` that panics on every call, from the start or from the set of the flag on,
    /// never keeps the clear from writing [`FLAG_CLEARED`] last.
    #[test]
    fn clears_the_flag_when_every_progress_call_panics() {
        let set_line = format!("{FLAG_PATH} set");
        let from_start =
            written_with_panicking_progress(&format!("{FLAG_PATH} holds {FLAG_CLEARED:?}"));
        assert_eq!(from_start, []);
        assert_eq!(
            written_with_panicking_progress(&set_line),
            [entry(FLAG_PATH, FLAG_SET), entry(FLAG_PATH, FLAG_CLEARED)]
        );
    }

    /// Returns `(path, content)` as owned strings, for comparing with [`written`].
    fn entry(path: &str, content: &str) -> (String, String) {
        (path.to_owned(), content.to_owned())
    }

    /// The request for `index.json` has the length, the start and the second packet that
    /// Freebeam's request had on the Touch.
    #[test]
    fn requests_the_index_with_the_bytes_the_touch_answered() {
        let request = file_request(RESOURCES_PATH, INDEX_FILE);
        assert_eq!(request.len(), LOGGED_REQUEST_LENGTH);
        assert!(request.starts_with(LOGGED_FIRST_PACKET));
        assert_eq!(&request[PACKET_PAYLOAD..], LOGGED_SECOND_PACKET);
    }

    /// A file request goes to `/sys/hlapi`, and the remote's answer comes back as it arrived.
    #[test]
    fn writes_the_file_request_and_returns_the_answer() {
        let remote = FakeRemote::default()
            .with_hlapi(|request| format!("Response,{{\"seen\":\"{request}\"}}"));
        let mut session = Session::connect(remote).unwrap();
        let answer = request_file(&mut session, INDEX_FILE).unwrap();
        let request = file_request(RESOURCES_PATH, INDEX_FILE);
        assert_eq!(
            answer,
            format!("Response,{{\"seen\":\"{request}\"}}").into_bytes()
        );
        assert_eq!(
            session.transport().written,
            [(HLAPI_PATH.to_owned(), request.into_bytes())]
        );
    }

    /// A read reads the flag, sets it, reads `index.json`, every JSON resource and every image it
    /// lists, clears the flag and reads it back, and returns the files as the remote sent them and
    /// the image byte for byte.
    #[test]
    fn reads_every_resource_between_setting_and_clearing_the_flag() {
        let mut session = flag_session(FakeRemote::default(), answer_with_file);
        let configuration = read_with_flag(&mut session, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(
            configuration.files,
            FILES.map(|(name, content)| ConfigurationFile {
                name: name.to_owned(),
                content: content.to_owned(),
            })
        );
        assert_eq!(
            configuration.images,
            [ConfigurationImage {
                name: IMAGE_FILE.to_owned(),
                content: IMAGE.to_vec(),
            }]
        );
        assert_eq!(
            written(&session),
            [
                entry(FLAG_PATH, FLAG_SET),
                entry(HLAPI_PATH, INDEX_FILE),
                entry(HLAPI_PATH, "ActivityList.json"),
                entry(HLAPI_PATH, DEVICE_FILE),
                entry(HLAPI_PATH, "Settings.json"),
                entry(HLAPI_PATH, IMAGE_FILE),
                entry(FLAG_PATH, FLAG_CLEARED),
            ]
        );
        assert_eq!(flag_opens(&session), CLEARED_OPENS);
    }

    /// A read of the index the measured Touch sent requests every JSON resource it lists, then
    /// every image under its name with `.png`, each group in the order of the names, and returns
    /// each file as the answer carried it. The index's answer is long enough that the remote
    /// numbers its data packets past 127.
    #[test]
    fn reads_every_resource_of_the_touch_index() {
        let file_name = |request: &str| {
            request
                .strip_prefix(&file_request(RESOURCES_PATH, ""))
                .expect("a file request")
                .to_owned()
        };
        let mut session = flag_session(FakeRemote::default(), move |request| {
            let name = file_name(request);
            if name == INDEX_FILE {
                success_answer(&json!(TOUCH_INDEX)).into_bytes()
            } else if name.ends_with(IMAGE_EXTENSION) {
                byte_answer(IMAGE)
            } else {
                success_answer(&json!(json!({ "File": name }).to_string())).into_bytes()
            }
        });
        let configuration = read_with_flag(&mut session, &AtomicBool::new(false), |_| {}).unwrap();
        let names: Vec<&str> = configuration
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        assert_eq!(names[0], INDEX_FILE);
        assert_eq!(names[1..], TOUCH_INDEX_JSON_FILES);
        assert_eq!(configuration.files[0].content, TOUCH_INDEX);
        let images: Vec<&str> = configuration
            .images
            .iter()
            .map(|image| image.name.as_str())
            .collect();
        assert_eq!(images.len(), TOUCH_INDEX_IMAGE_COUNT);
        assert!(images.is_sorted());
        assert!(images.iter().all(|name| name.ends_with(IMAGE_EXTENSION)));
        assert!(images.contains(&"aaaaaaaaaaaaaaaaaaaaaaa9.png"));
        assert!(
            configuration
                .images
                .iter()
                .all(|image| image.content == IMAGE)
        );
        assert_eq!(flag_opens(&session), CLEARED_OPENS);
    }

    /// A capture sets the flag, reads `index.json`, requests only the first image it lists,
    /// clears the flag and reads it back, and returns the image's answer unparsed, also where no
    /// JSON parser accepts it.
    #[test]
    fn captures_the_first_image_answer_between_setting_and_clearing_the_flag() {
        /// An answer that carries the image's bytes in the string without any escape.
        const RAW_ANSWER: &[u8] = b"Response,{\"result\":\"\x89PNG\r\n\x1a\n\0\"}";
        assert!(parse_answer(&byte_text(RAW_ANSWER)).is_err());
        let mut session = flag_session(FakeRemote::default(), |request| {
            if request.ends_with(IMAGE_EXTENSION) {
                RAW_ANSWER.to_vec()
            } else {
                answer_with_file(request)
            }
        });
        let capture = with_flag(
            &mut session,
            &AtomicBool::new(false),
            |_| {},
            request_first_image,
        )
        .unwrap();
        assert_eq!(
            capture,
            Some(ImageAnswer {
                name: IMAGE_FILE.to_owned(),
                answer: RAW_ANSWER.to_vec(),
            })
        );
        assert_eq!(
            written(&session),
            [
                entry(FLAG_PATH, FLAG_SET),
                entry(HLAPI_PATH, INDEX_FILE),
                entry(HLAPI_PATH, IMAGE_FILE),
                entry(FLAG_PATH, FLAG_CLEARED),
            ]
        );
        assert_eq!(flag_opens(&session), CLEARED_OPENS);
    }

    /// A capture whose `index.json` lists no image requests nothing after it and still clears
    /// the flag.
    #[test]
    fn captures_nothing_when_the_index_lists_no_image() {
        let mut session = flag_session(FakeRemote::default(), |request| {
            if request == file_request(RESOURCES_PATH, INDEX_FILE) {
                success_answer(&json!("{}")).into_bytes()
            } else {
                answer_with_file(request)
            }
        });
        let capture = with_flag(
            &mut session,
            &AtomicBool::new(false),
            |_| {},
            request_first_image,
        )
        .unwrap();
        assert_eq!(capture, None);
        assert_eq!(
            written(&session),
            [
                entry(FLAG_PATH, FLAG_SET),
                entry(HLAPI_PATH, INDEX_FILE),
                entry(FLAG_PATH, FLAG_CLEARED),
            ]
        );
    }

    /// An image that does not arrive as a complete PNG ends the read, and the flag is still
    /// cleared and read back. Two encoders would send such an image: one that writes every byte
    /// above `7F` as the UTF-8 of the character with that number, and one that stops at the first
    /// NUL byte.
    #[test]
    fn clears_the_flag_when_an_image_is_not_a_complete_png() {
        let recoded: String = IMAGE.iter().copied().map(char::from).collect();
        let first_nul = IMAGE.iter().position(|&byte| byte == 0).unwrap();
        for answer in [
            success_answer(&json!(recoded)).into_bytes(),
            byte_answer(&IMAGE[..first_nul]),
        ] {
            let mut session = flag_session(FakeRemote::default(), move |request| {
                if request.ends_with(IMAGE_EXTENSION) {
                    answer.clone()
                } else {
                    answer_with_file(request)
                }
            });
            let result = read_with_flag(&mut session, &AtomicBool::new(false), |_| {});
            assert!(matches!(
                result,
                Err(ConfigurationError::InvalidImage { name }) if name == mask(IMAGE_FILE)
            ));
            assert_eq!(
                written(&session).last(),
                Some(&entry(FLAG_PATH, FLAG_CLEARED))
            );
            assert_eq!(flag_opens(&session), CLEARED_OPENS);
        }
    }

    /// A file request the remote refuses ends the read, and the flag is still cleared and read
    /// back.
    #[test]
    fn clears_the_flag_when_a_file_request_fails() {
        let mut session = flag_session(FakeRemote::default(), |request| {
            if request.ends_with("Settings.json") {
                TOUCH_PRODUCTION_MODE_ANSWER.as_bytes().to_vec()
            } else {
                answer_with_file(request)
            }
        });
        let result = read_with_flag(&mut session, &AtomicBool::new(false), |_| {});
        assert!(matches!(
            result,
            Err(ConfigurationError::Protocol(Error::HlapiStatus { code })) if code == PRODUCTION_MODE_CODE
        ));
        assert_eq!(
            written(&session).last(),
            Some(&entry(FLAG_PATH, FLAG_CLEARED))
        );
        assert_eq!(flag_opens(&session), CLEARED_OPENS);
    }

    /// An answer whose result is not text ends the read, and the flag is still cleared.
    #[test]
    fn clears_the_flag_when_a_result_is_not_text() {
        let mut session = flag_session(FakeRemote::default(), |_| success_answer(&json!({})));
        let result = read_with_flag(&mut session, &AtomicBool::new(false), |_| {});
        assert!(matches!(
            result,
            Err(ConfigurationError::UnexpectedResult { form: "object" })
        ));
        assert_eq!(
            written(&session).last(),
            Some(&entry(FLAG_PATH, FLAG_CLEARED))
        );
    }

    /// A cancel during the read stops it before the next file, and the flag is still cleared and
    /// read back.
    #[test]
    fn clears_the_flag_when_cancelled() {
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_on_index = Arc::clone(&cancel);
        let mut session = flag_session(FakeRemote::default(), move |request| {
            cancel_on_index.store(true, Ordering::SeqCst);
            answer_with_file(request)
        });
        let result = read_with_flag(&mut session, &cancel, |_| {});
        assert!(matches!(result, Err(ConfigurationError::Cancelled)));
        assert_eq!(
            written(&session),
            [
                entry(FLAG_PATH, FLAG_SET),
                entry(HLAPI_PATH, INDEX_FILE),
                entry(FLAG_PATH, FLAG_CLEARED),
            ]
        );
        assert_eq!(flag_opens(&session), CLEARED_OPENS);
    }

    /// A read cancelled before it starts writes nothing.
    #[test]
    fn writes_nothing_when_cancelled_before_the_start() {
        let mut session = flag_session(FakeRemote::default(), answer_with_file);
        let result = read_with_flag(&mut session, &AtomicBool::new(true), |_| {});
        assert!(matches!(result, Err(ConfigurationError::Cancelled)));
        assert_eq!(session.transport().written, []);
    }

    /// A flag the remote does not let read stops the read before anything is written.
    #[test]
    fn writes_nothing_when_the_flag_cannot_be_read() {
        let remote = FakeRemote::default().with_hlapi(answer_with_file);
        let mut session = Session::connect(remote).unwrap();
        let result = read_with_flag(&mut session, &AtomicBool::new(false), |_| {});
        assert!(matches!(
            result,
            Err(ConfigurationError::Protocol(Error::Refused {
                command: Command::Open,
                code: RefusalCode::PathNotOffered,
            }))
        ));
        assert_eq!(session.transport().written, []);
        assert_eq!(flag_opens(&session), [READ_MODE]);
    }

    /// When setting the flag gets no answer, the read still tries to clear it, and reports that
    /// the flag may still be set.
    #[test]
    fn tries_to_clear_the_flag_when_setting_it_fails() {
        let mut session = flag_session(FakeRemote::default().ignoring_writes(), answer_with_file);
        let result = read_with_flag(&mut session, &AtomicBool::new(false), |_| {});
        assert!(matches!(
            result,
            Err(ConfigurationError::ClearFailed(Error::NoAnswer {
                command: Command::WriteBurst
            }))
        ));
        assert_eq!(
            flag_opens(&session),
            [READ_MODE, WRITE_MODE, READ_MODE, WRITE_MODE]
        );
    }

    /// When setting the flag gets no answer but the remote answers again afterwards, the read
    /// returns the error of the set, and the clear succeeds and reads the flag back.
    #[test]
    fn clears_the_flag_when_only_setting_it_fails() {
        let mut session = flag_session(
            FakeRemote::default().ignoring_first_write(),
            answer_with_file,
        );
        let result = read_with_flag(&mut session, &AtomicBool::new(false), |_| {});
        assert!(matches!(
            result,
            Err(ConfigurationError::Protocol(Error::NoAnswer {
                command: Command::WriteBurst
            }))
        ));
        assert_eq!(
            written(&session).last(),
            Some(&entry(FLAG_PATH, FLAG_CLEARED))
        );
        assert_eq!(flag_opens(&session), CLEARED_OPENS);
    }

    /// A panic during the read, here of `progress` once the flag is set, still clears the flag and
    /// reads it back, and then reaches the caller.
    #[test]
    fn clears_the_flag_when_the_read_panics() {
        let mut session = flag_session(FakeRemote::default(), answer_with_file);
        let set_line = format!("{FLAG_PATH} set");
        let payload = panic::catch_unwind(AssertUnwindSafe(|| {
            read_with_flag(&mut session, &AtomicBool::new(false), |line| {
                if line == set_line {
                    panic::panic_any(PANIC_MESSAGE);
                }
            })
        }))
        .expect_err("the panic reaches the caller");
        assert_eq!(payload.downcast_ref::<&str>(), Some(&PANIC_MESSAGE));
        assert_eq!(
            written(&session),
            [entry(FLAG_PATH, FLAG_SET), entry(FLAG_PATH, FLAG_CLEARED)]
        );
        assert_eq!(flag_opens(&session), CLEARED_OPENS);
    }

    /// When the remote sends more data packets than it counted, the read stops, and the clear
    /// still succeeds in a new session that drops the packets left behind first.
    #[test]
    fn clears_the_flag_in_a_new_session_after_surplus_packets() {
        let mut session = flag_session(
            FakeRemote::default().sending_surplus_hlapi_packets(),
            answer_with_file,
        );
        let mut lines = Vec::new();
        let result = read_with_flag(&mut session, &AtomicBool::new(false), |line| {
            lines.push(line.to_owned());
        });
        assert!(matches!(
            result,
            Err(ConfigurationError::Protocol(Error::UnexpectedAnswer {
                command: Command::Close,
                ..
            }))
        ));
        assert!(lines.contains(&dropped_reports_line(1)));
        assert_eq!(
            written(&session).last(),
            Some(&entry(FLAG_PATH, FLAG_CLEARED))
        );
        assert_eq!(flag_opens(&session), CLEARED_OPENS);
    }

    /// The reset drops every packet waiting before it sends the handshake, and reports the flag
    /// before and after.
    #[test]
    fn resets_the_flag_after_dropping_pending_packets() {
        /// How many data packets wait before the reset's new session.
        const PENDING: u8 = 3;
        let remote = FakeRemote::default()
            .with_pending_packets(PENDING)
            .with_file(FLAG_PATH, FLAG_SET.as_bytes());
        let mut session = Session::before_handshake(remote);
        let mut lines = Vec::new();
        let before = clear_in_new_session(&mut session, &mut |line: &str| {
            lines.push(line.to_owned());
        })
        .unwrap();
        assert_eq!(before, FLAG_SET);
        assert_eq!(
            lines.first(),
            Some(&dropped_reports_line(usize::from(PENDING)))
        );
        assert_eq!(
            session.transport().written,
            [(FLAG_PATH.to_owned(), FLAG_CLEARED.as_bytes().to_vec())]
        );
        assert_eq!(flag_opens(&session), [READ_MODE, WRITE_MODE, READ_MODE]);
    }

    /// The confirming read accepts the cleared flag with NUL bytes or whitespace around it, and
    /// reports any other value.
    #[test]
    fn accepts_only_a_cleared_flag() {
        assert!(confirm_cleared(b"0").is_ok());
        assert!(confirm_cleared(b"0\n\0").is_ok());
        assert!(matches!(
            confirm_cleared(b"1"),
            Err(ConfigurationError::FlagStillSet { value }) if value == FLAG_SET
        ));
        assert!(matches!(
            confirm_cleared(b""),
            Err(ConfigurationError::FlagStillSet { value }) if value.is_empty()
        ));
    }

    /// An index that is not an object, or whose entries are not JSON texts, is refused.
    #[test]
    fn refuses_an_index_that_is_not_an_object_of_json_texts() {
        assert!(matches!(
            Resources::listed_in("[]"),
            Err(ConfigurationError::InvalidIndex)
        ));
        assert!(matches!(
            Resources::listed_in(r#"{"ActivityList":{}}"#),
            Err(ConfigurationError::InvalidIndex)
        ));
    }

    /// The progress lines mask names that hold an id.
    #[test]
    fn masks_file_names_in_the_progress() {
        let mut session = flag_session(FakeRemote::default(), answer_with_file);
        let mut lines = Vec::new();
        read_with_flag(&mut session, &AtomicBool::new(false), |line| {
            lines.push(line.to_owned());
        })
        .unwrap();
        assert!(lines.iter().any(|line| line.contains("ActivityList.json")));
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with(&format!("{MASK}:")))
        );
        assert!(lines.iter().all(|line| !line.contains(DEVICE_ID)));
    }
}
