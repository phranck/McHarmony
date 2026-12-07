//! A session with the remote: the handshake, then file reads.
//!
//! The steps follow `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, sections "Handshake" and
//! "Reading a file". A session only reads. It never writes to the remote.

use std::time::Duration;

use crate::error::Error;
use crate::frame::{
    Answer, BURST_COUNT_EXTRA, Command, DATA_PACKET_PAYLOAD, DataPacket, MAX_BURST_PACKETS,
    Parameter, encode_command,
};
use crate::sequence::{SequenceCounter, following};
use crate::sysinfo::{SYSINFO_PATH, SysInfo};
use crate::transport::{Report, Transport};

/// How long to wait for the answer to a command frame. Handshake and file reads were tested on a
/// Touch with this deadline.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);

/// How long to wait for each data packet of a read burst. File reads were tested on a Touch with
/// this deadline.
const DATA_TIMEOUT: Duration = Duration::from_secs(3);

/// How often the handshake sends its wake frame without reading an answer, as libconcord's
/// `GetIdentity` does. The Touch answers none of them.
const WAKE_REPEATS: usize = 5;

/// The one-byte parameter of the handshake's wake frame `FF 00 00 01 01`. The protocol document
/// leaves its value byte to the padding of the report, so it is zero.
const WAKE_ARGUMENT: u8 = 0x00;

/// Parameter of the control command that resets the file system state.
const RESET_FILE_SYSTEM: u8 = 0x66;

/// Mode string that opens a file for reading.
const READ_MODE: &str = "R";

/// A handshaken connection to the remote that reads files over a [`Transport`].
#[derive(Debug)]
pub(crate) struct Session<T: Transport> {
    /// The connection the reports travel over.
    transport: T,
    /// The host's sequence counter, which every command frame of this session draws from.
    sequence: SequenceCounter,
}

impl<T: Transport> Session<T> {
    /// Runs the handshake over `transport` and returns the session that follows it.
    ///
    /// Sends the wake frame [`WAKE_REPEATS`] times without reading, then the control frame with
    /// [`RESET_FILE_SYSTEM`] and the identity frame, each followed by one answer. The wake frames
    /// take one sequence number together, so the next frame after the handshake carries the
    /// fourth.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoAnswer`] when the remote does not answer one of the last two frames,
    /// and [`Error::Transport`] when the transport fails.
    pub(crate) fn connect(transport: T) -> Result<Self, Error> {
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
    /// The answers' contents are not checked. The Touch answers with an empty frame that repeats
    /// the command and the sequence number.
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
    pub(crate) fn read_sysinfo(&mut self) -> Result<SysInfo, Error> {
        SysInfo::parse(&self.read_file(SYSINFO_PATH)?)
    }

    /// Reads the whole file at `path`.
    ///
    /// Opens the file with [`READ_MODE`], lets the remote send its data in read bursts, and
    /// closes the handle. Once the open answer names a handle, the handle is closed on every
    /// path, so that the remote does not run out of file handles. An open answer without a
    /// readable handle leaves nothing to close.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the remote does not offer the path, [`Error::NoAnswer`]
    /// when it stops answering, [`Error::OutOfSequence`] when a data packet is missing,
    /// [`Error::MalformedAnswer`] or [`Error::UnexpectedAnswer`] when an answer does not fit the
    /// protocol, and [`Error::Transport`] when the transport fails. An error before the close
    /// takes precedence over an error of the close.
    pub(crate) fn read_file(&mut self, path: &str) -> Result<Vec<u8>, Error> {
        let opened = self.request(
            Command::Open,
            &[Parameter::Text(path), Parameter::Text(READ_MODE)],
        )?;
        let numbers = opened.numbers()?;
        let handle = numbers
            .first()
            .and_then(|handle| u8::try_from(*handle).ok())
            .ok_or(Error::MalformedAnswer)?;
        let content = match numbers[..] {
            [_, size] => usize::try_from(size)
                .map_err(|_| Error::MalformedAnswer)
                .and_then(|size| self.read_open_file(handle, size)),
            _ => Err(Error::MalformedAnswer),
        };
        let closed = self.request(Command::Close, &[Parameter::Byte(handle)]);
        let content = content?;
        closed?;
        Ok(content)
    }

    /// Reads `size` bytes from the open file `handle` in read bursts.
    ///
    /// Each burst announces the data packets still needed plus [`BURST_COUNT_EXTRA`], at most
    /// [`MAX_BURST_PACKETS`] of them, as libconcord does. The Touch sends as many packets as its
    /// answer names, whatever the announcement, so the answer decides how many are read. The
    /// packets carry the sequence numbers that follow the burst's.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoAnswer`] when a data packet does not arrive, [`Error::OutOfSequence`]
    /// when one carries another sequence number than the next, and [`Error::MalformedAnswer`]
    /// when the answer names another handle or no packets, which would otherwise loop forever.
    fn read_open_file(&mut self, handle: u8, size: usize) -> Result<Vec<u8>, Error> {
        let mut content = Vec::with_capacity(size);
        while content.len() < size {
            let needed = (size - content.len())
                .div_ceil(DATA_PACKET_PAYLOAD)
                .min(MAX_BURST_PACKETS);
            let announced =
                u8::try_from(needed + BURST_COUNT_EXTRA).map_err(|_| Error::MalformedAnswer)?;
            let burst_sequence = self.sequence.take();
            let frame = encode_command(
                Command::ReadBurst,
                burst_sequence,
                &[Parameter::Byte(handle), Parameter::Byte(announced)],
            )?;
            self.transport.send(&frame).map_err(Error::Transport)?;
            let report = self.receive_within(ANSWER_TIMEOUT, Command::ReadBurst)?;
            let packets =
                match Answer::parse(&report, Command::ReadBurst, burst_sequence)?.numbers()?[..] {
                    [answered, count] if answered == u32::from(handle) => usize::try_from(count)
                        .ok()
                        .and_then(|count| count.checked_sub(BURST_COUNT_EXTRA))
                        .filter(|packets| *packets > 0)
                        .ok_or(Error::MalformedAnswer)?,
                    _ => return Err(Error::MalformedAnswer),
                };
            let mut expected = burst_sequence;
            for _ in 0..packets {
                expected = following(expected);
                let report = self.receive_within(DATA_TIMEOUT, Command::ReadBurst)?;
                let packet = DataPacket::parse(&report)?;
                if packet.sequence != expected {
                    return Err(Error::OutOfSequence {
                        expected,
                        received: packet.sequence,
                    });
                }
                content.extend_from_slice(packet.payload);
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
}

#[cfg(test)]
mod hardware_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeRemote, padded};
    use crate::fixtures::{TOUCH_FIRMWARE, touch_sysinfo};
    use crate::frame::RefusalCode;
    use crate::sysinfo::Model;

    /// Number of frames the handshake sends: the wake frames, the reset and the identity frame.
    const HANDSHAKE_FRAMES: usize = WAKE_REPEATS + 2;

    /// The handle the fake remote gives the first file a session opens.
    const HANDLE: u8 = FakeRemote::FIRST_HANDLE;

    /// Returns a session with a fake remote that offers the measured `/sys/sysinfo`.
    fn sysinfo_session(remote: FakeRemote) -> Session<FakeRemote> {
        Session::connect(remote.with_file(SYSINFO_PATH, touch_sysinfo().as_bytes())).unwrap()
    }

    /// Returns the read bursts a session sent after its handshake.
    fn read_bursts(session: &Session<FakeRemote>) -> Vec<Vec<u8>> {
        session.transport().sent[HANDSHAKE_FRAMES..]
            .iter()
            .filter(|frame| frame[1] == Command::ReadBurst.byte())
            .cloned()
            .collect()
    }

    /// The handshake sends the frames of the protocol document in their order.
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

    /// Reading `/sys/sysinfo` sends the frames the measured Touch answered: open with sequence 3,
    /// one burst with 4, and the close with 5, because the remote's data packets do not advance
    /// the host's counter.
    #[test]
    fn reads_sysinfo_with_the_frames_the_touch_answered() {
        let mut session = sysinfo_session(FakeRemote::default());
        let info = session.read_sysinfo().unwrap();
        assert_eq!(info.model, Model::HarmonyTouch);
        assert_eq!(info.firmware, TOUCH_FIRMWARE);

        let file_frames = &session.transport().sent[HANDSHAKE_FRAMES..];
        let mut open = vec![0xFF, 0x01, 0x03, 0x02, 0x80];
        open.extend_from_slice(SYSINFO_PATH.as_bytes());
        open.extend_from_slice(&[0x00, 0x80, b'R', 0x00]);
        assert_eq!(
            file_frames,
            [
                open,
                vec![0xFF, 0x04, 0x04, 0x02, 0x01, HANDLE, 0x01, 0x05],
                vec![0xFF, 0x07, 0x05, 0x01, 0x01, HANDLE],
            ]
        );
    }

    /// A file of more than [`MAX_BURST_PACKETS`] packets takes a second burst, and each burst
    /// announces what is still needed.
    #[test]
    fn reads_a_file_longer_than_one_burst() {
        let content: Vec<u8> = (0..DATA_PACKET_PAYLOAD * MAX_BURST_PACKETS + 10)
            .map(|index| u8::try_from(index % 251).unwrap())
            .collect();
        let remote = FakeRemote::default().with_file("/long", &content);
        let mut session = Session::connect(remote).unwrap();
        assert_eq!(session.read_file("/long").unwrap(), content);
        let announced: Vec<u8> = read_bursts(&session).iter().map(|frame| frame[7]).collect();
        assert_eq!(announced, [51, 2]);
    }

    /// When the remote sends fewer packets per burst than announced, the session follows the
    /// count in the remote's answer and asks for the rest in further bursts.
    #[test]
    fn follows_the_packet_count_of_the_burst_answer() {
        let mut session = sysinfo_session(FakeRemote::default().with_burst_limit(1));
        assert_eq!(session.read_sysinfo().unwrap().firmware, TOUCH_FIRMWARE);
        let packets = touch_sysinfo().len().div_ceil(DATA_PACKET_PAYLOAD);
        assert_eq!(read_bursts(&session).len(), packets);
    }

    /// A data packet with an unexpected sequence number means a lost packet, and the file is
    /// still closed.
    #[test]
    fn reports_a_lost_data_packet_and_closes_the_file() {
        let mut session = sysinfo_session(FakeRemote::default().skipping_a_sequence());
        let result = session.read_sysinfo();
        assert!(matches!(
            result,
            Err(Error::OutOfSequence {
                expected: 6,
                received: 7
            })
        ));
        assert_eq!(
            session.transport().sent.last().unwrap()[1],
            Command::Close.byte()
        );
    }

    /// A refused open leaves no handle, so no close follows it.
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

    /// An open answer that names a handle but no size is malformed, and the handle is closed.
    #[test]
    fn closes_the_handle_of_a_malformed_open_answer() {
        let mut session = sysinfo_session(FakeRemote::default().omitting_the_size());
        assert!(matches!(
            session.read_sysinfo(),
            Err(Error::MalformedAnswer)
        ));
        assert_eq!(
            session.transport().sent.last().unwrap(),
            &[0xFF, 0x07, 0x04, 0x01, 0x01, HANDLE]
        );
    }

    /// A remote that does not answer the handshake is reported as silent.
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

    /// A remote that stops sending data in the middle of a file gets its file closed.
    #[test]
    fn closes_the_file_when_data_stops_arriving() {
        let mut session = sysinfo_session(FakeRemote::default().sending_at_most(1));
        let result = session.read_sysinfo();
        assert!(matches!(
            result,
            Err(Error::NoAnswer {
                command: Command::ReadBurst
            })
        ));
        assert_eq!(
            session.transport().sent.last().unwrap()[1],
            Command::Close.byte()
        );
    }
}
