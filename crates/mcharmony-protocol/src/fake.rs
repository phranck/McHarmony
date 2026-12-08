//! A fake Harmony Touch for tests. It answers frames the way the real Touch with firmware
//! [`crate::fixtures::TOUCH_FIRMWARE`] answered them in `session::hardware_tests`, as the protocol
//! document describes.

use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

use crate::error::TransportError;
use crate::frame::{
    BURST_COUNT_EXTRA, BURST_COUNT_WIDTH_OFFSET, COMMAND_OFFSET, Command, DATA_PACKET_HEADER,
    DATA_PACKET_PAYLOAD, DONE_PACKET, DONE_PACKET_COUNT, PARAMETER_COUNT_OFFSET, Parameter,
    REFUSAL_SEQUENCE, REMOTE_FLAG, REPORT_SIZE, RefusalCode, SEQUENCE_MASK, SEQUENCE_OFFSET,
    SERVICE, SHORT_WIDTH, Value, WRITE_MODE, decode_parameters, encode_command,
};
use crate::hlapi::HLAPI_PATH;
use crate::sequence::following;
use crate::transport::{Report, Transport};

/// Number of parameters an open for writing holds: the path, the mode and the size. The frame
/// declares fewer, see `session::OPEN_FOR_WRITE_DECLARED_PARAMETERS`.
const OPEN_FOR_WRITE_PARAMETERS: u8 = 3;

/// What the Touch put in place of a sequence number when it answered a posted write burst on
/// 2026-12-08, as "Writing a file" in the protocol document shows. It already has
/// [`REMOTE_FLAG`] set.
pub(crate) const POSTED_BURST_ANSWER_SEQUENCE: u8 = 0xFE;

/// Pads `frame` with zeros to a full report, as it goes onto the wire.
pub fn padded(frame: &[u8]) -> Vec<u8> {
    let mut report = frame.to_vec();
    report.resize(REPORT_SIZE, 0);
    report
}

/// A file the fake remote has opened for reading.
#[derive(Debug)]
struct OpenFile {
    /// The path the host opened.
    path: String,
    /// The handle the remote gave the file.
    handle: u8,
    /// The file's whole content.
    content: Vec<u8>,
    /// How many bytes of `content` have been sent already.
    offset: usize,
}

/// A file the fake remote has opened for writing.
#[derive(Debug)]
struct WrittenFile {
    /// The handle the remote gave the file.
    handle: u8,
    /// The path the host opened.
    path: String,
    /// The size the host announced in the open.
    size: usize,
    /// The bytes received so far.
    content: Vec<u8>,
    /// The sequence number the next data packet must carry, once a write burst was announced.
    next_sequence: Option<u8>,
    /// Data packets the current write burst still has to bring. Defaults to `0`.
    burst_packets_left: usize,
    /// Whether the current burst still waits for its [`DONE_PACKET`]. Defaults to `false`.
    expects_done_packet: bool,
    /// Whether the current burst is a posted one, counted with two bytes and ended by a
    /// [`DONE_PACKET`]. Defaults to `false`.
    posted: bool,
}

impl WrittenFile {
    /// Returns how many data packets the rest of the announced size needs.
    fn packets_missing(&self) -> usize {
        (self.size - self.content.len()).div_ceil(DATA_PACKET_PAYLOAD)
    }
}

/// Turns the text of an hlapi request into the text the remote answers with.
pub struct HlapiResponder(Box<dyn FnMut(&str) -> String>);

impl fmt::Debug for HlapiResponder {
    /// Names the responder without its closure, which has no debug form.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("HlapiResponder")
    }
}

/// The one way a [`FakeRemote`] departs from the measured Touch, so that a test can see how the
/// session copes with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// The remote answers as the measured Touch did. The default.
    None,
    /// The remote answers nothing.
    Silent,
    /// The remote never answers a write burst.
    IgnoresWrites,
    /// The remote leaves the first write burst unanswered. It behaves again once it has ignored
    /// one.
    IgnoresTheFirstWrite,
    /// The remote skips one sequence number after its first data packet, as if a packet got
    /// lost. It behaves again once it has skipped one.
    SkipsASequence,
    /// The remote answers an open for reading with the handle only and without the file size.
    OmitsTheSize,
    /// The remote sends one data packet more than its answer to each read burst of
    /// [`HLAPI_PATH`] counts, so that the host's next command meets a packet where it expects an
    /// answer.
    SendsSurplusHlapiPackets,
}

/// The bits the Touch numbers the data packets of a read burst with. It counts on from the
/// burst's sequence number with seven bits and sets [`REMOTE_FLAG`], so in a burst of more than
/// 64 packets the packet numbered 127 starts with `FF`, the byte that also starts a command
/// frame. The host compares only the low six bits.
const PACKET_NUMBER_MASK: u8 = 0x7F;

/// Returns the number the remote gives the data packet after the one numbered `number`.
const fn next_packet_number(number: u8) -> u8 {
    number.wrapping_add(1) & PACKET_NUMBER_MASK
}

/// The payload of a data packet the fake remote sends beyond what it counted.
const SURPLUS_PAYLOAD: &[u8] = b"surplus";

/// A fake remote behind the [`Transport`] seam, built after the measured Touch.
///
/// - The handshake's wake frames get no answer. Every other command frame is answered with its
///   command, its sequence number with [`REMOTE_FLAG`] set, and its parameters.
/// - An open for reading gets a new handle, counted from [`FakeRemote::FIRST_HANDLE`], and the
///   file's size, or the refusal [`RefusalCode::PathNotOffered`] for an unknown path. An open for
///   writing gets a new handle for any path.
/// - A read burst gets an answer that repeats the handle and names how many packets follow, plus
///   [`BURST_COUNT_EXTRA`]. That number depends on what is left of the file and on the burst limit,
///   never on the count the host announced, and it takes two bytes above 255. The data packets
///   carry the numbers that follow the burst's, counted with seven bits as
///   [`PACKET_NUMBER_MASK`] describes, and both their header bytes have [`REMOTE_FLAG`] set.
/// - A write burst gets no answer of its own. Its data packets must carry the host sequence
///   numbers that follow the burst's. A file may take several bursts ended by a [`DONE_PACKET`].
///   Once a burst's data has arrived, and its done packet where the burst count announced one,
///   the remote answers the burst. A posted burst gets the answer the Touch gave, as
///   [`FakeRemote::acknowledge_when_complete`] describes.
/// - A close answers with the handle. Closing `/sys/hlapi` after writing a request hands the
///   request to the hlapi responder and offers its answer as the content of `/sys/hlapi`. Closing
///   any other written file offers what was written as its content, so it reads back.
#[derive(Debug)]
pub struct FakeRemote {
    /// Every frame the session sent, in order, without padding.
    pub sent: Vec<Vec<u8>>,
    /// Every file the session wrote and closed, by path, in order.
    pub written: Vec<(String, Vec<u8>)>,
    /// The files the remote offers, by path.
    files: Vec<(String, Vec<u8>)>,
    /// Reports waiting to be received.
    inbox: VecDeque<Report>,
    /// The file opened last for reading, until it is closed.
    open: Option<OpenFile>,
    /// The file opened last for writing, until it is closed.
    writing: Option<WrittenFile>,
    /// What answers an hlapi request, or `None` for a remote that answers none.
    hlapi: Option<HlapiResponder>,
    /// The handle the next open gets. Starts at [`FakeRemote::FIRST_HANDLE`].
    next_handle: u8,
    /// How the remote departs from the measured Touch. Defaults to [`Fault::None`].
    fault: Fault,
    /// Most data packets one burst brings. Defaults to `usize::MAX`, so that a burst brings the
    /// whole rest of the file, as the Touch's answers in Freebeam's log count it.
    burst_limit: usize,
    /// How many data packets the remote sends in total before it falls silent. Defaults to
    /// `usize::MAX`, which never falls silent.
    data_packet_limit: usize,
}

impl Default for FakeRemote {
    /// A remote that answers everything as the measured Touch did and offers no files.
    fn default() -> Self {
        Self {
            sent: Vec::new(),
            written: Vec::new(),
            files: Vec::new(),
            inbox: VecDeque::new(),
            open: None,
            writing: None,
            hlapi: None,
            next_handle: Self::FIRST_HANDLE,
            fault: Fault::None,
            burst_limit: usize::MAX,
            data_packet_limit: usize::MAX,
        }
    }
}

impl FakeRemote {
    /// The handle the first opened file gets. The measured Touch counted its handles up from 1.
    pub const FIRST_HANDLE: u8 = 1;

    /// A remote that never answers.
    pub fn silent() -> Self {
        Self {
            fault: Fault::Silent,
            ..Self::default()
        }
    }

    /// Offers `content` at `path`.
    pub fn with_file(mut self, path: &str, content: &[u8]) -> Self {
        self.set_file(path, content.to_vec());
        self
    }

    /// Answers each hlapi request with what `responder` returns for its text.
    pub fn with_hlapi(mut self, responder: impl FnMut(&str) -> String + 'static) -> Self {
        self.hlapi = Some(HlapiResponder(Box::new(responder)));
        self
    }

    /// Never answers a write burst.
    pub fn ignoring_writes(mut self) -> Self {
        self.fault = Fault::IgnoresWrites;
        self
    }

    /// Leaves the first write burst unanswered and answers every later one.
    pub fn ignoring_first_write(mut self) -> Self {
        self.fault = Fault::IgnoresTheFirstWrite;
        self
    }

    /// Sends at most `limit` data packets per burst.
    pub fn with_burst_limit(mut self, limit: usize) -> Self {
        self.burst_limit = limit;
        self
    }

    /// Falls silent after sending `limit` data packets in total.
    pub fn sending_at_most(mut self, limit: usize) -> Self {
        self.data_packet_limit = limit;
        self
    }

    /// Skips one sequence number after the first data packet, as if a packet got lost.
    pub fn skipping_a_sequence(mut self) -> Self {
        self.fault = Fault::SkipsASequence;
        self
    }

    /// Sends one data packet more than counted in each read burst of [`HLAPI_PATH`].
    pub fn sending_surplus_hlapi_packets(mut self) -> Self {
        self.fault = Fault::SendsSurplusHlapiPackets;
        self
    }

    /// Holds `count` data packets that are waiting to be received before anything was sent, as
    /// if an earlier exchange had left them behind.
    pub fn with_pending_packets(mut self, count: u8) -> Self {
        for sequence in 0..count {
            self.queue_data_packet(sequence, SURPLUS_PAYLOAD);
        }
        self
    }

    /// Answers an open with the handle only and without the file size.
    pub fn omitting_the_size(mut self) -> Self {
        self.fault = Fault::OmitsTheSize;
        self
    }

    /// Returns the command frames of `command` the session sent, in order. A data packet never
    /// starts with [`SERVICE`], because the host's sequence numbers leave its top bits clear.
    pub fn frames_of(&self, command: Command) -> impl Iterator<Item = &Vec<u8>> {
        self.sent.iter().filter(move |frame| {
            frame.first() == Some(&SERVICE) && frame[COMMAND_OFFSET] == command.byte()
        })
    }

    /// Offers `content` at `path`, replacing what was there.
    fn set_file(&mut self, path: &str, content: Vec<u8>) {
        self.files.retain(|(name, _)| name != path);
        self.files.push((path.to_owned(), content));
    }

    /// Queues `bytes` as one report, padded with zeros.
    fn queue(&mut self, bytes: &[u8]) {
        let mut report = [0; REPORT_SIZE];
        report[..bytes.len()].copy_from_slice(bytes);
        self.inbox.push_back(report);
    }

    /// Queues a data packet with `sequence` that carries `chunk`, both header bytes flagged with
    /// [`REMOTE_FLAG`].
    fn queue_data_packet(&mut self, sequence: u8, chunk: &[u8]) {
        let mut packet = Vec::with_capacity(DATA_PACKET_HEADER + chunk.len());
        packet.push(sequence | REMOTE_FLAG);
        packet.push(u8::try_from(chunk.len()).unwrap() | REMOTE_FLAG);
        packet.extend_from_slice(chunk);
        self.queue(&packet);
    }

    /// Queues the answer to `command` sent with `sequence`, carrying `parameters`.
    fn answer(&mut self, command: Command, sequence: u8, parameters: &[Parameter<'_>]) {
        let frame = encode_command(command, sequence | REMOTE_FLAG, parameters).unwrap();
        self.queue(&frame);
    }

    /// Hands out the next handle. After 255 the count starts over at
    /// [`FakeRemote::FIRST_HANDLE`], so that a long test does not run out of handles. How the
    /// Touch counts past 255 is not measured.
    fn take_handle(&mut self) -> u8 {
        let handle = self.next_handle;
        self.next_handle = self.next_handle.wrapping_add(1).max(Self::FIRST_HANDLE);
        handle
    }

    /// Answers an open `frame` for reading or writing.
    fn answer_open(&mut self, frame: &[u8], parameters: &[Value], sequence: u8) {
        if parameters.get(1) == Some(&Value::Text(WRITE_MODE.to_owned())) {
            self.open_for_writing(frame, parameters, sequence);
        } else {
            self.open_for_reading(parameters, sequence);
        }
    }

    /// Answers an open for writing with a new handle. The frame declares fewer parameters than
    /// it holds, so the size is read with the full count.
    fn open_for_writing(&mut self, frame: &[u8], parameters: &[Value], sequence: u8) {
        let mut full = frame.to_vec();
        full[PARAMETER_COUNT_OFFSET] = OPEN_FOR_WRITE_PARAMETERS;
        let size = match decode_parameters(&full).unwrap().as_slice() {
            [_, _, Value::Number(size)] => usize::try_from(*size).unwrap(),
            other => panic!("open for writing without a size: {other:?}"),
        };
        let Some(Value::Text(path)) = parameters.first() else {
            panic!("open for writing without a path");
        };
        let handle = self.take_handle();
        self.writing = Some(WrittenFile {
            handle,
            path: path.clone(),
            size,
            content: Vec::new(),
            next_sequence: None,
            burst_packets_left: 0,
            expects_done_packet: false,
            posted: false,
        });
        self.answer(Command::Open, sequence, &[Parameter::Byte(handle)]);
    }

    /// Answers an open of the path in `parameters` with a handle and the size, or with a refusal.
    fn open_for_reading(&mut self, parameters: &[Value], sequence: u8) {
        let file = match parameters.first() {
            Some(Value::Text(path)) => self.files.iter().find(|(name, _)| name == path).cloned(),
            _ => None,
        };
        let Some((path, content)) = file else {
            let refusal = encode_command(
                Command::Open,
                REFUSAL_SEQUENCE,
                &[Parameter::Byte(RefusalCode::PathNotOffered.byte())],
            )
            .unwrap();
            self.queue(&refusal);
            return;
        };
        let handle = self.take_handle();
        let size = u32::try_from(content.len()).unwrap();
        if self.fault == Fault::OmitsTheSize {
            self.answer(Command::Open, sequence, &[Parameter::Byte(handle)]);
        } else {
            self.answer(
                Command::Open,
                sequence,
                &[Parameter::Byte(handle), Parameter::Word(size)],
            );
        }
        self.open = Some(OpenFile {
            path,
            handle,
            content,
            offset: 0,
        });
    }

    /// Records a write burst announcement `frame`.
    ///
    /// A count of one byte announces a plain burst, which must name every data packet the rest
    /// of the announced size needs plus [`BURST_COUNT_EXTRA`]. A count of two bytes announces a
    /// posted burst ended by a [`DONE_PACKET`], which names its own data packets plus
    /// [`BURST_COUNT_EXTRA`] plus [`DONE_PACKET_COUNT`], at most the ones still missing.
    fn begin_write_burst(&mut self, frame: &[u8], parameters: &[Value], sequence: u8) {
        let file = self
            .writing
            .as_mut()
            .expect("write burst without an open file");
        let count = match parameters {
            [Value::Number(handle), Value::Number(count)] if *handle == u32::from(file.handle) => {
                usize::try_from(*count).unwrap()
            }
            other => panic!("write burst with unexpected parameters {other:?}"),
        };
        let missing = file.packets_missing();
        let posted = frame[BURST_COUNT_WIDTH_OFFSET] == SHORT_WIDTH;
        let packets = if posted {
            count - BURST_COUNT_EXTRA - DONE_PACKET_COUNT
        } else {
            count - BURST_COUNT_EXTRA
        };
        assert!(
            packets <= missing && (posted || packets == missing),
            "write burst announces {packets} data packets where {missing} are missing"
        );
        file.burst_packets_left = packets;
        file.expects_done_packet = posted;
        file.posted = posted;
        file.next_sequence = Some(following(sequence));
        self.acknowledge_when_complete(sequence);
    }

    /// Takes a data packet or the [`DONE_PACKET`] of the current write burst.
    fn receive_written_packet(&mut self, packet: &[u8]) {
        let file = self
            .writing
            .as_mut()
            .expect("data packet without an open file");
        let due = file
            .next_sequence
            .expect("data packet without a write burst");
        if packet.first() == Some(&DONE_PACKET) {
            assert!(
                file.expects_done_packet,
                "done packet the burst did not announce"
            );
            assert_eq!(file.burst_packets_left, 0, "done packet before the data");
            file.expects_done_packet = false;
        } else {
            assert!(file.burst_packets_left > 0, "data packet beyond the burst");
            file.burst_packets_left -= 1;
            assert_eq!(
                packet[0] & SEQUENCE_MASK,
                due,
                "data packet out of sequence"
            );
            assert_eq!(
                packet[0] & REMOTE_FLAG,
                0,
                "host data packet with the remote's flag"
            );
            let length = usize::from(packet[1]);
            file.content
                .extend_from_slice(&packet[DATA_PACKET_HEADER..DATA_PACKET_HEADER + length]);
            file.next_sequence = Some(following(due));
        }
        self.acknowledge_when_complete(due);
    }

    /// Answers the write burst once all its data and its done packet have arrived, unless the
    /// fault leaves it unanswered.
    ///
    /// A posted burst gets the answer the Touch gave every burst of a posted write: the
    /// sequence [`POSTED_BURST_ANSWER_SEQUENCE`] and the handle. The answer to a plain burst was
    /// not recorded, so it gets the burst's sequence number and no parameters.
    fn acknowledge_when_complete(&mut self, sequence: u8) {
        let file = self.writing.as_ref().expect("an open file");
        if file.burst_packets_left > 0 || file.expects_done_packet {
            return;
        }
        let (posted, handle) = (file.posted, file.handle);
        match self.fault {
            Fault::IgnoresWrites => {}
            Fault::IgnoresTheFirstWrite => self.fault = Fault::None,
            _ if posted => self.answer(
                Command::WriteBurst,
                POSTED_BURST_ANSWER_SEQUENCE,
                &[Parameter::Byte(handle)],
            ),
            _ => self.answer(Command::WriteBurst, sequence, &[]),
        }
    }

    /// Answers a read burst with the number of packets that follow, then queues those packets.
    fn answer_read_burst(&mut self, parameters: &[Value], sequence: u8) {
        let mut file = self.open.take().expect("read burst without an open file");
        assert_eq!(
            parameters.first(),
            Some(&Value::Number(u32::from(file.handle))),
            "read burst names another handle"
        );
        let packets = (file.content.len() - file.offset)
            .div_ceil(DATA_PACKET_PAYLOAD)
            .min(self.burst_limit);
        let count = packets + BURST_COUNT_EXTRA;
        let count = u8::try_from(count).map_or_else(
            |_| Parameter::Short(u16::try_from(count).unwrap()),
            Parameter::Byte,
        );
        self.answer(
            Command::ReadBurst,
            sequence,
            &[Parameter::Byte(file.handle), count],
        );
        let mut packet_sequence = sequence;
        for _ in 0..packets {
            if self.data_packet_limit == 0 {
                break;
            }
            self.data_packet_limit -= 1;
            packet_sequence = next_packet_number(packet_sequence);
            let end = (file.offset + DATA_PACKET_PAYLOAD).min(file.content.len());
            self.queue_data_packet(packet_sequence, &file.content[file.offset..end]);
            file.offset = end;
            if self.fault == Fault::SkipsASequence {
                packet_sequence = next_packet_number(packet_sequence);
                self.fault = Fault::None;
            }
        }
        if self.fault == Fault::SendsSurplusHlapiPackets && file.path == HLAPI_PATH {
            self.queue_data_packet(next_packet_number(packet_sequence), SURPLUS_PAYLOAD);
        }
        self.open = Some(file);
    }

    /// Closes the file opened last and answers with its handle. A written hlapi request is
    /// answered through the responder, and any other written file is offered with what was
    /// written.
    fn answer_close(&mut self, sequence: u8) {
        let handle = if let Some(file) = self.writing.take() {
            if file.path != HLAPI_PATH {
                self.set_file(&file.path, file.content.clone());
            } else if let Some(HlapiResponder(responder)) = self.hlapi.as_mut() {
                let answer = responder(&String::from_utf8_lossy(&file.content));
                self.set_file(HLAPI_PATH, answer.into_bytes());
            }
            self.written.push((file.path, file.content));
            file.handle
        } else {
            self.open.take().expect("close without an open file").handle
        };
        self.answer(Command::Close, sequence, &[Parameter::Byte(handle)]);
    }
}

impl Transport for FakeRemote {
    /// Records `frame` and queues the remote's answer to it.
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        assert!(frame.len() <= REPORT_SIZE, "frame longer than a report");
        self.sent.push(frame.to_vec());
        if self.fault == Fault::Silent {
            return Ok(());
        }
        if frame.first() != Some(&SERVICE) {
            self.receive_written_packet(frame);
            return Ok(());
        }
        let (command, sequence) = (frame[COMMAND_OFFSET], frame[SEQUENCE_OFFSET]);
        let parameters = decode_parameters(frame).expect("the session sent a malformed frame");
        match command {
            byte if byte == Command::Handshake.byte() && !parameters.is_empty() => {}
            byte if byte == Command::Handshake.byte() => {
                self.answer(Command::Handshake, sequence, &[]);
            }
            byte if byte == Command::Control.byte() => {
                self.answer(Command::Control, sequence, &[]);
            }
            byte if byte == Command::Open.byte() => {
                self.answer_open(frame, &parameters, sequence);
            }
            byte if byte == Command::WriteBurst.byte() => {
                self.begin_write_burst(frame, &parameters, sequence);
            }
            byte if byte == Command::ReadBurst.byte() => {
                self.answer_read_burst(&parameters, sequence);
            }
            byte if byte == Command::Close.byte() => self.answer_close(sequence),
            other => panic!("the session sent the unknown command {other:#04x}"),
        }
        Ok(())
    }

    /// Returns the next waiting report at once, whatever the timeout.
    fn receive(&mut self, _timeout: Duration) -> Result<Option<Report>, TransportError> {
        Ok(self.inbox.pop_front())
    }
}
