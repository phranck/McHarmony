//! Tests against a real Harmony Touch on USB. They are ignored by default and run with
//! `cargo test -p mcharmony-protocol -- --ignored --nocapture --test-threads=1` while a Touch is
//! plugged in.
//!
//! They send only the handshake, file reads, and the read-only file request of the hlapi
//! channel. The tests in [`posted_write`] write a request in two bursts, which the Touch is not
//! measured to take, so they are built only with the feature `touch-write-tests` and need the
//! owner's OK for each run.
//!
//! Each prints every report that crossed the wire. Of a data packet only its two header bytes are
//! printed, so the serial number in `/sys/sysinfo` and the configuration never appear in the
//! output.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::*;
use crate::configuration::request_file;
use crate::frame::SERVICE;
use crate::hid::HidTransport;
use crate::hlapi::{ERROR_CODE_KEY, RESULT_KEY, form_of, parse_answer};
use crate::store::store_new_file;
use hidapi::HidApi;
use mcharmony_config::INDEX;

/// The environment variable naming the directory outside the repository where a test stores what
/// the remote answered, because the answer holds the owner's configuration.
const CAPTURE_DIR_VARIABLE: &str = "MCHARMONY_CAPTURE_DIR";

/// What the name of the file starts with that stores the answer to the request for `index.json`.
/// The seconds since 1970 follow, so that each run creates a new file.
const INDEX_ANSWER_FILE_PREFIX: &str = "index-answer-";

/// What the name of the file ends with that stores the answer to the request for `index.json`.
const INDEX_ANSWER_FILE_EXTENSION: &str = ".txt";

/// The keys of an hlapi answer whose values the measurement prints. They describe the answer and
/// hold no configuration.
const PRINTED_ANSWER_KEYS: [&str; 3] = [ERROR_CODE_KEY, "errorMessage", "mime"];

/// Number of leading bytes of a command frame or answer that the trace prints.
const TRACED_FRAME_BYTES: usize = 12;

/// Number of header bytes of a data packet that the trace prints: sequence and length.
const TRACED_PACKET_BYTES: usize = 2;

/// The packet count the burst test announces, data packets and the extra one together. It is less
/// than `/sys/sysinfo` needs, so the test shows whether the Touch follows the announcement.
const SHORT_ANNOUNCEMENT: u8 = 2;

/// A transport that prints every report it sends and receives, without data payloads.
struct TracingTransport {
    /// The real transport underneath.
    inner: HidTransport,
}

/// Prints `report` with `direction`, cut to its header when it is a data packet.
fn trace(direction: &str, report: &[u8]) {
    let shown = if report.first() == Some(&SERVICE) {
        TRACED_FRAME_BYTES
    } else {
        TRACED_PACKET_BYTES
    };
    let bytes: Vec<String> = report
        .iter()
        .take(shown)
        .map(|byte| format!("{byte:02X}"))
        .collect();
    println!("{direction} {}", bytes.join(" "));
}

impl Transport for TracingTransport {
    /// Prints and sends `frame`.
    fn send(&mut self, frame: &[u8]) -> Result<(), crate::error::TransportError> {
        trace(">", frame);
        self.inner.send(frame)
    }

    /// Receives a report and prints it, or prints that none arrived.
    fn receive(
        &mut self,
        timeout: Duration,
    ) -> Result<Option<Report>, crate::error::TransportError> {
        let report = self.inner.receive(timeout)?;
        match &report {
            Some(report) => trace("<", report),
            None => println!("< (none within {timeout:?})"),
        }
        Ok(report)
    }
}

/// Opens the plugged-in Touch behind a [`TracingTransport`] and runs the handshake.
fn connect() -> Session<TracingTransport> {
    let mut api = HidApi::new().expect("USB access");
    api.refresh_devices().expect("device list");
    let inner = HidTransport::open(&api).expect("a plugged-in Harmony Touch");
    Session::connect(TracingTransport { inner }).expect("handshake")
}

/// Reads `/sys/sysinfo` the way the app does, prints the whole exchange, and checks that a Touch
/// answered.
#[test]
#[ignore = "needs a Harmony Touch on USB"]
fn traces_reading_sysinfo_on_a_real_touch() {
    let mut session = connect();
    let info = session.read_sysinfo().expect("sysinfo");
    println!("model {:?}, firmware {}", info.model, info.firmware);
    assert_eq!(info.model, crate::sysinfo::Model::HarmonyTouch);
}

/// Sends the file request for `index.json`, with `/tde/enable` left alone, stores the remote's
/// answer exactly as it arrived in a new file in the directory [`CAPTURE_DIR_VARIABLE`] names, and
/// prints only its length, the keys [`PRINTED_ANSWER_KEYS`] and the form of its result. The
/// Touch with firmware 4.15.330 answered with the status code `594` and a `null` result.
#[test]
#[ignore = "needs a Harmony Touch on USB"]
fn requests_the_index_on_a_real_touch() {
    let directory = PathBuf::from(
        std::env::var_os(CAPTURE_DIR_VARIABLE).expect("a capture directory outside the repository"),
    );
    let mut session = connect();
    let answer = request_file(&mut session, INDEX).expect("file request");

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let name = format!("{INDEX_ANSWER_FILE_PREFIX}{stamp}{INDEX_ANSWER_FILE_EXTENSION}");
    store_new_file(&directory, &name, answer.as_bytes()).expect("capture file");
    println!(
        "answer of {} bytes stored in {}",
        answer.len(),
        directory.join(&name).display()
    );

    let value = parse_answer(&answer).expect("an hlapi answer");
    for key in PRINTED_ANSWER_KEYS {
        println!(
            "{key}: {}",
            value.get(key).unwrap_or(&serde_json::Value::Null)
        );
    }
    println!("{RESULT_KEY}: {}", form_of(value.get(RESULT_KEY)));
}

/// Announces fewer packets than `/sys/sysinfo` needs and checks that the Touch still names and
/// sends every packet of the file, with sequence numbers that follow the burst's, and that the
/// close takes the host sequence number after the burst.
#[test]
#[ignore = "needs a Harmony Touch on USB"]
fn the_burst_answer_decides_how_many_packets_come() {
    let mut session = connect();
    let opened = session
        .request_within(
            ANSWER_TIMEOUT,
            Command::Open,
            &[Parameter::Text(SYSINFO_PATH), Parameter::Text(READ_MODE)],
        )
        .expect("open");
    let numbers = opened.numbers().expect("open answer");
    let handle = u8::try_from(numbers[0]).expect("handle");
    let size = usize::try_from(numbers[1]).expect("size");
    let packets = size.div_ceil(DATA_PACKET_PAYLOAD);
    assert!(usize::from(SHORT_ANNOUNCEMENT) < packets + BURST_COUNT_EXTRA);

    let burst_sequence = session
        .send(
            Command::ReadBurst,
            &[Parameter::Byte(handle), Parameter::Byte(SHORT_ANNOUNCEMENT)],
        )
        .expect("burst");
    let report = session
        .receive_within(ANSWER_TIMEOUT, Command::ReadBurst)
        .expect("burst answer");
    let counted = Answer::parse(&report, Command::ReadBurst, burst_sequence)
        .and_then(|answer| answer.numbers())
        .expect("burst answer");
    assert_eq!(
        counted,
        [
            u32::from(handle),
            u32::try_from(packets + BURST_COUNT_EXTRA).unwrap()
        ]
    );

    let mut expected = burst_sequence;
    let mut received = 0;
    while let Some(report) = session.transport.receive(DRAIN_QUIET).expect("receive") {
        expected = following(expected);
        assert_eq!(
            DataPacket::parse(&report).expect("data packet").sequence,
            expected
        );
        received += 1;
    }
    println!(
        "file of {size} bytes, {packets} packets, announced {SHORT_ANNOUNCEMENT}, received {received}"
    );
    assert_eq!(received, packets);

    let close_sequence = session
        .send(Command::Close, &[Parameter::Byte(handle)])
        .expect("close");
    assert_eq!(close_sequence, following(burst_sequence));
    session
        .receive_within(ANSWER_TIMEOUT, Command::Close)
        .expect("close answer");
}

/// The test that writes a padded read-only request in two posted bursts. The request itself is
/// allowed, but how the Touch takes a write over two bursts is not measured, so the test is built
/// only with the feature `touch-write-tests` and runs only with the owner's OK for that run.
#[cfg(feature = "touch-write-tests")]
mod posted_write {
    use super::*;
    use crate::fixtures::TOUCH_PROVISION_INFO_REQUEST;
    use crate::hlapi::{HLAPI_PATH, HLAPI_TIMEOUT};

    /// The argument the block test appends to its read-only request, followed by padding, so that
    /// the request needs more data packets than one posted burst holds.
    const PADDING_ARGUMENT: &str = "&padding=";

    /// The byte the block test pads its request with.
    const PADDING_BYTE: u8 = b'x';

    /// The data packets of the block test's second, short posted burst.
    const SECOND_BURST_PACKETS: usize = 10;

    /// The data packets of the block test's request: one full posted burst and a short second one.
    const BLOCK_TEST_PACKETS: usize = POSTED_BURST_MAX_PACKETS + SECOND_BURST_PACKETS;

    /// Writes the read-only request `getprovisioninfo`, padded with [`PADDING_ARGUMENT`] to
    /// [`BLOCK_TEST_PACKETS`] data packets, in two posted bursts as Logitech's `postresponse`
    /// template does, and records after which burst the Touch answers.
    ///
    /// After the first burst it takes every report that arrives within [`DRAIN_QUIET`], after the
    /// last it waits up to [`HLAPI_TIMEOUT`] for the first and then takes the rest until the input
    /// falls quiet. The trace shows each report's header. The answer to the request is printed
    /// only as its status keys and the names of its result's keys, because its values hold the
    /// account's email address, user name and id.
    #[test]
    #[ignore = "needs a Harmony Touch on USB"]
    fn records_which_posted_burst_the_touch_answers() {
        let mut request = TOUCH_PROVISION_INFO_REQUEST.to_owned() + PADDING_ARGUMENT;
        let length = BLOCK_TEST_PACKETS * DATA_PACKET_PAYLOAD;
        request.extend(std::iter::repeat_n(
            char::from(PADDING_BYTE),
            length - request.len(),
        ));
        let content = request.as_bytes();

        let mut session = connect();
        let handle = session
            .open_for_writing(HLAPI_PATH, content.len(), HLAPI_TIMEOUT)
            .expect("open");

        let bursts = bursts_of(content, BurstEnd::DonePacket).expect("bursts");
        let last = bursts.len() - 1;
        let mut answers = Vec::new();
        for (index, burst) in bursts.into_iter().enumerate() {
            session
                .write_burst(handle, burst, BurstEnd::DonePacket)
                .expect("burst");
            let mut wait = if index == last {
                HLAPI_TIMEOUT
            } else {
                DRAIN_QUIET
            };
            let mut count = 0;
            while session.transport.receive(wait).expect("receive").is_some() {
                count += 1;
                wait = DRAIN_QUIET;
            }
            println!(
                "after burst {} of {} data packets: {count} reports",
                index + 1,
                burst.len().div_ceil(DATA_PACKET_PAYLOAD)
            );
            answers.push(count);
        }
        session
            .request_within(HLAPI_TIMEOUT, Command::Close, &[Parameter::Byte(handle)])
            .expect("close");

        let answer = session
            .read_file_within(HLAPI_PATH, HLAPI_TIMEOUT)
            .expect("answer");
        let value = parse_answer(&String::from_utf8_lossy(&answer)).expect("an hlapi answer");
        for key in PRINTED_ANSWER_KEYS {
            println!(
                "{key}: {}",
                value.get(key).unwrap_or(&serde_json::Value::Null)
            );
        }
        let result_keys: Vec<&String> = value
            .get(RESULT_KEY)
            .and_then(serde_json::Value::as_object)
            .map(|result| result.keys().collect())
            .unwrap_or_default();
        println!("{RESULT_KEY} keys: {result_keys:?}");
        println!("reports after each burst: {answers:?}");
    }
}
