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

use mcharmony_config::ConfigurationFiles;
use serde_json::Value;

use crate::capture::mask;
use crate::error::Error;
use crate::hid::HidTransport;
use crate::hlapi::{self, RESULT_KEY, check_success, form_of, parse_answer, without_padding};
use crate::proxy::ETAG_KEY;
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

// The file that lists every resource of the configuration.
pub(crate) use mcharmony_config::INDEX as INDEX_FILE;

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

/// The type of a JSON resource in `index.json`, and the content type of a sync's answer that
/// carries one. The other resources are images, which a read leaves out.
pub(crate) const JSON_TYPE: &str = "application/json";

/// What the file name of a JSON resource adds to the resource's name in `index.json`.
pub(crate) const JSON_EXTENSION: &str = ".json";

/// One configuration file as the remote sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationFile {
    /// The name the file was requested under, such as `index.json` or `ActivityList.json`. It may
    /// hold an id of the account or of a device.
    pub name: String,
    /// The file's text, exactly as the remote's answer carries it in [`RESULT_KEY`].
    pub content: String,
}

impl ConfigurationFile {
    /// Collects `files` into the set the configuration crate parses and saves in a backup.
    pub fn into_set(files: impl IntoIterator<Item = Self>) -> ConfigurationFiles {
        files
            .into_iter()
            .map(|file| (file.name, file.content))
            .collect()
    }

    /// Returns every file of `set`, in the order of their names.
    #[must_use]
    pub fn all_in(set: &ConfigurationFiles) -> Vec<Self> {
        set.names()
            .map(|name| Self {
                name: name.to_owned(),
                content: set.get(name).unwrap_or_default().to_owned(),
            })
            .collect()
    }
}

/// What went wrong while reading the configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigurationError {
    /// Talking to the remote failed. When this happens after the flag was set, the flag has been
    /// cleared and confirmed.
    #[error(transparent)]
    Protocol(#[from] Error),

    /// The read was canceled. When the flag was set, it has been cleared and confirmed.
    #[error("the read was canceled")]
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

/// Opens the first Harmony Touch in `api`'s device list and reads its configuration: `index.json`
/// and every JSON resource it lists, in the order of their names.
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
) -> Result<Vec<ConfigurationFile>, ConfigurationError> {
    let (mut session, _) = open_touch(api)?;
    read_with_flag(&mut session, cancel, progress)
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
/// Reads [`FLAG_PATH`] first and writes nothing when that fails or `cancel` is already set. The
/// part that sets the flag and reads the files runs under [`panic::catch_unwind`], so that the
/// clear also runs after a panic.
///
/// # Errors
///
/// As [`read_configuration`].
///
/// # Panics
///
/// As [`read_configuration`].
pub(crate) fn read_with_flag<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(&str),
) -> Result<Vec<ConfigurationFile>, ConfigurationError> {
    let before = session.read_file(FLAG_PATH)?;
    progress(&format!("{FLAG_PATH} holds {:?}", flag_text(&before)));
    stop_when_cancelled(cancel)?;
    let read = panic::catch_unwind(AssertUnwindSafe(|| {
        let read = set_flag_and_read(session, cancel, &mut progress);
        if let Err(error) = &read {
            progress(&format!("the read stopped: {error}"));
        }
        read
    }));
    clear_in_new_session(session, &mut progress)?;
    read.unwrap_or_else(|payload| panic::resume_unwind(payload))
}

/// Writes [`FLAG_SET`] to [`FLAG_PATH`] and then reads the files, as [`read_files`] describes.
///
/// # Errors
///
/// Returns [`ConfigurationError::Protocol`] when the write fails, and the errors of
/// [`read_files`].
fn set_flag_and_read<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(&str),
) -> Result<Vec<ConfigurationFile>, ConfigurationError> {
    session.write_file(
        FLAG_PATH,
        FLAG_SET.as_bytes(),
        BurstEnd::Plain,
        ANSWER_TIMEOUT,
    )?;
    progress(&format!("{FLAG_PATH} set"));
    read_files(session, cancel, progress)
}

/// Reads `index.json` and every JSON resource it lists, checking `cancel` before each file.
///
/// # Errors
///
/// Returns [`ConfigurationError::Cancelled`] once `cancel` is set, and the errors of
/// [`read_file`] and [`json_resources`].
fn read_files<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(&str),
) -> Result<Vec<ConfigurationFile>, ConfigurationError> {
    let index = read_file(session, cancel, INDEX_FILE)?;
    let names = json_resources(&index.content)?;
    progress(&format!(
        "{INDEX_FILE} lists {} JSON resources",
        names.len()
    ));
    let mut files = vec![index];
    for name in names {
        let file = read_file(session, cancel, &name)?;
        progress(&format!(
            "{}: {} bytes",
            mask(&file.name),
            file.content.len()
        ));
        files.push(file);
    }
    Ok(files)
}

/// Requests `name` unless `cancel` is set, and returns the file the answer carries.
///
/// # Errors
///
/// Returns [`ConfigurationError::Cancelled`] when `cancel` is set,
/// [`ConfigurationError::Protocol`] with the errors of [`request_file`], [`parse_answer`] and
/// [`check_success`], and [`ConfigurationError::UnexpectedResult`] when the result is not text.
fn read_file<T: Transport>(
    session: &mut Session<T>,
    cancel: &AtomicBool,
    name: &str,
) -> Result<ConfigurationFile, ConfigurationError> {
    stop_when_cancelled(cancel)?;
    let answer = parse_answer(&request_file(session, name)?)?;
    check_success(&answer)?;
    match answer.get(RESULT_KEY) {
        Some(Value::String(content)) => Ok(ConfigurationFile {
            name: name.to_owned(),
            content: content.clone(),
        }),
        other => Err(ConfigurationError::UnexpectedResult {
            form: form_of(other),
        }),
    }
}

/// Checks whether the read may go on.
///
/// # Errors
///
/// Returns [`ConfigurationError::Cancelled`] when `cancel` is set, which happens when the person
/// stops the tool, and nothing otherwise.
pub(crate) fn stop_when_cancelled(cancel: &AtomicBool) -> Result<(), ConfigurationError> {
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

/// Returns the names of the JSON resources `index` lists, each with [`JSON_EXTENSION`], in the
/// order of their names.
///
/// # Errors
///
/// As [`index_entries`].
fn json_resources(index: &str) -> Result<Vec<String>, ConfigurationError> {
    Ok(index_entries(index)?
        .into_iter()
        .filter(|entry| entry.kind == JSON_TYPE)
        .map(|entry| format!("{}{JSON_EXTENSION}", entry.name))
        .collect())
}

/// One resource `index.json` lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndexEntry {
    /// The resource's name, the key of its entry.
    pub(crate) name: String,
    /// The resource's type, such as [`JSON_TYPE`], or an empty text when the entry names none.
    pub(crate) kind: String,
    /// The resource's entity tag, or `None` when the entry holds none.
    pub(crate) etag: Option<String>,
}

/// Returns the resources `index` lists, in the order of their names.
///
/// # Errors
///
/// Returns [`ConfigurationError::InvalidIndex`] when `index` is not a JSON object whose values
/// are JSON texts.
pub(crate) fn index_entries(index: &str) -> Result<Vec<IndexEntry>, ConfigurationError> {
    let Ok(Value::Object(entries)) = serde_json::from_str(index) else {
        return Err(ConfigurationError::InvalidIndex);
    };
    entries
        .iter()
        .map(|(name, entry)| {
            let entry: Value = entry
                .as_str()
                .and_then(|text| serde_json::from_str(text).ok())
                .ok_or(ConfigurationError::InvalidIndex)?;
            let text = |key| entry.get(key).and_then(Value::as_str).map(str::to_owned);
            Ok(IndexEntry {
                name: name.clone(),
                kind: text(TYPE_KEY).unwrap_or_default(),
                etag: text(ETAG_KEY),
            })
        })
        .collect()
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

/// Asks the remote for `file` in [`RESOURCES_PATH`] and returns its answer as text, unparsed.
///
/// # Errors
///
/// Returns the errors of [`hlapi::exchange`].
pub(crate) fn request_file<T: Transport>(
    session: &mut Session<T>,
    file: &str,
) -> Result<String, Error> {
    hlapi::exchange(
        session,
        &file_request(RESOURCES_PATH, file),
        BurstEnd::Plain,
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::capture::MASK;
    use crate::fake::FakeRemote;
    use crate::fixtures::{TOUCH_INDEX, TOUCH_INDEX_JSON_FILES, TOUCH_PRODUCTION_MODE_ANSWER};
    use crate::frame::{self, Command, READ_MODE, RefusalCode, WRITE_MODE, decode_parameters};
    use crate::hlapi::{ERROR_CODE_KEY, HLAPI_PATH, RESPONSE_PREFIX, SUCCESS_CODE};

    /// What the test's `progress` panics with in [`clears_the_flag_when_the_read_panics`].
    const PANIC_MESSAGE: &str = "progress panicked";

    /// Returns a successful hlapi answer that carries `result` in [`RESULT_KEY`].
    pub(crate) fn success_answer(result: &Value) -> String {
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

    /// Returns the answer of a remote that holds [`FILES`] to the file `request`, with the file
    /// as text in [`RESULT_KEY`].
    fn answer_with_file(request: &str) -> String {
        let content = FILES
            .into_iter()
            .find(|(name, _)| request == file_request(RESOURCES_PATH, name))
            .map(|(_, content)| content)
            .expect("a request for a file the remote holds");
        success_answer(&json!(content))
    }

    /// Returns a session with a remote whose flag holds [`FLAG_CLEARED`] and that answers file
    /// requests with `responder`.
    fn flag_session(
        remote: FakeRemote,
        responder: impl FnMut(&str) -> String + 'static,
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
            .frames_of(Command::Open)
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
        assert_eq!(answer, format!("Response,{{\"seen\":\"{request}\"}}"));
        assert_eq!(
            session.transport().written,
            [(HLAPI_PATH.to_owned(), request.into_bytes())]
        );
    }

    /// A read reads the flag, sets it, reads `index.json` and every JSON resource it lists but no
    /// image, clears the flag and reads it back, and returns the files as the remote sent them.
    #[test]
    fn reads_every_json_resource_between_setting_and_clearing_the_flag() {
        let mut session = flag_session(FakeRemote::default(), answer_with_file);
        let files = read_with_flag(&mut session, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(
            files,
            FILES.map(|(name, content)| ConfigurationFile {
                name: name.to_owned(),
                content: content.to_owned(),
            })
        );
        assert_eq!(
            written(&session),
            [
                entry(FLAG_PATH, FLAG_SET),
                entry(HLAPI_PATH, INDEX_FILE),
                entry(HLAPI_PATH, "ActivityList.json"),
                entry(HLAPI_PATH, DEVICE_FILE),
                entry(HLAPI_PATH, "Settings.json"),
                entry(FLAG_PATH, FLAG_CLEARED),
            ]
        );
        assert_eq!(flag_opens(&session), CLEARED_OPENS);
    }

    /// A read of the index the measured Touch sent requests every JSON resource it lists, in the
    /// order of their names and without the images, and returns each file as the answer carried
    /// it. The index's answer is long enough that the remote numbers its data packets past 127.
    #[test]
    fn reads_every_json_resource_of_the_touch_index() {
        let file_name = |request: &str| {
            request
                .strip_prefix(&file_request(RESOURCES_PATH, ""))
                .expect("a file request")
                .to_owned()
        };
        let mut session = flag_session(FakeRemote::default(), move |request| {
            let name = file_name(request);
            let content = if name == INDEX_FILE {
                TOUCH_INDEX.to_owned()
            } else {
                json!({ "File": name }).to_string()
            };
            success_answer(&json!(content))
        });
        let files = read_with_flag(&mut session, &AtomicBool::new(false), |_| {}).unwrap();
        let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names[0], INDEX_FILE);
        assert_eq!(names[1..], TOUCH_INDEX_JSON_FILES);
        assert_eq!(files[0].content, TOUCH_INDEX);
        assert_eq!(flag_opens(&session), CLEARED_OPENS);
    }

    /// A file request the remote refuses ends the read, and the flag is still cleared and read
    /// back.
    #[test]
    fn clears_the_flag_when_a_file_request_fails() {
        let mut session = flag_session(FakeRemote::default(), |request| {
            if request.ends_with("Settings.json") {
                TOUCH_PRODUCTION_MODE_ANSWER.to_owned()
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

    /// A read canceled before it starts writes nothing.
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
            json_resources("[]"),
            Err(ConfigurationError::InvalidIndex)
        ));
        assert!(matches!(
            json_resources(r#"{"ActivityList":{}}"#),
            Err(ConfigurationError::InvalidIndex)
        ));
    }

    /// A read's files become a set and come back from it unchanged, in the order of their names.
    #[test]
    fn turns_files_into_a_set_and_back() {
        let files: Vec<ConfigurationFile> = FILES
            .map(|(name, content)| ConfigurationFile {
                name: name.to_owned(),
                content: content.to_owned(),
            })
            .into();
        let set = ConfigurationFile::into_set(files.clone());
        assert_eq!(set.get(DEVICE_FILE), Some(DEVICE));
        let mut sorted = files;
        sorted.sort_by(|one, other| one.name.cmp(&other.name));
        assert_eq!(ConfigurationFile::all_in(&set), sorted);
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
