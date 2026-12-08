//! The proxy loop of a sync: the remote asks the host for resources through hlapi requests, and
//! the host answers them.
//!
//! The steps follow `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, section "The sync is a proxy".
//! A [`ProxyHandler`] sees every exchange and decides what each request is answered with, and
//! this module owns the format of those answers.

use std::collections::hash_map::RandomState;
use std::fmt::Write as _;
use std::hash::{BuildHasher, Hasher};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::configuration::JSON_TYPE;
use crate::error::Error;
use crate::hlapi::{SUCCESS_CODE, check_success, exchange, parse_answer};
use crate::session::{BurstEnd, Session};
use crate::transport::Transport;

/// The request that starts a reverse sync, in which the remote sends the host what changed on
/// it.
const REVERSE_SYNC_REQUEST: &str = "vnd.logitech.setup/vnd.logitech.syncRemoteChanges";

/// The request that starts a full sync, in which the remote asks the host for its whole
/// configuration. Logitech's desktop app sends it in its `syncRemote` operation.
pub(crate) const FULL_SYNC_REQUEST: &str = "vnd.logitech.setup/vnd.logitech.sync";

/// The status that tells the remote a resource has not changed, so that it keeps the copy it
/// holds. The firmware copies its stored resource for it.
const NOT_MODIFIED_CODE: &str = "304";

/// The status of an answer that makes the remote abort the sync. The firmware takes every code
/// from `400` to `599` on a request for a configuration resource as a failure and aborts.
const ABORT_CODE: &str = "500";

/// The key of the resource in an answer to a request of the remote.
const RESOURCE_KEY: &str = "resource";

/// The request that fetches the next requests of the remote, followed by the session id.
pub(crate) const PROXY_READ_PREFIX: &str =
    "vnd.logitech.proxy/vnd.logitech.request?read&sessionId=";

/// The request that hands the answers back to the remote, followed by the session id,
/// [`RESPONSES_ARGUMENT`] and the URL-encoded answers.
pub(crate) const PROXY_WRITE_PREFIX: &str =
    "vnd.logitech.proxy/vnd.logitech.response?write&sessionId=";

/// The argument of a [`PROXY_WRITE_PREFIX`] request that carries the URL-encoded answers.
const RESPONSES_ARGUMENT: &str = "&responses=";

/// The request that announces the length of the URL-encoded answers before they are written,
/// followed by that length in bytes.
pub(crate) const CONTENT_LENGTH_PREFIX: &str = "Content-Length: ";

/// The URI of the request with which the remote ends the sync.
const FINISHED_URI: &str = "proxy://Finished";

/// The URI of the request with which the remote aborts the sync.
const ABORT_URI: &str = "proxy://Abort";

/// How long Logitech's desktop app waits after a poll that brought no requests.
const POLL_INTERVAL: Duration = Duration::from_secs(3);

/// How many polls without requests Logitech's desktop app makes before it gives up.
const MAX_EMPTY_POLLS: usize = 20;

/// How many polls with requests the loop answers before it stops on its own. Logitech's desktop
/// app sets no such limit. It keeps a remote that never sends [`FINISHED_URI`] from holding the
/// loop forever, and lies far above the rounds a sync of about 20 seconds can take.
pub(crate) const MAX_ROUNDS: usize = 500;

/// The key of the request list in the JSON text a poll answer carries under [`RESULT_KEY`].
const REQUESTS_KEY: &str = "requests";

/// The key of the result in a poll answer.
const RESULT_KEY: &str = "result";

/// The key of a request's or an answer's URI.
const URI_KEY: &str = "uri";

/// The key of the answers list in what the host writes back.
const RESPONSES_KEY: &str = "responses";

/// The key of a request's verb, such as `get`, `put` or `POST`.
const VERB_KEY: &str = "verb";

/// The key of the status code in an answer to a request of the remote.
pub(crate) const STATUS_CODE_KEY: &str = "statusCode";

/// The key of the content type in an answer to a request of the remote.
const BODY_TYPE_KEY: &str = "body-type";

/// The key of the entity tag in an answer to a request of the remote, and of a resource in
/// `index.json`.
pub(crate) const ETAG_KEY: &str = "etag";

/// Bytes that `encodeURIComponent` leaves as they are, besides ASCII letters and digits.
const UNRESERVED_MARKS: &[u8] = b"-_.!~*'()";

/// Groups of hex digits in a session id, which follows the 8-4-4-4-12 form of Logitech's
/// `newGuid`.
const SESSION_ID_GROUPS: [usize; 5] = [8, 4, 4, 4, 12];

/// Bits per hex digit.
const HEX_DIGIT_BITS: u32 = 4;

/// Hex digits of one random `u64` word, with leading zeros kept.
const HEX_DIGITS_PER_WORD: usize = (u64::BITS / HEX_DIGIT_BITS) as usize;

/// Separator between the groups of a session id.
const SESSION_ID_SEPARATOR: char = '-';

/// How the loop ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The remote sent `proxy://Finished`, and its answer was written back.
    Finished,
    /// The remote sent `proxy://Abort`, and its answer was written back.
    Aborted,
    /// As many polls in a row as Logitech's desktop app makes brought no requests.
    Idle,
    /// The loop answered its limit of polls with requests without the remote ending the sync.
    RoundLimit,
}

/// Decides how the loop answers and sees everything it exchanges.
pub(crate) trait ProxyHandler {
    /// Called with the text of every hlapi request the loop wrote and the raw answer the remote
    /// gave, in order.
    fn exchanged(&mut self, request: &str, answer: &str);

    /// Returns the answer object to one `request` of a poll answer. The loop writes the
    /// answers of one poll back together, in the order of the requests.
    fn answer(&mut self, request: &Value) -> Value;
}

/// The timing of the loop, which tests shorten.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ProxySettings {
    /// How long to wait after a poll without requests. [`POLL_INTERVAL`] by default.
    pub(crate) poll_interval: Duration,
    /// How many polls without requests end the loop. [`MAX_EMPTY_POLLS`] by default.
    pub(crate) max_empty_polls: usize,
}

impl Default for ProxySettings {
    /// The timing of Logitech's desktop app.
    fn default() -> Self {
        Self {
            poll_interval: POLL_INTERVAL,
            max_empty_polls: MAX_EMPTY_POLLS,
        }
    }
}

/// Starts a reverse sync and answers the remote's requests until it ends the sync.
///
/// Sends [`REVERSE_SYNC_REQUEST`], whatever status its answer carries, then answers the polls
/// as [`answer_polls`] does.
///
/// # Errors
///
/// Returns the errors of the hlapi exchanges, [`Error::HlapiAnswer`] when an answer is not
/// `Response,` and JSON or a poll's result has an unknown form, and [`Error::HlapiStatus`] when a
/// poll or a written answer is not acknowledged with success.
pub(crate) fn reverse_sync<T: Transport>(
    session: &mut Session<T>,
    handler: &mut impl ProxyHandler,
    settings: ProxySettings,
) -> Result<Outcome, Error> {
    send(session, handler, REVERSE_SYNC_REQUEST, BurstEnd::Plain)?;
    answer_polls(session, handler, settings)
}

/// Starts a full sync, in which the remote asks the host for its whole configuration. The
/// caller answers its requests with [`answer_polls`].
///
/// Sends [`FULL_SYNC_REQUEST`], which the firmware answers with [`SUCCESS_CODE`] once it has
/// started the sync and with `202` while one is already running. Logitech's desktop app also
/// sets the remote's clock before this request. McHarmony does not send it, and whether the sync
/// depends on the clock is not known.
///
/// # Errors
///
/// Returns [`Error::HlapiStatus`] when the remote does not start the sync, and the errors of
/// [`exchange`] and [`parse_answer`].
pub(crate) fn start_full_sync<T: Transport>(
    session: &mut Session<T>,
    handler: &mut impl ProxyHandler,
) -> Result<(), Error> {
    post(session, handler, FULL_SYNC_REQUEST, BurstEnd::Plain).map(|_| ())
}

/// Answers the remote's requests of a running sync until it ends the sync.
///
/// Polls with [`PROXY_READ_PREFIX`] and a fresh session id. A poll with requests gets the
/// answers `handler` gives, announced with [`CONTENT_LENGTH_PREFIX`] and written with
/// [`PROXY_WRITE_PREFIX`] under the poll's session id. Polls go out as plain bursts, and the
/// announcement and the answers with a done packet, as Logitech's desktop app does. `settings`
/// sets the wait after an empty poll and how many empty polls in a row end the loop. After
/// [`MAX_ROUNDS`] polls with requests the loop stops.
///
/// # Errors
///
/// As [`reverse_sync`].
pub(crate) fn answer_polls<T: Transport>(
    session: &mut Session<T>,
    handler: &mut impl ProxyHandler,
    settings: ProxySettings,
) -> Result<Outcome, Error> {
    let mut rounds = 0;
    let mut empty_polls = 0;
    while rounds < MAX_ROUNDS {
        let session_id = new_session_id();
        let poll = post(
            session,
            handler,
            &format!("{PROXY_READ_PREFIX}{session_id}"),
            BurstEnd::Plain,
        )?;
        let requests = requests_of(&poll)?;
        if requests.is_empty() {
            empty_polls += 1;
            if empty_polls >= settings.max_empty_polls {
                return Ok(Outcome::Idle);
            }
            thread::sleep(settings.poll_interval);
            continue;
        }
        empty_polls = 0;

        let answers: Vec<Value> = requests
            .iter()
            .map(|request| handler.answer(request))
            .collect();
        let encoded = url_encode(&json!({ RESPONSES_KEY: answers }).to_string());
        post(
            session,
            handler,
            &format!("{CONTENT_LENGTH_PREFIX}{}", encoded.len()),
            BurstEnd::DonePacket,
        )?;
        post(
            session,
            handler,
            &format!("{PROXY_WRITE_PREFIX}{session_id}{RESPONSES_ARGUMENT}{encoded}"),
            BurstEnd::DonePacket,
        )?;
        if let Some(outcome) = requests
            .iter()
            .find_map(|request| ending_of(uri_of(request)))
        {
            return Ok(outcome);
        }
        rounds += 1;
    }
    Ok(Outcome::RoundLimit)
}

/// Returns the answer to one `request` of the remote that hands it no resource, in the form
/// Logitech's desktop app writes.
///
/// `proxy://Finished` and `proxy://Abort` get the status [`SUCCESS_CODE`] and the URI, as the
/// desktop app's `serviceResponseFinished` writes them. Every other request gets the status
/// [`SUCCESS_CODE`], the URI, [`JSON_TYPE`] and a fresh entity tag, which is what the
/// desktop app's `parseResponse` writes when a cloud call brought no resource. The desktop app
/// writes no other status code.
pub(crate) fn answer_without_resource(request: &Value) -> Value {
    let uri = uri_of(request);
    if ending_of(uri).is_some() {
        json!({ STATUS_CODE_KEY: SUCCESS_CODE, URI_KEY: uri })
    } else {
        json!({
            STATUS_CODE_KEY: SUCCESS_CODE,
            URI_KEY: uri,
            BODY_TYPE_KEY: JSON_TYPE,
            ETAG_KEY: new_entity_tag(),
        })
    }
}

/// Returns the answer that hands the remote the JSON `resource` for `request`, with the status
/// [`SUCCESS_CODE`], the request's URI, [`JSON_TYPE`] and `etag`, in the form of the desktop
/// app's `parseResponse`, which sends a JSON resource as the parsed object.
pub(crate) fn answer_with_resource(request: &Value, etag: &str, resource: &Value) -> Value {
    json!({
        STATUS_CODE_KEY: SUCCESS_CODE,
        URI_KEY: uri_of(request),
        BODY_TYPE_KEY: JSON_TYPE,
        ETAG_KEY: etag,
        RESOURCE_KEY: resource,
    })
}

/// Returns the answer that tells the remote the resource of `request` has not changed, with
/// [`NOT_MODIFIED_CODE`], the URI and the entity tag the request carried, or a fresh one when it
/// carried none, because the firmware's content handler needs one.
pub(crate) fn answer_unchanged(request: &Value) -> Value {
    let etag = request
        .get(ETAG_KEY)
        .and_then(Value::as_str)
        .map_or_else(new_entity_tag, str::to_owned);
    json!({ STATUS_CODE_KEY: NOT_MODIFIED_CODE, URI_KEY: uri_of(request), ETAG_KEY: etag })
}

/// Returns the answer that makes the remote abort the sync: [`ABORT_CODE`] and the URI of
/// `request`.
pub(crate) fn answer_aborting(request: &Value) -> Value {
    json!({ STATUS_CODE_KEY: ABORT_CODE, URI_KEY: uri_of(request) })
}

/// Returns whether `request` is the one with which the remote ends or aborts the sync.
pub(crate) fn ends_the_sync(request: &Value) -> bool {
    ending_of(uri_of(request)).is_some()
}

/// Returns the status code of an answer to a request of the remote, or an empty text when it
/// has none.
pub(crate) fn status_of(answer: &Value) -> &str {
    answer
        .get(STATUS_CODE_KEY)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// Returns the verb of `request`, such as `get`, `put` or `POST`, or an empty text when it has
/// none.
pub(crate) fn verb_of(request: &Value) -> &str {
    request
        .get(VERB_KEY)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// Returns the URI of a request or an answer object, or an empty text when it has none.
pub(crate) fn uri_of(object: &Value) -> &str {
    object
        .get(URI_KEY)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// Writes `request` framed as `end`, shows the exchange to `handler`, and returns the parsed
/// answer, whatever status code it carries.
///
/// # Errors
///
/// Returns the errors of [`exchange`] and [`parse_answer`].
fn send<T: Transport>(
    session: &mut Session<T>,
    handler: &mut impl ProxyHandler,
    request: &str,
    end: BurstEnd,
) -> Result<Value, Error> {
    let answer = exchange(session, request, end)?;
    handler.exchanged(request, &answer);
    parse_answer(&answer)
}

/// Sends `request` like [`send`] and returns the parsed answer once it carries the success code.
///
/// # Errors
///
/// Returns the errors of [`send`] and [`check_success`].
fn post<T: Transport>(
    session: &mut Session<T>,
    handler: &mut impl ProxyHandler,
    request: &str,
    end: BurstEnd,
) -> Result<Value, Error> {
    let value = send(session, handler, request, end)?;
    check_success(&value)?;
    Ok(value)
}

/// Returns the requests of a poll answer. The Touch sends the request list as a JSON text in
/// [`RESULT_KEY`], so that text is parsed. An answer without a result, or with `null`, holds no
/// requests.
///
/// # Errors
///
/// Returns [`Error::HlapiAnswer`] when the result is neither absent, `null` nor a JSON text with
/// a [`REQUESTS_KEY`] list, so that an unknown form stops the loop instead of passing as empty.
fn requests_of(poll: &Value) -> Result<Vec<Value>, Error> {
    match poll.get(RESULT_KEY) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::String(text)) => serde_json::from_str::<Value>(text)
            .ok()
            .and_then(|result| result.get(REQUESTS_KEY).and_then(Value::as_array).cloned())
            .ok_or(Error::HlapiAnswer),
        Some(_) => Err(Error::HlapiAnswer),
    }
}

/// Returns how the loop ends when the remote sent a request with `uri`, or `None` when the
/// request does not end the sync.
fn ending_of(uri: &str) -> Option<Outcome> {
    match uri {
        FINISHED_URI => Some(Outcome::Finished),
        ABORT_URI => Some(Outcome::Aborted),
        _ => None,
    }
}

/// Encodes `text` as JavaScript's `encodeURIComponent` does: ASCII letters, digits and
/// [`UNRESERVED_MARKS`] stay, every other byte of the UTF-8 form becomes `%` and two uppercase
/// hex digits.
fn url_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for &byte in text.as_bytes() {
        if byte.is_ascii_alphanumeric() || UNRESERVED_MARKS.contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            // Writing into a `String` cannot fail.
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// Returns a fresh session id for a poll, in the form [`new_guid`] makes.
pub(crate) fn new_session_id() -> String {
    new_guid()
}

/// Returns a fresh entity tag for an answer whose resource has none of its own, in the form
/// [`new_guid`] makes.
pub(crate) fn new_entity_tag() -> String {
    new_guid()
}

/// Returns a fresh id in the 8-4-4-4-12 hex form of Logitech's `newGuid`. The digits come from
/// the random keys of the standard library's `RandomState`, which is unpredictable enough for an
/// id that only has to differ from the last one.
fn new_guid() -> String {
    let digit_count: usize = SESSION_ID_GROUPS.iter().sum();
    let mut digits = String::with_capacity(digit_count);
    while digits.len() < digit_count {
        // Every `RandomState` gets fresh keys, so each finished hasher yields a new random word.
        let word = RandomState::new().build_hasher().finish();
        // Writing into a `String` cannot fail.
        let _ = write!(digits, "{word:0HEX_DIGITS_PER_WORD$x}");
    }
    let mut id = String::with_capacity(digit_count + SESSION_ID_GROUPS.len());
    let mut start = 0;
    for width in SESSION_ID_GROUPS {
        if start > 0 {
            id.push(SESSION_ID_SEPARATOR);
        }
        id.push_str(&digits[start..start + width]);
        start += width;
    }
    id
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use super::*;
    use crate::fake::FakeRemote;
    use crate::fixtures::{
        TOUCH_CONTENT_LENGTH_ANSWER, TOUCH_FINISHED_POLL_ANSWER, TOUCH_RESPONSE_WRITE_ANSWER,
        TOUCH_REVERSE_SYNC_ANSWER,
    };
    use crate::frame::{BURST_COUNT_WIDTH_OFFSET, BYTE_WIDTH, Command, SHORT_WIDTH};
    use crate::hlapi::HLAPI_PATH;

    /// The `mime` of a poll answer as the Touch writes it, with `/` written `\/`.
    const POLL_MIME: &str = r"vnd.logitech.proxy\/vnd.logitech.request?read";

    /// Settings that never wait, so that tests run at once.
    pub(crate) const NO_WAIT: ProxySettings = ProxySettings {
        poll_interval: Duration::ZERO,
        max_empty_polls: MAX_EMPTY_POLLS,
    };

    /// A handler that logs every request the loop wrote and answers with the status and the URI.
    #[derive(Default)]
    struct RequestLog {
        /// The requests the loop wrote, in order.
        requests: Vec<String>,
    }

    impl ProxyHandler for RequestLog {
        /// Logs the request.
        fn exchanged(&mut self, request: &str, _answer: &str) {
            self.requests.push(request.to_owned());
        }

        /// Answers with the status and the URI only.
        fn answer(&mut self, request: &Value) -> Value {
            json!({"statusCode": "200", "uri": uri_of(request)})
        }
    }

    /// Writes every `/` of the JSON text `json` as `\/`, as the Touch does.
    fn escape_slashes(json: &str) -> String {
        json.replace('/', r"\/")
    }

    /// Wraps the request list `requests` into a poll answer in the form of
    /// [`TOUCH_FINISHED_POLL_ANSWER`]: the list is a JSON text inside `result`, the answer names
    /// the request in `mime`, and every `/` is written `\/` at both levels.
    pub(crate) fn poll_answer(requests: &Value) -> String {
        let result = escape_slashes(&json!({ REQUESTS_KEY: requests }).to_string());
        let result = escape_slashes(&Value::String(result).to_string());
        format!(
            r#"Response,{{"errorMessage":"OK","mime":"{POLL_MIME}","result":{result},"errorCode":"200"}}"#
        )
    }

    /// A remote that answers the reverse sync, the length announcements and the written answers
    /// as the measured Touch did, and each poll with the next of `polls`, or with no requests
    /// once they are used up.
    pub(crate) fn scripted_remote(polls: Vec<String>) -> FakeRemote {
        scripted_remote_with(polls, |_| None)
    }

    /// A remote like [`scripted_remote`] that first asks `answer` for the answer to each hlapi
    /// request, and answers as [`scripted_remote`] does where `answer` returns `None`.
    pub(crate) fn scripted_remote_with(
        polls: Vec<String>,
        mut answer: impl FnMut(&str) -> Option<String> + 'static,
    ) -> FakeRemote {
        let polls = Rc::new(RefCell::new(VecDeque::from(polls)));
        FakeRemote::default().with_hlapi(move |request| {
            if let Some(answer) = answer(request) {
                answer
            } else if request == REVERSE_SYNC_REQUEST {
                TOUCH_REVERSE_SYNC_ANSWER.to_owned()
            } else if request.starts_with(PROXY_READ_PREFIX) {
                polls
                    .borrow_mut()
                    .pop_front()
                    .unwrap_or_else(|| poll_answer(&json!([])))
            } else if request.starts_with(CONTENT_LENGTH_PREFIX) {
                TOUCH_CONTENT_LENGTH_ANSWER.to_owned()
            } else {
                TOUCH_RESPONSE_WRITE_ANSWER.to_owned()
            }
        })
    }

    /// Returns the length byte of the packet count of every write burst announcement `remote`
    /// received.
    fn burst_count_widths(remote: &FakeRemote) -> Vec<u8> {
        remote
            .frames_of(Command::WriteBurst)
            .map(|frame| frame[BURST_COUNT_WIDTH_OFFSET])
            .collect()
    }

    /// The worked example of `encodeURIComponent` for JSON with a space, a slash and a letter
    /// outside ASCII.
    #[test]
    fn encodes_like_encode_uri_component() {
        assert_eq!(
            url_encode("{\"a\":\"b c/é\"}"),
            "%7B%22a%22%3A%22b%20c%2F%C3%A9%22%7D"
        );
        assert_eq!(url_encode("Az09-_.!~*'()"), "Az09-_.!~*'()");
    }

    /// A session id has the 8-4-4-4-12 form of hex digits, and two ids differ.
    #[test]
    fn makes_session_ids_in_the_guid_form() {
        let id = new_session_id();
        let groups: Vec<usize> = id.split(SESSION_ID_SEPARATOR).map(str::len).collect();
        assert_eq!(groups, SESSION_ID_GROUPS);
        assert!(id.chars().all(
            |character| character == SESSION_ID_SEPARATOR || character.is_ascii_hexdigit()
        ));
        assert_ne!(id, new_session_id());
    }

    /// The poll answer the Touch sent holds one request, `proxy://Finished` with the verb
    /// `POST`.
    #[test]
    fn reads_the_requests_of_the_poll_answer_the_touch_sent() {
        let poll = parse_answer(TOUCH_FINISHED_POLL_ANSWER).unwrap();
        assert_eq!(
            requests_of(&poll).unwrap(),
            [json!({"verb": "POST", "uri": "proxy://Finished"})]
        );
    }

    /// The test remote's poll answers have the form the Touch sent: the same status, message
    /// and `mime`, the request list as a JSON text, and `\/` for every `/`.
    #[test]
    fn makes_poll_answers_in_the_form_the_touch_sent() {
        let requests = json!([{"verb": "POST", "uri": FINISHED_URI}]);
        let ours = poll_answer(&requests);
        assert!(ours.contains(r"proxy:\\\/\\\/Finished"));
        let ours = parse_answer(&ours).unwrap();
        let touch = parse_answer(TOUCH_FINISHED_POLL_ANSWER).unwrap();
        for key in ["errorCode", "errorMessage", "mime"] {
            assert_eq!(ours[key], touch[key], "{key}");
        }
        assert_eq!(requests_of(&ours).unwrap(), requests_of(&touch).unwrap());
    }

    /// Fed the poll answer the Touch sent, the loop writes the answer to `proxy://Finished` back
    /// and ends.
    #[test]
    fn answers_the_finished_poll_the_touch_sent() {
        let remote = scripted_remote(vec![TOUCH_FINISHED_POLL_ANSWER.to_owned()]);
        let mut session = Session::connect(remote).unwrap();
        let mut log = RequestLog::default();
        let outcome = reverse_sync(&mut session, &mut log, NO_WAIT).unwrap();
        assert_eq!(outcome, Outcome::Finished);
        let encoded =
            url_encode(r#"{"responses":[{"statusCode":"200","uri":"proxy://Finished"}]}"#);
        assert!(log.requests[3].ends_with(&format!("{RESPONSES_ARGUMENT}{encoded}")));
    }

    /// A reverse sync starts the sync, polls, announces and writes the answers of each poll,
    /// and ends when the remote sends `proxy://Finished`. Requests go out as plain bursts and
    /// answers with a done packet.
    #[test]
    fn answers_every_poll_until_the_remote_finishes() {
        let remote = scripted_remote(vec![
            poll_answer(
                &json!([{"uri": "content://Device/1", "verb": "put", "resource": "%7B%7D"}]),
            ),
            poll_answer(&json!([{"uri": FINISHED_URI, "verb": "POST"}])),
        ]);
        let mut session = Session::connect(remote).unwrap();
        let mut log = RequestLog::default();
        let outcome = reverse_sync(&mut session, &mut log, NO_WAIT).unwrap();
        assert_eq!(outcome, Outcome::Finished);

        let requests = &log.requests;
        assert_eq!(requests.len(), 7);
        assert_eq!(requests[0], REVERSE_SYNC_REQUEST);
        let session_id = requests[1].strip_prefix(PROXY_READ_PREFIX).unwrap();
        let encoded = url_encode(
            &json!({"responses": [{"statusCode": "200", "uri": "content://Device/1"}]}).to_string(),
        );
        assert_eq!(
            requests[2],
            format!("{CONTENT_LENGTH_PREFIX}{}", encoded.len())
        );
        assert_eq!(
            requests[3],
            format!("{PROXY_WRITE_PREFIX}{session_id}{RESPONSES_ARGUMENT}{encoded}")
        );
        assert!(requests[4].starts_with(PROXY_READ_PREFIX));
        assert_ne!(requests[4], requests[1]);

        let written: Vec<&str> = session
            .transport()
            .written
            .iter()
            .map(|(path, _)| path.as_str())
            .collect();
        assert_eq!(written, [HLAPI_PATH; 7]);
        let (plain, posted) = (BYTE_WIDTH, SHORT_WIDTH);
        assert_eq!(
            burst_count_widths(session.transport()),
            [plain, plain, posted, posted, plain, posted, posted]
        );
    }

    /// The remote's `proxy://Abort` ends the loop after its answer is written.
    #[test]
    fn ends_when_the_remote_aborts() {
        let remote = scripted_remote(vec![poll_answer(
            &json!([{"uri": ABORT_URI, "verb": "POST"}]),
        )]);
        let mut session = Session::connect(remote).unwrap();
        let mut log = RequestLog::default();
        let outcome = reverse_sync(&mut session, &mut log, NO_WAIT).unwrap();
        assert_eq!(outcome, Outcome::Aborted);
        assert_eq!(log.requests.len(), 4);
    }

    /// Polls without requests end the loop once the limit is reached.
    #[test]
    fn gives_up_after_the_empty_polls_limit() {
        let mut session = Session::connect(scripted_remote(Vec::new())).unwrap();
        let mut log = RequestLog::default();
        let settings = ProxySettings {
            max_empty_polls: 2,
            ..NO_WAIT
        };
        let outcome = reverse_sync(&mut session, &mut log, settings).unwrap();
        assert_eq!(outcome, Outcome::Idle);
        assert_eq!(log.requests.len(), 1 + 2);
    }

    /// A poll whose `result` is an object rather than the JSON text the Touch sends stops the
    /// loop, so that an unknown form is not taken for an empty poll.
    #[test]
    fn stops_on_a_poll_result_of_unknown_form() {
        let remote = scripted_remote(vec![format!(
            "Response,{}",
            json!({"errorCode": "200", "result": {"requests": [{"uri": FINISHED_URI}]}})
        )]);
        let mut session = Session::connect(remote).unwrap();
        let mut log = RequestLog::default();
        let result = reverse_sync(&mut session, &mut log, NO_WAIT);
        assert!(matches!(result, Err(Error::HlapiAnswer)));
    }

    /// A poll the remote answers with another status code stops the loop with that code.
    #[test]
    fn stops_on_a_poll_that_fails() {
        let remote = scripted_remote(vec!["Response,{\"errorCode\":\"5500\"}".to_owned()]);
        let mut session = Session::connect(remote).unwrap();
        let mut log = RequestLog::default();
        let result = reverse_sync(&mut session, &mut log, NO_WAIT);
        assert!(matches!(result, Err(Error::HlapiStatus { code }) if code == "5500"));
    }

    /// A request for a resource is answered with success, its URI, the content type and an
    /// entity tag, and never with a resource, as the desktop app answers a cloud call that
    /// brought nothing. The sync's end and its abort get the status and the URI only.
    #[test]
    fn answers_without_a_resource_as_the_desktop_app_does() {
        let uri = "content://Example/1";
        let answer = answer_without_resource(&json!({"uri": uri, "verb": "get"}));
        assert_eq!(answer["statusCode"], "200");
        assert_eq!(answer["uri"], uri);
        assert_eq!(answer["body-type"], JSON_TYPE);
        assert!(answer["etag"].is_string());
        assert!(answer.get("resource").is_none());

        for end in [FINISHED_URI, ABORT_URI] {
            assert_eq!(
                answer_without_resource(&json!({"uri": end, "verb": "POST"})),
                json!({"statusCode": "200", "uri": end})
            );
        }
    }
}
