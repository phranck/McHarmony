//! A session with the remote: the handshake, then file reads.
//!
//! The steps follow `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, sections "Handshake" and
//! "Reading a file". A session only reads. It never writes to the remote.

use std::time::Duration;

use crate::error::Error;
use crate::frame::{
    Answer, Command, DATA_PACKET_PAYLOAD, Parameter, data_packet_payload, encode_command,
};
use crate::sequence::SequenceCounter;
use crate::sysinfo::{SYSINFO_PATH, SysInfo};
use crate::transport::{Report, Transport};

/// How long to wait for the answer to a command frame. Handshake and file reads were tested on a
/// Touch with this deadline.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);

/// How long to wait for each data packet of a read burst. File reads were tested on a Touch with
/// this deadline.
const DATA_TIMEOUT: Duration = Duration::from_secs(3);

/// How often the handshake sends its first frame without reading an answer, as libconcord's
/// `GetIdentity` does.
const WAKE_REPEATS: usize = 5;

/// The one-byte parameter of the handshake's first frame `FF 00 00 01 01`. The protocol document
/// leaves its value byte to the padding of the report, so it is zero.
const WAKE_ARGUMENT: u8 = 0x00;

/// Parameter of the control command that resets the file system state.
const RESET_FILE_SYSTEM: u8 = 0x66;

/// Mode string that opens a file for reading.
const READ_MODE: &str = "R";

/// Largest number of data packets one read burst asks for.
const MAX_BURST_PACKETS: usize = 50;

/// Packets a burst counts beyond its data packets. A burst of n data packets is announced as n + 1.
const BURST_COUNT_OFFSET: usize = 1;

/// A handshaken connection to the remote that reads files over a [`Transport`].
#[derive(Debug)]
pub struct Session<T: Transport> {
    /// The connection the reports travel over.
    transport: T,
    /// The sequence counter that every command frame of this session draws from.
    sequence: SequenceCounter,
}

impl<T: Transport> Session<T> {
    /// Runs the handshake over `transport` and returns the session that follows it.
    ///
    /// Sends `FF 00 00 01 01` five times without reading, then `FF FF 01 01 01 66` and
    /// `FF 00 02`, each followed by one answer. The sequence counter continues at 3.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoAnswer`] when the remote does not answer one of the last two frames,
    /// and [`Error::Transport`] when the transport fails.
    pub fn connect(transport: T) -> Result<Self, Error> {
        let mut session = Self {
            transport,
            sequence: SequenceCounter::default(),
        };
        session.handshake()?;
        Ok(session)
    }

    /// Returns the transport, so that tests can look at what was sent.
    #[cfg(test)]
    pub(crate) const fn transport(&self) -> &T {
        &self.transport
    }

    /// Sends the three steps of the handshake.
    ///
    /// The answers' contents are not checked, because the protocol document only says that one
    /// answer follows each of the last two frames.
    ///
    /// # Errors
    ///
    /// As [`Session::connect`].
    fn handshake(&mut self) -> Result<(), Error> {
        let wake = encode_command(
            Command::Handshake,
            self.sequence.take(),
            &[Parameter::Byte(WAKE_ARGUMENT)],
        )?;
        for _ in 0..WAKE_REPEATS {
            self.transport.send(&wake).map_err(Error::Transport)?;
        }
        self.send(Command::Control, &[Parameter::Byte(RESET_FILE_SYSTEM)])?;
        self.receive_within(ANSWER_TIMEOUT, Command::Control)?;
        self.send(Command::Handshake, &[])?;
        self.receive_within(ANSWER_TIMEOUT, Command::Handshake)?;
        Ok(())
    }

    /// Reads and parses `/sys/sysinfo`.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Session::read_file`] and [`SysInfo::parse`].
    pub fn read_sysinfo(&mut self) -> Result<SysInfo, Error> {
        SysInfo::parse(&self.read_file(SYSINFO_PATH)?)
    }

    /// Reads the whole file at `path`.
    ///
    /// Discards reports still waiting from earlier commands, opens the file with mode `R`, lets
    /// the remote send its data in bursts of up to 50 packets, and closes the handle. The handle
    /// is closed even when reading fails, so that the remote does not run out of file handles.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the remote does not offer the path, [`Error::NoAnswer`]
    /// when it stops answering, [`Error::MalformedAnswer`] or [`Error::UnexpectedAnswer`] when an
    /// answer does not fit the protocol, and [`Error::Transport`] when the transport fails. A read
    /// error takes precedence over an error of the close that follows it.
    pub fn read_file(&mut self, path: &str) -> Result<Vec<u8>, Error> {
        self.discard_waiting_reports()?;
        let opened = self.request(
            Command::Open,
            &[Parameter::Text(path), Parameter::Text(READ_MODE)],
        )?;
        let (handle, size) = match opened.numbers()?[..] {
            [handle, size] => (
                u8::try_from(handle).map_err(|_| Error::MalformedAnswer)?,
                usize::try_from(size).map_err(|_| Error::MalformedAnswer)?,
            ),
            _ => return Err(Error::MalformedAnswer),
        };
        let content = self.read_open_file(handle, size);
        let closed = self.request(Command::Close, &[Parameter::Byte(handle)]);
        let content = content?;
        closed?;
        Ok(content)
    }

    /// Reads `size` bytes from the open file `handle` in read bursts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoAnswer`] when a data packet does not arrive, and
    /// [`Error::MalformedAnswer`] when a whole burst carries no data, which would otherwise loop
    /// forever.
    fn read_open_file(&mut self, handle: u8, size: usize) -> Result<Vec<u8>, Error> {
        let mut content = Vec::with_capacity(size);
        while content.len() < size {
            let packets = (size - content.len())
                .div_ceil(DATA_PACKET_PAYLOAD)
                .min(MAX_BURST_PACKETS);
            let announced =
                u8::try_from(packets + BURST_COUNT_OFFSET).map_err(|_| Error::MalformedAnswer)?;
            self.request(
                Command::ReadBurst,
                &[Parameter::Byte(handle), Parameter::Byte(announced)],
            )?;
            let before = content.len();
            for _ in 0..packets {
                let report = self.receive_within(DATA_TIMEOUT, Command::ReadBurst)?;
                content.extend_from_slice(data_packet_payload(&report)?);
            }
            if content.len() == before {
                return Err(Error::MalformedAnswer);
            }
        }
        content.truncate(size);
        Ok(content)
    }

    /// Sends `command` with the next sequence number and returns its checked answer.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Session::send`], [`Session::receive_within`] and [`Answer::parse`].
    fn request(&mut self, command: Command, parameters: &[Parameter<'_>]) -> Result<Answer, Error> {
        let sequence = self.send(command, parameters)?;
        let report = self.receive_within(ANSWER_TIMEOUT, command)?;
        Answer::parse(&report, command, sequence)
    }

    /// Encodes `command` with the next sequence number, sends it, and returns that number.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`encode_command`] and [`Error::Transport`].
    fn send(&mut self, command: Command, parameters: &[Parameter<'_>]) -> Result<u8, Error> {
        let sequence = self.sequence.take();
        let frame = encode_command(command, sequence, parameters)?;
        self.transport.send(&frame).map_err(Error::Transport)?;
        Ok(sequence)
    }

    /// Waits up to `timeout` for the next report, which belongs to `command`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoAnswer`] naming `command` when no report arrives in time, and
    /// [`Error::Transport`] when the transport fails.
    fn receive_within(&mut self, timeout: Duration, command: Command) -> Result<Report, Error> {
        self.transport
            .receive(timeout)
            .map_err(Error::Transport)?
            .ok_or(Error::NoAnswer { command })
    }

    /// Drops every report that is already waiting, such as answers to the handshake's first
    /// frames, so that the next answer read is the one to the next command.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] when the transport fails.
    fn discard_waiting_reports(&mut self) -> Result<(), Error> {
        while self
            .transport
            .receive(Duration::ZERO)
            .map_err(Error::Transport)?
            .is_some()
        {}
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeRemote, TOUCH_SYSINFO, padded};
    use crate::frame::RefusalCode;
    use crate::sysinfo::Model;

    /// Number of frames the handshake sends: the wake frames, the reset and the identity frame.
    const HANDSHAKE_FRAMES: usize = WAKE_REPEATS + 2;

    #[test]
    fn sends_the_handshake_of_the_protocol_document() {
        let session = Session::connect(FakeRemote::default()).unwrap();
        let sent: Vec<Vec<u8>> = session
            .transport()
            .sent
            .iter()
            .map(|frame| padded(frame))
            .collect();
        let mut expected = vec![padded(&[0xFF, 0x00, 0x00, 0x01, 0x01]); WAKE_REPEATS];
        expected.push(padded(&[0xFF, 0xFF, 0x01, 0x01, 0x01, 0x66]));
        expected.push(padded(&[0xFF, 0x00, 0x02]));
        assert_eq!(sent, expected);
    }

    #[test]
    fn reads_sysinfo_with_open_burst_and_close_from_sequence_three() {
        let remote = FakeRemote::default().with_file(SYSINFO_PATH, TOUCH_SYSINFO.as_bytes());
        let mut session = Session::connect(remote).unwrap();
        let info = session.read_sysinfo().unwrap();
        assert_eq!(info.model, Model::HarmonyTouch);
        assert_eq!(info.firmware, "4.15.330");

        let file_frames = &session.transport().sent[HANDSHAKE_FRAMES..];
        let packets = TOUCH_SYSINFO.len().div_ceil(DATA_PACKET_PAYLOAD);
        let mut open = vec![0xFF, 0x01, 0x03, 0x02, 0x80];
        open.extend_from_slice(SYSINFO_PATH.as_bytes());
        open.extend_from_slice(&[0x00, 0x80, b'R', 0x00]);
        assert_eq!(file_frames.len(), 3);
        assert_eq!(file_frames[0], open);
        assert_eq!(
            file_frames[1],
            [
                0xFF,
                0x04,
                0x04,
                0x02,
                0x01,
                FakeRemote::HANDLE,
                0x01,
                u8::try_from(packets + 1).unwrap()
            ]
        );
        assert_eq!(
            file_frames[2],
            [0xFF, 0x07, 0x05, 0x01, 0x01, FakeRemote::HANDLE]
        );
    }

    #[test]
    fn reads_a_file_longer_than_one_burst() {
        let content: Vec<u8> = (0..DATA_PACKET_PAYLOAD * MAX_BURST_PACKETS + 10)
            .map(|index| u8::try_from(index % 251).unwrap())
            .collect();
        let remote = FakeRemote::default().with_file("/long", &content);
        let mut session = Session::connect(remote).unwrap();
        assert_eq!(session.read_file("/long").unwrap(), content);

        let bursts: Vec<u8> = session.transport().sent[HANDSHAKE_FRAMES..]
            .iter()
            .filter(|frame| frame[1] == Command::ReadBurst.byte())
            .map(|frame| frame[7])
            .collect();
        assert_eq!(bursts, [51, 2]);
    }

    #[test]
    fn reports_a_path_the_remote_does_not_offer_and_sends_no_close() {
        let mut session = Session::connect(FakeRemote::default()).unwrap();
        let result = session.read_file("/data/resources/x.json");
        assert!(matches!(
            result,
            Err(Error::Refused {
                command: Command::Open,
                code: RefusalCode::PathNotOffered,
            })
        ));
        assert_eq!(session.transport().sent.len(), HANDSHAKE_FRAMES + 1);
    }

    #[test]
    fn reports_a_silent_remote_during_the_handshake() {
        let result = Session::connect(FakeRemote::silent());
        assert!(matches!(
            result,
            Err(Error::NoAnswer {
                command: Command::Control
            })
        ));
    }

    #[test]
    fn closes_the_file_when_data_stops_arriving() {
        let remote = FakeRemote::default()
            .with_file(SYSINFO_PATH, TOUCH_SYSINFO.as_bytes())
            .sending_at_most(1);
        let mut session = Session::connect(remote).unwrap();
        let result = session.read_sysinfo();
        assert!(matches!(
            result,
            Err(Error::NoAnswer {
                command: Command::ReadBurst
            })
        ));
        let last = session.transport().sent.last().unwrap();
        assert_eq!(last[1], Command::Close.byte());
    }
}
