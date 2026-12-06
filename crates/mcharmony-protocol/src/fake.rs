//! A fake Harmony Touch for tests. It answers frames the way the protocol document describes.

use std::collections::VecDeque;
use std::time::Duration;

use crate::error::TransportError;
use crate::frame::{
    ANSWER_SEQUENCE_FLAG, Command, DATA_PACKET_PAYLOAD, REFUSAL_SEQUENCE, REPORT_SIZE, SERVICE,
    TEXT_MARKER,
};
use crate::transport::{Report, Transport};

/// The `/sys/sysinfo` a Harmony Touch with firmware 4.15.330 returned, with the serial number
/// replaced by zeros.
pub const TOUCH_SYSINFO: &str = "skin 0x63\nusb_product_id 0xc12b\nfw_ver 4.15.330\narch 0x11\n\
serial_number 0000000000\nstatus normal\nhw_ver 01.00\nlink_type hid\nusb_vendor_id 0x046d\n\
link_packet_length 64\nfw_type 0x00\nram_size 64MB\nlink_hw usb\nfeature Infrared\n";

/// Pads `frame` with zeros to a full report, as it goes onto the wire.
pub fn padded(frame: &[u8]) -> Vec<u8> {
    let mut report = frame.to_vec();
    report.resize(REPORT_SIZE, 0);
    report
}

/// Refusal code for a path the remote does not offer.
const PATH_NOT_OFFERED: u8 = 0x0B;

/// Offset of the first parameter's first byte in a frame.
const FIRST_PARAMETER_OFFSET: usize = 4;

/// Offset of the handle's value in a read burst `FF 04 <sequence> 02 01 <handle> 01 <count>`.
const BURST_HANDLE_OFFSET: usize = 5;

/// Offset of the packet count's value in a read burst.
const BURST_COUNT_OFFSET: usize = 7;

/// A file the fake remote has opened for reading.
#[derive(Debug)]
struct OpenFile {
    /// The file's whole content.
    content: Vec<u8>,
    /// How many bytes of `content` have been sent already.
    offset: usize,
}

/// A fake remote behind the [`Transport`] seam.
///
/// It answers every command frame with an echo of its command and sequence, the handshake's first
/// frames included, so that answers wait unread as they might on a real remote. It answers an
/// open with [`FakeRemote::HANDLE`] and the file's size, or with refusal `0x0B` for an unknown
/// path, and a read burst with the data packets it allows.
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
    /// Whether the remote answers at all. Defaults to `true`.
    answers: bool,
    /// How many data packets the remote sends in total before it falls silent. Defaults to
    /// `usize::MAX`, which never falls silent.
    data_packet_limit: usize,
}

impl Default for FakeRemote {
    /// A remote that answers everything and offers no files.
    fn default() -> Self {
        Self {
            sent: Vec::new(),
            files: Vec::new(),
            inbox: VecDeque::new(),
            open: None,
            answers: true,
            data_packet_limit: usize::MAX,
        }
    }
}

impl FakeRemote {
    /// The handle the fake remote gives every opened file.
    pub const HANDLE: u8 = 5;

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

    /// Falls silent after sending `limit` data packets in total.
    pub fn sending_at_most(mut self, limit: usize) -> Self {
        self.data_packet_limit = limit;
        self
    }

    /// Queues `bytes` as one report, padded with zeros.
    fn queue(&mut self, bytes: &[u8]) {
        let mut report = [0; REPORT_SIZE];
        report[..bytes.len()].copy_from_slice(bytes);
        self.inbox.push_back(report);
    }

    /// Answers an open frame with the handle and size of the file it names, or with a refusal.
    fn answer_open(&mut self, frame: &[u8], sequence: u8) {
        let path = (frame[FIRST_PARAMETER_OFFSET] == TEXT_MARKER)
            .then(|| {
                frame[FIRST_PARAMETER_OFFSET + 1..]
                    .split(|byte| *byte == 0)
                    .next()
                    .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
            })
            .flatten();
        let content = path.and_then(|path| {
            self.files
                .iter()
                .find(|(name, _)| *name == path)
                .map(|(_, content)| content.clone())
        });
        let Some(content) = content else {
            self.queue(&[
                SERVICE,
                Command::Open.byte(),
                REFUSAL_SEQUENCE,
                0x01,
                0x01,
                PATH_NOT_OFFERED,
            ]);
            return;
        };
        let size = u32::try_from(content.len()).unwrap().to_be_bytes();
        self.queue(&[
            SERVICE,
            Command::Open.byte(),
            sequence | ANSWER_SEQUENCE_FLAG,
            0x02,
            0x01,
            Self::HANDLE,
            0x04,
            size[0],
            size[1],
            size[2],
            size[3],
        ]);
        self.open = Some(OpenFile { content, offset: 0 });
    }

    /// Answers a read burst and queues the data packets it allows.
    fn answer_read_burst(&mut self, frame: &[u8], sequence: u8) {
        assert_eq!(
            frame[BURST_HANDLE_OFFSET],
            Self::HANDLE,
            "read burst names an unknown handle"
        );
        self.queue(&[
            SERVICE,
            Command::ReadBurst.byte(),
            sequence | ANSWER_SEQUENCE_FLAG,
            0x00,
        ]);
        let packets = usize::from(frame[BURST_COUNT_OFFSET]) - 1;
        let mut file = self.open.take().expect("read burst without an open file");
        for packet_sequence in 0..packets {
            if self.data_packet_limit == 0 || file.offset >= file.content.len() {
                break;
            }
            self.data_packet_limit -= 1;
            let end = (file.offset + DATA_PACKET_PAYLOAD).min(file.content.len());
            let chunk = &file.content[file.offset..end];
            let mut packet = vec![
                u8::try_from(packet_sequence).unwrap(),
                u8::try_from(chunk.len()).unwrap(),
            ];
            packet.extend_from_slice(chunk);
            self.queue(&packet);
            file.offset = end;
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
        let (command, sequence) = (frame[1], frame[2]);
        match command {
            command if command == Command::Open.byte() => self.answer_open(frame, sequence),
            command if command == Command::ReadBurst.byte() => {
                self.answer_read_burst(frame, sequence);
            }
            command => {
                if command == Command::Close.byte() {
                    self.open = None;
                }
                self.queue(&[SERVICE, command, sequence | ANSWER_SEQUENCE_FLAG, 0x00]);
            }
        }
        Ok(())
    }

    /// Returns the next waiting report at once, whatever the timeout.
    fn receive(&mut self, _timeout: Duration) -> Result<Option<Report>, TransportError> {
        Ok(self.inbox.pop_front())
    }
}
