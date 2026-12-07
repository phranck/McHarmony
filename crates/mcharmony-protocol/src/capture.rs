//! The capture mode: a reverse sync whose every hlapi exchange is stored, so that the formats
//! of the remote's configuration can be studied.
//!
//! The capture answers every request of the remote with success and no resource, so the host
//! hands the remote nothing of its own. The file holds the remote's real configuration and
//! account data, so it belongs outside the repository. The console only ever sees masked text.

use std::io::{self, Write};

use serde_json::{Value, json};

use crate::HidApi;
use crate::error::Error;
use crate::hid::HidTransport;
use crate::proxy::{
    ABORT_URI, FINISHED_URI, Outcome, ProxyHandler, ProxySettings, URI_KEY, new_session_id,
    reverse_sync, uri_of,
};
use crate::session::Session;
use crate::sysinfo::SysInfo;
use crate::transport::Transport;

/// The key of a record's kind in the capture file.
const RECORD_TYPE_KEY: &str = "type";

/// The kind of a record that holds one hlapi exchange.
const HLAPI_RECORD: &str = "hlapi";

/// The key of the request text in an hlapi record.
const REQUEST_KEY: &str = "request";

/// The key of the remote's raw answer in an hlapi record.
const ANSWER_KEY: &str = "answer";

/// The key of a request's verb in a poll answer, such as `get` or `put`.
const VERB_KEY: &str = "verb";

/// The key of the status code in an answer to a request of the remote.
const STATUS_CODE_KEY: &str = "statusCode";

/// The status code every request of the remote is answered with.
const SUCCESS_STATUS: &str = "200";

/// The key of the content type in an answer to a request of the remote.
const BODY_TYPE_KEY: &str = "body-type";

/// The content type Logitech's desktop app names in its answers.
const JSON_BODY_TYPE: &str = "application/json";

/// The key of the entity tag in an answer to a request of the remote.
const ETAG_KEY: &str = "etag";

/// What a masked part of a text is replaced with.
const MASK: &str = "***";

/// The shortest run of letters and digits that is masked when it contains a digit. Shorter runs
/// such as the `1` of `content://Device/1` stay readable.
const MASK_MIN_LENGTH: usize = 4;

/// The character that marks an email address, whose whole run is masked.
const EMAIL_MARK: char = '@';

/// Characters besides letters and digits that belong to one run, so that an email address or a
/// dotted id is masked as a whole.
const RUN_MARKS: [char; 4] = [EMAIL_MARK, '.', '_', '-'];

/// What went wrong during a capture.
#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    /// Talking to the remote failed.
    #[error(transparent)]
    Protocol(#[from] Error),

    /// Writing the capture file failed. The sync was still answered to its end.
    #[error("writing the capture file failed: {0}")]
    Write(#[source] io::Error),
}

/// What a finished capture reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureSummary {
    /// The remote the capture ran on, as `/sys/sysinfo` reported it.
    pub sysinfo: SysInfo,
    /// How the reverse sync ended.
    pub outcome: Outcome,
    /// How many hlapi exchanges the capture file holds.
    pub exchanges: usize,
}

/// Opens the first Harmony Touch in `api`'s device list, runs a reverse sync in the capture
/// mode, and writes one JSON line per hlapi exchange to `output`.
///
/// Before the sync, the handshake runs and `/sys/sysinfo` is read, which also refuses a remote
/// McHarmony does not support. `progress` receives one line per step for the console, with every
/// part that may name the account or the remote masked.
///
/// # Errors
///
/// Returns [`CaptureError::Protocol`] with every error of opening the device, the handshake,
/// `/sys/sysinfo` and the reverse sync, and [`CaptureError::Write`] when `output` fails.
pub fn capture_reverse_sync(
    api: &HidApi,
    output: impl Write,
    progress: impl FnMut(&str),
) -> Result<CaptureSummary, CaptureError> {
    let session = HidTransport::open(api).and_then(Session::connect)?;
    capture(session, output, progress, ProxySettings::default())
}

/// Runs the capture on a connected `session`, as [`capture_reverse_sync`] describes, with the
/// loop's timing taken from `settings`.
///
/// # Errors
///
/// As [`capture_reverse_sync`].
fn capture<T: Transport>(
    mut session: Session<T>,
    output: impl Write,
    mut progress: impl FnMut(&str),
    settings: ProxySettings,
) -> Result<CaptureSummary, CaptureError> {
    let sysinfo = session.read_sysinfo()?;
    progress(&format!(
        "{} with firmware {}",
        sysinfo.model.name(),
        sysinfo.firmware
    ));
    let mut recorder = Recorder {
        output,
        progress,
        exchanges: 0,
        write_error: None,
    };
    let outcome = reverse_sync(&mut session, &mut recorder, settings)?;
    let Recorder {
        mut output,
        exchanges,
        write_error,
        ..
    } = recorder;
    if let Some(error) = write_error {
        return Err(CaptureError::Write(error));
    }
    output.flush().map_err(CaptureError::Write)?;
    Ok(CaptureSummary {
        sysinfo,
        outcome,
        exchanges,
    })
}

/// The [`ProxyHandler`] of the capture mode: it stores every exchange and answers every request
/// with success.
struct Recorder<W, P> {
    /// Where the JSON lines go.
    output: W,
    /// Receives the masked console lines.
    progress: P,
    /// How many exchanges were written.
    exchanges: usize,
    /// The first error `output` reported. After it, nothing more is written, and the sync is
    /// still answered to its end, so that the remote is not left in the middle of it.
    write_error: Option<io::Error>,
}

impl<W: Write, P: FnMut(&str)> ProxyHandler for Recorder<W, P> {
    /// Writes the exchange as one JSON line, unless an earlier write failed.
    fn exchanged(&mut self, request: &str, answer: &str) {
        if self.write_error.is_some() {
            return;
        }
        let record = json!({
            RECORD_TYPE_KEY: HLAPI_RECORD,
            REQUEST_KEY: request,
            ANSWER_KEY: answer,
        });
        match writeln!(self.output, "{record}") {
            Ok(()) => self.exchanges += 1,
            Err(error) => self.write_error = Some(error),
        }
    }

    /// Shows the request masked and answers it with [`answer_to`].
    fn answer(&mut self, request: &Value) -> Value {
        let verb = request
            .get(VERB_KEY)
            .and_then(Value::as_str)
            .unwrap_or_default();
        (self.progress)(&mask(&format!("{verb} {}", uri_of(request))));
        answer_to(request)
    }
}

/// Returns the capture mode's answer to one `request` of the remote: success and the URI, and
/// for every request but the sync's end also the content type and a fresh entity tag, as
/// Logitech's desktop app answers a request it has nothing for. No answer carries a resource.
fn answer_to(request: &Value) -> Value {
    let uri = uri_of(request);
    if uri == FINISHED_URI || uri == ABORT_URI {
        json!({ STATUS_CODE_KEY: SUCCESS_STATUS, URI_KEY: uri })
    } else {
        json!({
            STATUS_CODE_KEY: SUCCESS_STATUS,
            URI_KEY: uri,
            BODY_TYPE_KEY: JSON_BODY_TYPE,
            ETAG_KEY: new_session_id(),
        })
    }
}

/// Replaces every part of `text` that may name the account or the remote with [`MASK`]: each
/// run of letters, digits and [`RUN_MARKS`] that contains [`EMAIL_MARK`], or that contains a
/// digit and is at least [`MASK_MIN_LENGTH`] characters long.
pub(crate) fn mask(text: &str) -> String {
    let mut masked = String::with_capacity(text.len());
    let mut run = String::new();
    for character in text.chars() {
        if character.is_alphanumeric() || RUN_MARKS.contains(&character) {
            run.push(character);
        } else {
            push_masked(&mut masked, &run);
            run.clear();
            masked.push(character);
        }
    }
    push_masked(&mut masked, &run);
    masked
}

/// Appends `run` to `masked`, or [`MASK`] in its place when `run` may name the account or the
/// remote.
fn push_masked(masked: &mut String, run: &str) {
    let names_someone = run.contains(EMAIL_MARK)
        || (run.chars().count() >= MASK_MIN_LENGTH
            && run.chars().any(|character| character.is_ascii_digit()));
    masked.push_str(if names_someone { MASK } else { run });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::fake::FakeRemote;
    use crate::fixtures::{TOUCH_FIRMWARE, touch_sysinfo};
    use crate::proxy::tests::{poll_answer, scripted_remote};
    use crate::sysinfo::SYSINFO_PATH;

    /// Settings that never wait, so that tests run at once.
    const NO_WAIT: ProxySettings = ProxySettings {
        poll_interval: Duration::ZERO,
        max_empty_polls: 1,
    };

    /// A device request with an invented id, as a poll answer may carry it.
    const DEVICE_URI: &str = "content://Account/123456/Device/1";

    /// Returns a session with a remote that offers the measured `/sys/sysinfo` and answers one
    /// poll with a device request and the next with the sync's end.
    fn capture_session() -> Session<FakeRemote> {
        let remote = scripted_remote(vec![
            poll_answer(
                &json!([{"uri": DEVICE_URI, "verb": "put", "resource": "%7B%22a%22%3A1%7D"}]),
            ),
            poll_answer(&json!([{"uri": FINISHED_URI, "verb": "get"}])),
        ]);
        Session::connect(remote.with_file(SYSINFO_PATH, touch_sysinfo().as_bytes())).unwrap()
    }

    /// Every hlapi exchange becomes one JSON line, and the poll answers keep each request with
    /// its resource exactly as the remote sent it.
    #[test]
    fn writes_every_exchange_as_one_json_line() {
        let mut output = Vec::new();
        let summary = capture(capture_session(), &mut output, |_| {}, NO_WAIT).unwrap();
        assert_eq!(summary.outcome, Outcome::Finished);
        assert_eq!(summary.sysinfo.firmware, TOUCH_FIRMWARE);

        let records: Vec<Value> = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 7);
        assert_eq!(summary.exchanges, 7);
        assert!(records.iter().all(|record| record["type"] == "hlapi"));
        let first_poll = &records[1];
        assert!(
            first_poll["answer"]
                .as_str()
                .unwrap()
                .contains("%7B%22a%22%3A1%7D")
        );
    }

    /// A request is answered with success, its URI, the content type and an entity tag, and
    /// never with a resource. The sync's end gets the status and the URI only.
    #[test]
    fn answers_with_success_and_no_resource() {
        let answer = answer_to(&json!({"uri": DEVICE_URI, "verb": "get"}));
        assert_eq!(answer["statusCode"], "200");
        assert_eq!(answer["uri"], DEVICE_URI);
        assert_eq!(answer["body-type"], "application/json");
        assert!(answer["etag"].is_string());
        assert!(answer.get("resource").is_none());

        let end = answer_to(&json!({"uri": FINISHED_URI}));
        assert_eq!(end, json!({"statusCode": "200", "uri": FINISHED_URI}));
    }

    /// The console sees each request masked.
    #[test]
    fn shows_progress_masked() {
        let mut lines = Vec::new();
        capture(
            capture_session(),
            io::sink(),
            |line| lines.push(line.to_owned()),
            NO_WAIT,
        )
        .unwrap();
        assert!(lines.contains(&"put content://Account/***/Device/1".to_owned()));
        assert!(lines.iter().all(|line| !line.contains("123456")));
    }

    /// Ids, email addresses and guids are masked, short words and numbers stay.
    #[test]
    fn masks_what_may_name_the_account_or_the_remote() {
        assert_eq!(
            mask("get content://Account/123456/User/jane.doe@example.com?x=ab12-cd34"),
            "get content://Account/***/User/***?x=***"
        );
        assert_eq!(mask("put content://Device/1"), "put content://Device/1");
    }

    /// A failing capture file stops the writing, not the sync, and the capture reports the
    /// error once the remote has finished.
    #[test]
    fn finishes_the_sync_when_the_file_fails() {
        /// A writer that refuses everything.
        struct Broken;
        impl Write for Broken {
            /// Refuses the bytes.
            fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("disk full"))
            }
            /// Has nothing to flush.
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut lines = Vec::new();
        let result = capture(
            capture_session(),
            Broken,
            |line| lines.push(line.to_owned()),
            NO_WAIT,
        );
        assert!(matches!(result, Err(CaptureError::Write(_))));
        assert!(lines.contains(&format!("get {FINISHED_URI}")));
    }
}
