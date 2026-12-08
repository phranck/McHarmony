//! Restoring a backup onto the remote through a full sync.
//!
//! The steps follow `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, section "Restoring a backup". The
//! host starts a full sync, and the remote asks for each resource of its configuration. The host
//! answers every request from the backup, and tells the remote to keep its own copy of a
//! resource the backup does not hold. The firmware stores what a sync brings in a separate folder
//! and puts it in place only when the sync finishes, so an aborted sync leaves the remote's
//! configuration as it was.
//!
//! Before anything is written, the restore reads the remote's current configuration with
//! [`read_with_flag`], which sets and clears the developer flag as it describes, and hands it to
//! the caller to save. Only once that save succeeded and the backup belongs to the same account
//! and remote does the sync start. The sync itself writes nothing but hlapi requests and does not
//! touch the developer flag.

use std::collections::HashMap;
use std::error::Error as StdError;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use crate::capture::mask;
use crate::configuration::{
    ConfigurationError, ConfigurationFile, INDEX_FILE, JSON_EXTENSION, JSON_TYPE, index_entries,
    read_with_flag, stop_when_cancelled,
};
use crate::error::Error;
use crate::proxy::{
    Outcome, ProxyHandler, ProxySettings, answer_aborting, answer_polls, answer_unchanged,
    answer_with_resource, answer_without_resource, ends_the_sync, new_session_id, start_full_sync,
    status_of, uri_of, verb_of,
};
use crate::session::Session;
use crate::transport::Transport;
use crate::{HidApi, open_touch};

/// The resources a full sync of a remote in the offline mode asks for under `harmony://`, as the
/// firmware's `syncOfflineAll` queues them. A backup must hold each of them, so that the restore
/// never tells the remote to keep one of these of its own.
const SYNCED_RESOURCES: [&str; 6] = [
    "ActivityList",
    "DeviceList",
    "MapList",
    "Context",
    "Settings",
    "ProtocolList",
];

/// The resource that names the account and the remote a configuration belongs to.
const CONTEXT_RESOURCE: &str = "Context";

/// The resource that lists the devices with their content profile keys.
const DEVICE_LIST_RESOURCE: &str = "DeviceList";

/// The keys of [`CONTEXT_RESOURCE`] that must match between the backup and the remote: the
/// account id and the URI of the remote in the account.
const IDENTITY_KEYS: [&str; 2] = ["AccountId-", "GlobalRemoteUri"];

/// The key of the device list in [`DEVICE_LIST_RESOURCE`].
const DEVICES_KEY: &str = "DevicesWithFeatures";

/// The key of the device in an entry of the device list.
const DEVICE_KEY: &str = "Device";

/// The key of a device's id.
const DEVICE_ID_KEY: &str = "Id-";

/// The key of a device's content profile key, which names its content resource.
const CONTENT_PROFILE_KEY: &str = "ContentProfileKey";

/// The only verb a full sync asks for resources with. The firmware's offline queue writes it in
/// lower case.
const GET_VERB: &str = "get";

/// The scheme of the remote's configuration resources.
const HARMONY_SCHEME: &str = "harmony://";

/// The start of a request for the content resource of the household's user.
const CONTENT_USER_PREFIX: &str = "content://1.0/user";

/// The resource a [`CONTENT_USER_PREFIX`] request names.
const CONTENT_USER_RESOURCE: &str = "ContentUser";

/// The start of a request for the content resource of a device.
const CONTENT_DEVICE_PREFIX: &str = "content://1.0/device";

/// What the name of a device's content resource puts before its content profile key.
const CONTENT_DEVICE_RESOURCE_PREFIX: &str = "CD_";

/// The start of a request for the content resource of a service, followed by the service id.
const CONTENT_SERVICE_PREFIX: &str = "content://1.0/service/";

/// What the name of a service's content resource puts before the service id.
const CONTENT_SERVICE_RESOURCE_PREFIX: &str = "CS_";

/// What separates the parts of a URI's path.
const PATH_SEPARATOR: char = '/';

/// What ends the device id in a [`CONTENT_DEVICE_PREFIX`] request.
const DEVICE_ID_END: char = '-';

/// What went wrong while restoring a backup.
#[derive(Debug, thiserror::Error)]
pub enum RestoreError {
    /// The backup lacks something the restore needs. Nothing was sent to the remote.
    #[error("the backup cannot be restored: {reason}")]
    InvalidBackup {
        /// What the backup lacks.
        reason: String,
    },

    /// Reading the remote's current configuration failed, so nothing was written but the
    /// developer flag, which the read clears as [`ConfigurationError`] describes.
    #[error("reading the remote's current configuration failed: {0}")]
    Read(#[source] ConfigurationError),

    /// Saving the remote's current configuration failed, so the sync did not start.
    #[error("saving the remote's current configuration failed: {0}")]
    CurrentNotSaved(#[source] Box<dyn StdError + Send + Sync>),

    /// The backup belongs to another account or another remote, so the sync did not start.
    #[error("the backup belongs to another account or remote")]
    OtherRemote,

    /// The restore was cancelled. When the sync had started, the remote was told to abort it and
    /// keeps its configuration.
    #[error("the restore was cancelled")]
    Cancelled,

    /// The remote did not start the sync, for example with the status `202` because one is
    /// already running, which the restore leaves alone. Nothing was written but the request.
    #[error("the remote did not start the sync: {0}")]
    NotStarted(#[source] Error),

    /// The remote aborted the sync and keeps its configuration.
    #[error("the remote aborted the sync")]
    Aborted,

    /// The remote stopped asking before it finished the sync.
    #[error("the remote did not finish the sync: {outcome:?}")]
    NotFinished {
        /// How the proxy loop ended.
        outcome: Outcome,
    },

    /// Talking to the remote failed during the sync. Afterwards the restore told the remote in a
    /// new session to abort the sync.
    #[error("the sync failed: {error}")]
    Sync {
        /// What failed.
        #[source]
        error: Error,
        /// Whether the remote confirmed the abort with `proxy://Abort`.
        aborted: bool,
    },
}

/// Opens the first Harmony Touch in `api`'s device list and restores `backup` onto it.
///
/// Checks the backup first. Then it reads the remote's current configuration and hands it to
/// `keep_current`, which saves it. Only when that succeeded and the backup's
/// [`IDENTITY_KEYS`] match the remote's does a full sync start, which [`BackupAnswers`]
/// answers. `cancel` stops the read before the next file and makes the sync abort at the next
/// request. `progress` receives one line per step for the console, with every part that may name
/// the account or the remote masked.
///
/// # Errors
///
/// Returns the variants of [`RestoreError`] as they describe, and
/// [`RestoreError::Read`] with every error of opening the device.
///
/// # Panics
///
/// Resumes a panic of `progress` once the remote was told to abort the sync.
pub fn restore_configuration(
    api: &HidApi,
    backup: &[ConfigurationFile],
    keep_current: impl FnOnce(&[ConfigurationFile]) -> Result<(), Box<dyn StdError + Send + Sync>>,
    cancel: &AtomicBool,
    progress: impl FnMut(&str),
) -> Result<(), RestoreError> {
    let answers = BackupAnswers::from_backup(backup)?;
    let (mut session, _) = open_touch(api).map_err(|error| RestoreError::Read(error.into()))?;
    restore(
        &mut session,
        answers,
        keep_current,
        cancel,
        progress,
        ProxySettings::default(),
    )
}

/// Restores the backup `answers` holds on a connected `session`, as
/// [`restore_configuration`] describes, with the loop's timing taken from `settings`.
///
/// # Errors
///
/// As [`restore_configuration`].
///
/// # Panics
///
/// As [`restore_configuration`].
fn restore<T: Transport>(
    session: &mut Session<T>,
    answers: BackupAnswers,
    keep_current: impl FnOnce(&[ConfigurationFile]) -> Result<(), Box<dyn StdError + Send + Sync>>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(&str),
    settings: ProxySettings,
) -> Result<(), RestoreError> {
    let current = read_with_flag(session, cancel, &mut progress).map_err(|error| match error {
        ConfigurationError::Cancelled => RestoreError::Cancelled,
        other => RestoreError::Read(other),
    })?;
    keep_current(&current).map_err(RestoreError::CurrentNotSaved)?;
    progress("the current configuration is saved");
    if identity_of(&current)? != answers.identity {
        return Err(RestoreError::OtherRemote);
    }
    stop_when_cancelled(cancel).map_err(|_| RestoreError::Cancelled)?;

    let mut handler = Restorer {
        answers,
        cancel,
        progress: &mut progress,
        aborting: false,
    };
    start_full_sync(session, &mut handler).map_err(RestoreError::NotStarted)?;
    let synced = panic::catch_unwind(AssertUnwindSafe(|| {
        answer_polls(session, &mut handler, settings)
    }));
    let aborting = handler.aborting;
    match synced {
        Ok(Ok(Outcome::Finished)) => {
            progress("the remote finished the sync");
            Ok(())
        }
        Ok(Ok(Outcome::Aborted)) if cancel.load(Ordering::SeqCst) => Err(RestoreError::Cancelled),
        Ok(Ok(Outcome::Aborted)) => Err(RestoreError::Aborted),
        Ok(Ok(outcome)) => Err(RestoreError::NotFinished { outcome }),
        Ok(Err(error)) => {
            let aborted = abort_in_new_session(session, settings);
            progress(&format!(
                "the sync failed: {error}, abort confirmed: {aborted}"
            ));
            Err(RestoreError::Sync { error, aborted })
        }
        Err(payload) => {
            if !aborting {
                abort_in_new_session(session, settings);
            }
            panic::resume_unwind(payload)
        }
    }
}

/// Starts `session` anew and answers the remote's requests with [`answer_aborting`] until it
/// aborts the sync or stops asking, and returns whether it sent `proxy://Abort`.
fn abort_in_new_session<T: Transport>(session: &mut Session<T>, settings: ProxySettings) -> bool {
    session.restart().is_ok()
        && matches!(
            answer_polls(session, &mut Aborter, settings),
            Ok(Outcome::Aborted)
        )
}

/// A [`ProxyHandler`] that makes the remote abort the sync.
struct Aborter;

impl ProxyHandler for Aborter {
    /// Sees nothing it needs.
    fn exchanged(&mut self, _request: &str, _answer: &str) {}

    /// Answers the sync's end or abort as the desktop app does, and every other request with
    /// [`answer_aborting`].
    fn answer(&mut self, request: &Value) -> Value {
        if ends_the_sync(request) {
            answer_without_resource(request)
        } else {
            answer_aborting(request)
        }
    }
}

/// The [`ProxyHandler`] of a restore: it answers from [`BackupAnswers`] until `cancel` is set or
/// a request does not fit a full sync, and from then on makes the remote abort.
struct Restorer<'cancel, 'progress, P> {
    /// What the backup answers.
    answers: BackupAnswers,
    /// Set when the person stops the restore.
    cancel: &'cancel AtomicBool,
    /// Receives the masked console lines.
    progress: &'progress mut P,
    /// Whether an answer told the remote to abort. Defaults to `false`.
    aborting: bool,
}

impl<P: FnMut(&str)> ProxyHandler for Restorer<'_, '_, P> {
    /// Sees nothing it needs.
    fn exchanged(&mut self, _request: &str, _answer: &str) {}

    /// Answers `request` as [`BackupAnswers::answer`] does, or with [`answer_aborting`] once
    /// `cancel` is set or a request other than [`GET_VERB`] arrived, and shows the request and
    /// the status masked.
    fn answer(&mut self, request: &Value) -> Value {
        let answer = if ends_the_sync(request) {
            answer_without_resource(request)
        } else if self.aborting
            || self.cancel.load(Ordering::SeqCst)
            || !verb_of(request).eq_ignore_ascii_case(GET_VERB)
        {
            self.aborting = true;
            answer_aborting(request)
        } else {
            self.answers.answer(request)
        };
        (self.progress)(&mask(&format!(
            "{} {}: {}",
            verb_of(request),
            uri_of(request),
            status_of(&answer)
        )));
        answer
    }
}

/// The identity of a configuration: the values of [`IDENTITY_KEYS`] in its
/// [`CONTEXT_RESOURCE`].
type Identity = Vec<Value>;

/// One resource of the backup, as an answer hands it to the remote.
#[derive(Clone, Debug, PartialEq)]
struct BackupResource {
    /// The entity tag the answer carries: the one in the backup's `index.json`, or a fresh one
    /// where it holds none.
    etag: String,
    /// The resource as parsed JSON.
    resource: Value,
}

/// What a backup answers the remote's requests with, by the resource names the firmware gives
/// the requests.
#[derive(Clone, Debug, PartialEq)]
struct BackupAnswers {
    /// Every resource of the backup's `index.json`, by name.
    resources: HashMap<String, BackupResource>,
    /// The content profile key of each device in the backup's [`DEVICE_LIST_RESOURCE`], by
    /// device id.
    content_profile_keys: HashMap<String, String>,
    /// The backup's identity.
    identity: Identity,
}

impl BackupAnswers {
    /// Collects the answers from the JSON resources of `backup`. The images its `index.json`
    /// lists are left out, because a backup holds no image bytes.
    ///
    /// # Errors
    ///
    /// Returns [`RestoreError::InvalidBackup`] when `backup` has no valid `index.json`, lacks a
    /// JSON file its index lists, holds a JSON file that does not parse, lacks one of
    /// [`SYNCED_RESOURCES`], or has no [`IDENTITY_KEYS`] in its [`CONTEXT_RESOURCE`].
    fn from_backup(backup: &[ConfigurationFile]) -> Result<Self, RestoreError> {
        let entries = backup
            .iter()
            .find(|file| file.name == INDEX_FILE)
            .and_then(|index| index_entries(&index.content).ok())
            .ok_or_else(|| invalid(INDEX_FILE))?;
        let mut resources = HashMap::new();
        for entry in entries.into_iter().filter(|entry| entry.kind == JSON_TYPE) {
            let resource = BackupResource {
                etag: entry.etag.unwrap_or_else(new_session_id),
                resource: json_file(backup, &format!("{}{JSON_EXTENSION}", entry.name))?,
            };
            resources.insert(entry.name, resource);
        }
        if let Some(missing) = SYNCED_RESOURCES
            .iter()
            .find(|name| !resources.contains_key(**name))
        {
            return Err(invalid(missing));
        }
        let identity = identity_in(&resources[CONTEXT_RESOURCE].resource)
            .ok_or_else(|| invalid(CONTEXT_RESOURCE))?;
        let content_profile_keys = content_profile_keys(&resources[DEVICE_LIST_RESOURCE].resource);
        Ok(Self {
            resources,
            content_profile_keys,
            identity,
        })
    }

    /// Returns the answer to the `get` request `request`: the backup's resource under the name
    /// [`BackupAnswers::resource_name`] gives the request, or [`answer_unchanged`] when the backup
    /// holds none, so that the remote keeps its own copy. Every image request gets
    /// [`answer_unchanged`], because a backup holds no image bytes.
    fn answer(&self, request: &Value) -> Value {
        match self
            .resource_name(uri_of(request))
            .and_then(|name| self.resources.get(&name))
        {
            Some(found) => answer_with_resource(request, &found.etag, &found.resource),
            None => answer_unchanged(request),
        }
    }

    /// Returns the name the firmware's `getResourceName` stores the resource of a request for
    /// `uri` under, or `None` when the URI has no form it names.
    ///
    /// A `harmony://` resource is named by the letters and digits that follow the last `/`
    /// followed by any, a user content resource is [`CONTENT_USER_RESOURCE`], a device content
    /// resource is [`CONTENT_DEVICE_RESOURCE_PREFIX`] and the content profile key of the device
    /// whose id stands between a `/` and a `-`, and a service content resource is
    /// [`CONTENT_SERVICE_RESOURCE_PREFIX`] and the service id. An image request gets `None`.
    fn resource_name(&self, uri: &str) -> Option<String> {
        if uri.starts_with(HARMONY_SCHEME) {
            harmony_name(uri)
        } else if uri.starts_with(CONTENT_USER_PREFIX) {
            Some(CONTENT_USER_RESOURCE.to_owned())
        } else if uri.starts_with(CONTENT_DEVICE_PREFIX) {
            device_id_in(uri)
                .and_then(|device| self.content_profile_keys.get(device))
                .map(|key| format!("{CONTENT_DEVICE_RESOURCE_PREFIX}{key}"))
        } else {
            uri.strip_prefix(CONTENT_SERVICE_PREFIX)
                .map(|service| format!("{CONTENT_SERVICE_RESOURCE_PREFIX}{service}"))
        }
    }
}

/// Returns the error that names `what` as missing or invalid in the backup.
fn invalid(what: &str) -> RestoreError {
    RestoreError::InvalidBackup {
        reason: format!("{} is missing or invalid", mask(what)),
    }
}

/// Returns the parsed JSON of the file `name` in `configuration`.
///
/// # Errors
///
/// Returns [`RestoreError::InvalidBackup`] when the file is missing or not JSON.
fn json_file(configuration: &[ConfigurationFile], name: &str) -> Result<Value, RestoreError> {
    configuration
        .iter()
        .find(|file| file.name == name)
        .and_then(|file| serde_json::from_str(&file.content).ok())
        .ok_or_else(|| invalid(name))
}

/// Returns the identity of the configuration the remote sent.
///
/// # Errors
///
/// Returns [`RestoreError::OtherRemote`] when its [`CONTEXT_RESOURCE`] is missing or holds no
/// [`IDENTITY_KEYS`], because then it cannot be shown to be the backup's remote.
fn identity_of(current: &[ConfigurationFile]) -> Result<Identity, RestoreError> {
    json_file(current, &format!("{CONTEXT_RESOURCE}.json"))
        .ok()
        .and_then(|context| identity_in(&context))
        .ok_or(RestoreError::OtherRemote)
}

/// Returns the values of [`IDENTITY_KEYS`] in `context`, or `None` when one is missing or
/// `null`.
fn identity_in(context: &Value) -> Option<Identity> {
    IDENTITY_KEYS
        .iter()
        .map(|key| context.get(*key).filter(|value| !value.is_null()).cloned())
        .collect()
}

/// Returns the content profile key of each device in `device_list`, by device id, both as text.
fn content_profile_keys(device_list: &Value) -> HashMap<String, String> {
    device_list
        .get(DEVICES_KEY)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let device = entry.get(DEVICE_KEY)?;
            Some((
                text_of(device.get(DEVICE_ID_KEY)?)?,
                text_of(device.get(CONTENT_PROFILE_KEY)?)?,
            ))
        })
        .collect()
}

/// Returns a JSON number or text as text, or `None` for any other value.
fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::Number(number) => Some(number.to_string()),
        Value::String(text) => Some(text.clone()),
        _ => None,
    }
}

/// Returns the name of a `harmony://` resource: the letters and digits that follow the last `/`
/// that is followed by any.
fn harmony_name(uri: &str) -> Option<String> {
    uri.match_indices(PATH_SEPARATOR)
        .rev()
        .find_map(|(index, _)| {
            let name: String = uri[index + 1..]
                .chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect();
            (!name.is_empty()).then_some(name)
        })
}

/// Returns the device id in a [`CONTENT_DEVICE_PREFIX`] request: the first run of digits that
/// stands between a `/` and a [`DEVICE_ID_END`].
fn device_id_in(uri: &str) -> Option<&str> {
    uri.match_indices(PATH_SEPARATOR).find_map(|(index, _)| {
        let rest = &uri[index + 1..];
        let digits = rest
            .find(|character: char| !character.is_ascii_digit())
            .unwrap_or(rest.len());
        rest[digits..]
            .starts_with(DEVICE_ID_END)
            .then_some(&rest[..digits])
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::io;
    use std::rc::Rc;

    use serde_json::json;

    use super::*;
    use crate::configuration::tests::success_answer;
    use crate::configuration::{FLAG_PATH, RESOURCES_PATH, file_request};
    use crate::fake::FakeRemote;
    use crate::fixtures::{
        TOUCH_CONTENT_LENGTH_ANSWER, TOUCH_FINISHED_POLL_ANSWER, TOUCH_RESPONSE_WRITE_ANSWER,
    };
    use crate::proxy::tests::{NO_WAIT, poll_answer};

    /// An invented account id.
    const ACCOUNT: u32 = 1_234_567;

    /// An invented remote id.
    const REMOTE: u32 = 9_200_001;

    /// An invented device id.
    const DEVICE: u32 = 3_000_001;

    /// An invented content profile key of [`DEVICE`].
    const PROFILE_KEY: u32 = 3_000_002;

    /// An invented service id.
    const SERVICE: &str = "aaaaaaaaaaaaaaaaaaaaaa01";

    /// An invented station id, which also names the station's logo.
    const STATION: &str = "aaaaaaaaaaaaaaaaaaaaaa02";

    /// An invented picture of an activity, named by the account id and a guid.
    const PICTURE: &str = "1234567_00000000-0000-0000-0000-000000000001";

    /// The type `index.json` gives an image.
    const IMAGE_TYPE: &str = "image/png";

    /// The answer the test remote gives the request that starts the sync. The firmware's
    /// `startSync` answers with the status `200`, but its exact text is not measured.
    const SYNC_STARTED_ANSWER: &str = r#"Response,{"errorCode":"200","errorMessage":"OK"}"#;

    /// The status the firmware's `startSync` answers with while a sync is already running.
    const SYNC_IN_PROGRESS_ANSWER: &str =
        r#"Response,{"errorCode":"202","errorMessage":"Sync in progress"}"#;

    /// Returns the `index.json` entry of a resource of `kind` with `etag`.
    fn index_entry(kind: &str, etag: &str) -> Value {
        Value::String(json!({ "type": kind, "etag": etag }).to_string())
    }

    /// Returns an invented configuration of the account `account` whose activity list holds an
    /// activity named `activity`: every resource a full sync asks for, a user, device and service
    /// content resource. Its index also lists a station logo and an activity picture, whose bytes
    /// a backup does not hold.
    fn configuration(account: u32, activity: &str) -> Vec<ConfigurationFile> {
        let json = [
            (
                "ActivityList".to_owned(),
                json!({"Activities": [{"Id-": 1, "Name": activity}]}),
            ),
            (
                "DeviceList".to_owned(),
                json!({"DevicesWithFeatures": [{"Device": {"Id-": DEVICE, "ContentProfileKey": PROFILE_KEY}}]}),
            ),
            ("MapList".to_owned(), json!({"ButtonMaps": []})),
            (
                "Context".to_owned(),
                json!({"AccountId-": account, "GlobalRemoteUri": format!("svcs.example.com/res/globalremote/{REMOTE}")}),
            ),
            ("Settings".to_owned(), json!({"Settings": []})),
            ("ProtocolList".to_owned(), json!({"Protocols": []})),
            ("ContentUser".to_owned(), json!({"user": activity})),
            (format!("CD_{PROFILE_KEY}"), json!({"device": activity})),
            (format!("CS_{SERVICE}"), json!({"service": activity})),
        ];
        let mut index = serde_json::Map::new();
        let mut files = Vec::new();
        for (number, (name, content)) in json.iter().enumerate() {
            index.insert(
                name.clone(),
                index_entry(JSON_TYPE, &format!("{activity}-{number}")),
            );
            files.push(ConfigurationFile {
                name: format!("{name}.json"),
                content: content.to_string(),
            });
        }
        for name in [STATION, PICTURE] {
            index.insert(
                name.to_owned(),
                index_entry(IMAGE_TYPE, &format!("{activity}-{name}")),
            );
        }
        files.insert(
            0,
            ConfigurationFile {
                name: INDEX_FILE.to_owned(),
                content: Value::Object(index).to_string(),
            },
        );
        files
    }

    /// The backup the tests restore.
    fn backup() -> Vec<ConfigurationFile> {
        configuration(ACCOUNT, "Watch TV")
    }

    /// Returns the request of a full sync for `uri` with the entity tag `etag`.
    fn get(uri: &str, etag: &str) -> Value {
        json!({"uri": uri, "verb": "get", "etag": etag})
    }

    /// The requests a full sync of the invented configuration makes, as the firmware builds
    /// their URIs, in the order of its two phases.
    fn sync_requests() -> Vec<Value> {
        vec![
            get(
                &format!("harmony://Account/{ACCOUNT}/ActivityList"),
                "old-1",
            ),
            get(&format!("harmony://Account/{ACCOUNT}/DeviceList"), "old-2"),
            get(
                &format!("harmony://Account/{ACCOUNT}/MapList?excludeFunctionMaps=true"),
                "old-3",
            ),
            get(&format!("harmony://Remote/{REMOTE}/Context"), "old-4"),
            get(
                &format!("harmony://Account/{ACCOUNT}/Remote/{REMOTE}/Settings"),
                "old-5",
            ),
            get(
                &format!("harmony://Account/{ACCOUNT}/ProtocolList"),
                "old-6",
            ),
        ]
    }

    /// Returns a remote whose current configuration is `current`, which answers the start of the
    /// sync with `started`, and each poll with the next of `polls`, or with no requests once they
    /// are used up. Every other request gets the answer the measured Touch gave.
    fn remote(
        current: Vec<ConfigurationFile>,
        started: &'static str,
        polls: Vec<String>,
    ) -> FakeRemote {
        let polls = Rc::new(RefCell::new(VecDeque::from(polls)));
        FakeRemote::default()
            .with_file(FLAG_PATH, b"0")
            .with_hlapi(move |request| {
                if let Some(file) = current
                    .iter()
                    .find(|file| request == file_request(RESOURCES_PATH, &file.name))
                {
                    return success_answer(&json!(file.content));
                }
                if request == "vnd.logitech.setup/vnd.logitech.sync" {
                    return started.into();
                }
                if request.starts_with("vnd.logitech.proxy/vnd.logitech.request?read") {
                    return polls
                        .borrow_mut()
                        .pop_front()
                        .unwrap_or_else(|| poll_answer(&json!([])));
                }
                if request.starts_with("Content-Length: ") {
                    return TOUCH_CONTENT_LENGTH_ANSWER.into();
                }
                TOUCH_RESPONSE_WRITE_ANSWER.into()
            })
    }

    /// The polls of a full sync that the remote finishes: the configuration's requests, then the
    /// poll that ends it, as the measured Touch sent it.
    fn finishing_polls() -> Vec<String> {
        vec![
            poll_answer(&Value::Array(sync_requests())),
            TOUCH_FINISHED_POLL_ANSWER.to_owned(),
        ]
    }

    /// Returns the hlapi requests `remote` received, in order.
    fn hlapi_requests(remote: &FakeRemote) -> Vec<String> {
        remote
            .written
            .iter()
            .filter(|(path, _)| path == "/sys/hlapi")
            .map(|(_, content)| String::from_utf8_lossy(content).into_owned())
            .collect()
    }

    /// Restores [`backup`] onto `remote` with `keep_current`, and returns the outcome and the
    /// session, whose transport shows what was sent.
    fn run(
        remote: FakeRemote,
        keep_current: impl FnOnce(&[ConfigurationFile]) -> Result<(), Box<dyn StdError + Send + Sync>>,
        cancel: &AtomicBool,
    ) -> (Result<(), RestoreError>, Session<FakeRemote>) {
        let mut session = Session::connect(remote).unwrap();
        let answers = BackupAnswers::from_backup(&backup()).unwrap();
        let result = restore(&mut session, answers, keep_current, cancel, |_| {}, NO_WAIT);
        (result, session)
    }

    /// A restore reads and saves the current configuration, starts a full sync, answers the
    /// remote's requests and ends when the remote finishes. The developer flag is cleared before
    /// the sync starts.
    #[test]
    fn saves_the_current_configuration_and_runs_a_full_sync() {
        let current = configuration(ACCOUNT, "Listen to music");
        let saved = Rc::new(RefCell::new(None));
        let keep = Rc::clone(&saved);
        let (result, session) = run(
            remote(current.clone(), SYNC_STARTED_ANSWER, finishing_polls()),
            move |configuration| {
                *keep.borrow_mut() = Some(configuration.to_vec());
                Ok(())
            },
            &AtomicBool::new(false),
        );
        result.unwrap();
        let mut saved = saved.borrow().clone().unwrap();
        let mut expected = current;
        for configuration in [&mut saved, &mut expected] {
            configuration.sort_by(|one, other| one.name.cmp(&other.name));
        }
        assert_eq!(saved, expected);
        let remote = session.transport();

        let requests = hlapi_requests(remote);
        let start = requests
            .iter()
            .position(|request| request == "vnd.logitech.setup/vnd.logitech.sync")
            .unwrap();
        let last_flag_write = remote
            .written
            .iter()
            .rposition(|(path, _)| path == FLAG_PATH)
            .unwrap();
        assert_eq!(remote.written[last_flag_write].1, b"0");
        let start_written = remote
            .written
            .iter()
            .position(|(_, content)| content == b"vnd.logitech.setup/vnd.logitech.sync")
            .unwrap();
        assert!(last_flag_write < start_written);
        assert!(requests[start + 1..].iter().all(|request| {
            request.starts_with("vnd.logitech.proxy/") || request.starts_with("Content-Length: ")
        }));
    }

    /// When saving the current configuration fails, the sync never starts.
    #[test]
    fn starts_no_sync_when_the_current_configuration_is_not_saved() {
        let (result, session) = run(
            remote(backup(), SYNC_STARTED_ANSWER, finishing_polls()),
            |_| Err(Box::new(io::Error::other("disk full"))),
            &AtomicBool::new(false),
        );
        assert!(matches!(result, Err(RestoreError::CurrentNotSaved(_))));
        assert!(
            !hlapi_requests(session.transport())
                .iter()
                .any(|request| request.contains("sync"))
        );
    }

    /// A backup of another account never reaches the remote.
    #[test]
    fn starts_no_sync_for_a_backup_of_another_account() {
        let (result, session) = run(
            remote(
                configuration(ACCOUNT + 1, "Watch TV"),
                SYNC_STARTED_ANSWER,
                finishing_polls(),
            ),
            |_| Ok(()),
            &AtomicBool::new(false),
        );
        assert!(matches!(result, Err(RestoreError::OtherRemote)));
        assert!(
            !hlapi_requests(session.transport())
                .iter()
                .any(|request| request.contains("sync"))
        );
    }

    /// A remote that is already syncing refuses the start, and the restore stops with its status
    /// without answering the running sync's requests.
    #[test]
    fn stops_when_the_remote_does_not_start_the_sync() {
        let (result, session) = run(
            remote(backup(), SYNC_IN_PROGRESS_ANSWER, finishing_polls()),
            |_| Ok(()),
            &AtomicBool::new(false),
        );
        assert!(matches!(
            result,
            Err(RestoreError::NotStarted(Error::HlapiStatus { ref code })) if code == "202"
        ));
        assert!(
            !hlapi_requests(session.transport())
                .iter()
                .any(|request| request.starts_with("vnd.logitech.proxy/"))
        );
    }

    /// A remote that aborts the sync ends the restore with [`RestoreError::Aborted`].
    #[test]
    fn reports_a_sync_the_remote_aborts() {
        let polls = vec![poll_answer(
            &json!([{"uri": "proxy://Abort", "verb": "POST"}]),
        )];
        let (result, _) = run(
            remote(backup(), SYNC_STARTED_ANSWER, polls),
            |_| Ok(()),
            &AtomicBool::new(false),
        );
        assert!(matches!(result, Err(RestoreError::Aborted)));
    }

    /// A restore cancelled during the sync answers the next requests with the abort status, and
    /// ends as cancelled once the remote aborts.
    #[test]
    fn makes_the_remote_abort_when_cancelled_during_the_sync() {
        let cancel = AtomicBool::new(false);
        let mut lines = Vec::new();
        let mut progress = |line: &str| lines.push(line.to_owned());
        let mut restorer = Restorer {
            answers: BackupAnswers::from_backup(&backup()).unwrap(),
            cancel: &cancel,
            progress: &mut progress,
            aborting: false,
        };
        let first = &sync_requests()[0];
        assert_eq!(restorer.answer(first)["statusCode"], "200");
        cancel.store(true, Ordering::SeqCst);
        assert_eq!(restorer.answer(first)["statusCode"], "500");
        let ending = json!({"uri": "proxy://Abort", "verb": "POST"});
        assert_eq!(restorer.answer(&ending)["statusCode"], "200");
        drop(restorer);
        assert!(
            lines
                .iter()
                .all(|line| !line.contains(&ACCOUNT.to_string()))
        );
    }

    /// A request with another verb than `get` does not fit a full sync, so the restore makes the
    /// remote abort.
    #[test]
    fn makes_the_remote_abort_on_a_request_that_is_not_a_get() {
        let cancel = AtomicBool::new(false);
        let mut progress = |_: &str| {};
        let mut restorer = Restorer {
            answers: BackupAnswers::from_backup(&backup()).unwrap(),
            cancel: &cancel,
            progress: &mut progress,
            aborting: false,
        };
        let put = json!({"uri": "content://Device/1", "verb": "put", "resource": "%7B%7D"});
        assert_eq!(restorer.answer(&put)["statusCode"], "500");
        assert_eq!(restorer.answer(&sync_requests()[0])["statusCode"], "500");
    }

    /// Each `harmony://` request gets the backup's resource as JSON, with its entity tag.
    #[test]
    fn answers_each_configuration_resource_from_the_backup() {
        let backup = backup();
        let answers = BackupAnswers::from_backup(&backup).unwrap();
        for (request, name) in sync_requests().iter().zip(SYNCED_RESOURCES) {
            let answer = answers.answer(request);
            let file = json_file(&backup, &format!("{name}.json")).unwrap();
            assert_eq!(answer["statusCode"], "200", "{name}");
            assert_eq!(answer["uri"], request["uri"]);
            assert_eq!(answer["body-type"], "application/json");
            assert_eq!(answer["resource"], file, "{name}");
            assert!(answer["etag"].as_str().unwrap().starts_with("Watch TV-"));
        }
    }

    /// The content requests of the sync's second phase get the backup's resources by the names
    /// the firmware gives them.
    #[test]
    fn answers_content_by_the_firmware_names() {
        let answers = BackupAnswers::from_backup(&backup()).unwrap();
        let cases = [
            (
                "content://1.0/user;svcs.example.com/res//household/7654321-example/user/default"
                    .to_owned(),
                json!({"user": "Watch TV"}),
            ),
            (
                format!("content://1.0/device;svcs.example.com/res/device/{DEVICE}-example"),
                json!({"device": "Watch TV"}),
            ),
            (
                format!("content://1.0/service/{SERVICE}"),
                json!({"service": "Watch TV"}),
            ),
        ];
        for (uri, resource) in cases {
            let answer = answers.answer(&get(&uri, "old"));
            assert_eq!(answer["statusCode"], "200", "{uri}");
            assert_eq!(answer["body-type"], JSON_TYPE, "{uri}");
            assert_eq!(answer["resource"], resource, "{uri}");
        }
    }

    /// Every image request gets `304` with the request's entity tag, so the remote keeps its own
    /// copy of the image, although the backup's index lists it.
    #[test]
    fn tells_the_remote_to_keep_every_image() {
        let answers = BackupAnswers::from_backup(&backup()).unwrap();
        let uris = [
            format!("content-image://1.0/station/{STATION}/image;maxX=54;maxY=54;type=png"),
            format!("https://images.example.com/Activity/{PICTURE}.png"),
        ];
        for uri in uris {
            assert_eq!(
                answers.answer(&get(&uri, "kept")),
                json!({"statusCode": "304", "uri": uri, "etag": "kept"})
            );
        }
    }

    /// A request for a resource the backup does not hold gets `304` with the request's entity
    /// tag, so the remote keeps its own copy.
    #[test]
    fn tells_the_remote_to_keep_what_the_backup_does_not_hold() {
        let answers = BackupAnswers::from_backup(&backup()).unwrap();
        let answer = answers.answer(&get(
            &format!("harmony://Account/{ACCOUNT}/CapabilityList"),
            "kept",
        ));
        assert_eq!(
            answer,
            json!({"statusCode": "304", "uri": format!("harmony://Account/{ACCOUNT}/CapabilityList"), "etag": "kept"})
        );
    }

    /// The firmware's names of resources, worked out from its patterns for example URIs.
    #[test]
    fn names_resources_as_the_firmware_does() {
        assert_eq!(
            harmony_name("harmony://Account/1/MapList?excludeFunctionMaps=true").as_deref(),
            Some("MapList")
        );
        assert_eq!(
            device_id_in("content://1.0/device;a/b/3000001-x"),
            Some("3000001")
        );
    }

    /// A backup that lacks a resource a full sync asks for is refused before anything is sent.
    #[test]
    fn refuses_a_backup_without_a_synced_resource() {
        let mut backup = backup();
        backup.retain(|file| file.name != "MapList.json");
        assert!(matches!(
            BackupAnswers::from_backup(&backup),
            Err(RestoreError::InvalidBackup { .. })
        ));
    }
}
