//! The capture mode: a reverse sync whose every hlapi exchange is stored, so that what the remote
//! sends during it can be studied.
//!
//! The capture answers every request of the remote with [`answer_without_resource`], so the host
//! hands the remote nothing of its own. The file may hold the remote's configuration and account
//! data, so it belongs outside the repository. Each exchange reaches the file as soon as it
//! happened, so an interrupted run leaves every exchange up to the interrupt. The console only
//! ever sees masked text.

use std::io::{self, Write};

use serde_json::{Value, json};

use crate::error::Error;
use crate::proxy::{
    Outcome, ProxyHandler, ProxySettings, answer_without_resource, reverse_sync, uri_of,
};
use crate::session::Session;
use crate::sysinfo::SysInfo;
use crate::transport::Transport;
use crate::{HidApi, open_touch};

/// The key of a record's kind in the capture file.
const RECORD_TYPE_KEY: &str = "type";

/// The kind of a record that holds one hlapi exchange.
const HLAPI_RECORD: &str = "hlapi";

/// The key of the request text in an hlapi record.
const REQUEST_KEY: &str = "request";

/// The key of the remote's raw answer in an hlapi record.
const ANSWER_KEY: &str = "answer";

/// The key of a request's verb in a poll answer, such as `get`, `put` or `POST`.
const VERB_KEY: &str = "verb";

/// What a masked part of a text is replaced with.
pub(crate) const MASK: &str = "***";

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
/// mode, and writes one JSON line per hlapi exchange to `output`, flushing it after each line.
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
    let (session, sysinfo) = open_touch(api)?;
    capture(session, sysinfo, output, progress, ProxySettings::default())
}

/// Runs the capture on a connected `session` with the remote `sysinfo` describes, as
/// [`capture_reverse_sync`] describes, with the loop's timing taken from `settings`.
///
/// # Errors
///
/// Returns [`CaptureError::Protocol`] with every error of the reverse sync, and
/// [`CaptureError::Write`] when `output` fails.
fn capture<T: Transport>(
    mut session: Session<T>,
    sysinfo: SysInfo,
    output: impl Write,
    mut progress: impl FnMut(&str),
    settings: ProxySettings,
) -> Result<CaptureSummary, CaptureError> {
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
    if let Some(error) = recorder.write_error {
        return Err(CaptureError::Write(error));
    }
    Ok(CaptureSummary {
        sysinfo,
        outcome,
        exchanges: recorder.exchanges,
    })
}

/// The [`ProxyHandler`] of the capture mode: it stores every exchange and answers every request
/// with [`answer_without_resource`].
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
    /// Writes the exchange as one JSON line in a single write and flushes it, unless an earlier
    /// write failed.
    fn exchanged(&mut self, request: &str, answer: &str) {
        if self.write_error.is_some() {
            return;
        }
        let record = json!({
            RECORD_TYPE_KEY: HLAPI_RECORD,
            REQUEST_KEY: request,
            ANSWER_KEY: answer,
        });
        let line = format!("{record}\n");
        match self
            .output
            .write_all(line.as_bytes())
            .and_then(|()| self.output.flush())
        {
            Ok(()) => self.exchanges += 1,
            Err(error) => self.write_error = Some(error),
        }
    }

    /// Shows the request masked and answers it with [`answer_without_resource`].
    fn answer(&mut self, request: &Value) -> Value {
        let verb = request
            .get(VERB_KEY)
            .and_then(Value::as_str)
            .unwrap_or_default();
        (self.progress)(&mask(&format!("{verb} {}", uri_of(request))));
        answer_without_resource(request)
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
    use super::*;
    use crate::fake::FakeRemote;
    use crate::fixtures::{TOUCH_FINISHED_POLL_ANSWER, TOUCH_FIRMWARE, touch_sysinfo};
    use crate::proxy::tests::{NO_WAIT, poll_answer, scripted_remote};
    use crate::sysinfo::SYSINFO_PATH;

    /// Settings that never wait and give up after the first empty poll.
    const ONE_EMPTY_POLL: ProxySettings = ProxySettings {
        max_empty_polls: 1,
        ..NO_WAIT
    };

    /// A device request with an invented id, as a poll answer may carry it.
    const DEVICE_URI: &str = "content://Account/123456/Device/1";

    /// The console line of the poll answer the Touch sent.
    const FINISHED_LINE: &str = "POST proxy://Finished";

    /// Returns a session and its `/sys/sysinfo` for a remote that offers the measured
    /// `/sys/sysinfo`, answers one poll with a device request and the next with the poll answer
    /// the Touch sent for the sync's end.
    fn capture_session() -> (Session<FakeRemote>, SysInfo) {
        let remote = scripted_remote(vec![
            poll_answer(
                &json!([{"uri": DEVICE_URI, "verb": "put", "resource": "%7B%22a%22%3A1%7D"}]),
            ),
            TOUCH_FINISHED_POLL_ANSWER.to_owned(),
        ]);
        Session::identify(remote.with_file(SYSINFO_PATH, touch_sysinfo().as_bytes())).unwrap()
    }

    /// Runs the capture on [`capture_session`] into `output`, with `progress` for the console.
    fn run(output: impl Write, progress: impl FnMut(&str)) -> Result<CaptureSummary, CaptureError> {
        let (session, sysinfo) = capture_session();
        capture(session, sysinfo, output, progress, ONE_EMPTY_POLL)
    }

    /// A writer that keeps what was flushed, one entry per flush.
    #[derive(Default)]
    struct FlushLog {
        /// Bytes written since the last flush.
        pending: Vec<u8>,
        /// What each flush made durable, in order.
        flushed: Vec<String>,
    }

    impl Write for FlushLog {
        /// Keeps the bytes until the next flush.
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.pending.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        /// Moves the pending bytes into a new entry.
        fn flush(&mut self) -> io::Result<()> {
            let pending = std::mem::take(&mut self.pending);
            self.flushed
                .push(String::from_utf8(pending).map_err(io::Error::other)?);
            Ok(())
        }
    }

    /// Every hlapi exchange becomes one JSON line, flushed as soon as it is written, and the
    /// poll answers keep each request with its resource exactly as the remote sent it.
    #[test]
    fn writes_and_flushes_every_exchange_as_one_json_line() {
        let mut output = FlushLog::default();
        let summary = run(&mut output, |_| {}).unwrap();
        assert_eq!(summary.outcome, Outcome::Finished);
        assert_eq!(summary.sysinfo.firmware, TOUCH_FIRMWARE);
        assert_eq!(summary.exchanges, 7);
        assert_eq!(output.flushed.len(), 7);
        assert_eq!(output.pending, b"");

        let records: Vec<Value> = output
            .flushed
            .iter()
            .map(|line| {
                assert_eq!(line.matches('\n').count(), 1);
                serde_json::from_str(line).unwrap()
            })
            .collect();
        assert!(records.iter().all(|record| record["type"] == "hlapi"));
        assert!(
            records[1]["answer"]
                .as_str()
                .unwrap()
                .contains("%7B%22a%22%3A1%7D")
        );
        assert_eq!(records[4]["answer"], TOUCH_FINISHED_POLL_ANSWER);
    }

    /// The console sees each request masked.
    #[test]
    fn shows_progress_masked() {
        let mut lines = Vec::new();
        run(io::sink(), |line| lines.push(line.to_owned())).unwrap();
        assert!(lines.contains(&"put content://Account/***/Device/1".to_owned()));
        assert!(lines.contains(&FINISHED_LINE.to_owned()));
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
        let result = run(Broken, |line| lines.push(line.to_owned()));
        assert!(matches!(result, Err(CaptureError::Write(_))));
        assert!(lines.contains(&FINISHED_LINE.to_owned()));
    }
}
