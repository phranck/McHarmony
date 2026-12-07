//! A fake Harmony Touch for tests. It answers frames the way the real Touch with firmware
//! [`crate::fixtures::TOUCH_FIRMWARE`] answered them in `session::hardware_tests`, as the protocol
//! document describes.

use std::collections::VecDeque;
use std::time::Duration;

use crate::error::TransportError;
use crate::frame::{
    BURST_COUNT_EXTRA, COMMAND_OFFSET, Command, DATA_PACKET_HEADER, DATA_PACKET_PAYLOAD,
    MAX_BURST_PACKETS, Parameter, REFUSAL_SEQUENCE, REMOTE_FLAG, REPORT_SIZE, RefusalCode,
    SEQUENCE_OFFSET, Value, decode_parameters, encode_command,
};
use crate::sequence::following;
use crate::transport::{Report, Transport};

/// Pads `frame` with zeros to a full report, as it goes onto the wire.
pub fn padded(frame: &[u8]) -> Vec<u8> {
    let mut report = frame.to_vec();
    report.resize(REPORT_SIZE, 0);
    report
}

/// A file the fake remote has opened for reading.
#[derive(Debug)]
struct OpenFile {
    /// The handle the remote gave the file.
    handle: u8,
    /// The file's whole content.
    content: Vec<u8>,
    /// How many bytes of `content` have been sent already.
    offset: usize,
}

/// A fake remote behind the [`Transport`] seam, built after the measured Touch.
///
/// - The handshake's wake frames get no answer. Every other command frame is answered with its
///   command, its sequence number with [`REMOTE_FLAG`] set, and its parameters.
/// - An open gets a new handle, counted from [`FakeRemote::FIRST_HANDLE`], and the file's size,
///   or the refusal [`RefusalCode::PathNotOffered`] for an unknown path.
/// - A read burst gets an answer that repeats the handle and names how many packets follow, plus
///   [`BURST_COUNT_EXTRA`]. That number depends on what is left of the file and on the burst limit,
///   never on the count the host announced. The data packets carry the sequence numbers that
///   follow the burst's, and both their header bytes have [`REMOTE_FLAG`] set.
/// - A close answers with the handle.
#[derive(Debug)]
pub struct FakeRemote {
    /// Every frame the session sent, in order, without padding.
    pub sent: Vec<Vec<u8>>,
    /// The files the remote offers, by path.
    files: Vec<(String, Vec<u8>)>,
    /// Reports waiting to be received.
    inbox: VecDeque<Report>,
    /// The file opened last, until it is closed.
    open: Option<OpenFile>,
    /// The handle the next open gets. Starts at [`FakeRemote::FIRST_HANDLE`].
    next_handle: u8,
    /// Whether the remote answers at all. Defaults to `true`.
    answers: bool,
    /// Most data packets one burst brings. Defaults to [`MAX_BURST_PACKETS`].
    burst_limit: usize,
    /// How many data packets the remote sends in total before it falls silent. Defaults to
    /// `usize::MAX`, which never falls silent.
    data_packet_limit: usize,
    /// Whether the remote skips one sequence number after its first data packet. Defaults to
    /// `false`.
    skips_a_sequence: bool,
    /// Whether the open answer leaves out the file size. Defaults to `false`.
    omits_the_size: bool,
}

impl Default for FakeRemote {
    /// A remote that answers everything as the measured Touch did and offers no files.
    fn default() -> Self {
        Self {
            sent: Vec::new(),
            files: Vec::new(),
            inbox: VecDeque::new(),
            open: None,
            next_handle: Self::FIRST_HANDLE,
            answers: true,
            burst_limit: MAX_BURST_PACKETS,
            data_packet_limit: usize::MAX,
            skips_a_sequence: false,
            omits_the_size: false,
        }
    }
}

impl FakeRemote {
    /// The handle the first opened file gets. The measured Touch counted its handles up from 1.
    pub const FIRST_HANDLE: u8 = 1;

    /// A remote that never answers.
    pub fn silent() -> Self {
        Self {
            answers: false,
            ..Self::default()
        }
    }

    /// Offers `content` at `path`.
    pub fn with_file(mut self, path: &str, content: &[u8]) -> Self {
        self.files.push((path.to_owned(), content.to_vec()));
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
        self.skips_a_sequence = true;
        self
    }

    /// Answers an open with the handle only and without the file size.
    pub fn omitting_the_size(mut self) -> Self {
        self.omits_the_size = true;
        self
    }

    /// Queues `bytes` as one report, padded with zeros.
    fn queue(&mut self, bytes: &[u8]) {
        let mut report = [0; REPORT_SIZE];
        report[..bytes.len()].copy_from_slice(bytes);
        self.inbox.push_back(report);
    }

    /// Queues the answer to `command` sent with `sequence`, carrying `parameters`.
    fn answer(&mut self, command: Command, sequence: u8, parameters: &[Parameter<'_>]) {
        let frame = encode_command(command, sequence | REMOTE_FLAG, parameters).unwrap();
        self.queue(&frame);
    }

    /// Answers an open of the path in `parameters` with a handle and the size, or with a refusal.
    fn answer_open(&mut self, parameters: &[Value], sequence: u8) {
        let content = match parameters.first() {
            Some(Value::Text(path)) => self
                .files
                .iter()
                .find(|(name, _)| name == path)
                .map(|(_, content)| content.clone()),
            _ => None,
        };
        let Some(content) = content else {
            let refusal = encode_command(
                Command::Open,
                REFUSAL_SEQUENCE,
                &[Parameter::Byte(RefusalCode::PathNotOffered.byte())],
            )
            .unwrap();
            self.queue(&refusal);
            return;
        };
        let handle = self.next_handle;
        self.next_handle += 1;
        let size = u32::try_from(content.len()).unwrap();
        if self.omits_the_size {
            self.answer(Command::Open, sequence, &[Parameter::Byte(handle)]);
        } else {
            self.answer(
                Command::Open,
                sequence,
                &[Parameter::Byte(handle), Parameter::Word(size)],
            );
        }
        self.open = Some(OpenFile {
            handle,
            content,
            offset: 0,
        });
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
        let count = u8::try_from(packets + BURST_COUNT_EXTRA).unwrap();
        self.answer(
            Command::ReadBurst,
            sequence,
            &[Parameter::Byte(file.handle), Parameter::Byte(count)],
        );
        let mut packet_sequence = sequence;
        for _ in 0..packets {
            if self.data_packet_limit == 0 {
                break;
            }
            self.data_packet_limit -= 1;
            packet_sequence = following(packet_sequence);
            let end = (file.offset + DATA_PACKET_PAYLOAD).min(file.content.len());
            let chunk = &file.content[file.offset..end];
            let mut packet = Vec::with_capacity(DATA_PACKET_HEADER + chunk.len());
            packet.push(packet_sequence | REMOTE_FLAG);
            packet.push(u8::try_from(chunk.len()).unwrap() | REMOTE_FLAG);
            packet.extend_from_slice(chunk);
            self.queue(&packet);
            file.offset = end;
            if self.skips_a_sequence {
                packet_sequence = following(packet_sequence);
                self.skips_a_sequence = false;
            }
        }
        self.open = Some(file);
    }
}

impl Transport for FakeRemote {
    /// Records `frame` and queues the remote's answer to it.
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        assert!(frame.len() <= REPORT_SIZE, "frame longer than a report");
        self.sent.push(frame.to_vec());
        if !self.answers {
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
            byte if byte == Command::Open.byte() => self.answer_open(&parameters, sequence),
            byte if byte == Command::ReadBurst.byte() => {
                self.answer_read_burst(&parameters, sequence);
            }
            byte if byte == Command::Close.byte() => {
                let handle = self.open.take().expect("close without an open file").handle;
                self.answer(Command::Close, sequence, &[Parameter::Byte(handle)]);
            }
            other => panic!("the session sent the unknown command {other:#04x}"),
        }
        Ok(())
    }

    /// Returns the next waiting report at once, whatever the timeout.
    fn receive(&mut self, _timeout: Duration) -> Result<Option<Report>, TransportError> {
        Ok(self.inbox.pop_front())
    }
}
