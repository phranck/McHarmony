//! A session with the remote: the handshake, then file reads and writes.
//!
//! The steps follow `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, sections "Handshake",
//! "Reading a file" and "Writing a file". A session writes only the files its callers name, and
//! the crate's callers write nothing but hlapi requests.

use std::time::Duration;

use crate::error::Error;
use crate::frame::{
    Answer, BURST_COUNT_EXTRA, Command, DATA_PACKET_PAYLOAD, DONE_PACKET, DONE_PACKET_COUNT,
    DataPacket, MAX_BURST_PACKETS, Parameter, READ_MODE, WRITE_MODE, encode_command,
    encode_command_declaring, encode_data_packet,
};
use crate::sequence::{SequenceCounter, following};
use crate::sysinfo::{SYSINFO_PATH, SysInfo};
use crate::transport::{Report, Transport};

/// How long to wait for the answer to a command frame. Handshake and file reads were tested on a
/// Touch with this deadline.
pub(crate) const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);

/// How long to wait for each data packet of a read burst. File reads were tested on a Touch with
/// this deadline.
const DATA_TIMEOUT: Duration = Duration::from_secs(3);

/// How long [`Session::restart`] waits for one more pending report before it counts the input as
/// empty. The burst test in `session::hardware_tests` waits as long for a data packet beyond the
/// counted ones, and the Touch sent the packets of a burst well within it.
pub(crate) const DRAIN_QUIET: Duration = Duration::from_millis(500);

/// Most pending reports [`Session::restart`] drops before it gives up, so that a remote that never
/// falls quiet cannot keep it waiting forever. A read burst answer counts its data packets with at
/// most two bytes, so one leftover burst never holds more.
const MAX_DRAINED_REPORTS: usize = u16::MAX as usize;

/// How often the handshake sends its wake frame without reading an answer, as libconcord's
/// `GetIdentity` does. The Touch answers none of them.
const WAKE_REPEATS: usize = 5;

/// The one-byte parameter of the handshake's wake frame `FF 00 00 01 01`. The protocol document
/// leaves its value byte to the padding of the report, so it is zero.
const WAKE_ARGUMENT: u8 = 0x00;

/// Parameter of the control command that resets the file system state.
const RESET_FILE_SYSTEM: u8 = 0x66;

/// The parameter count an open for writing declares, although the path, the mode and the size
/// follow. The probe and Logitech's templates for `/sys/hlapi` declare two, and the Touch
/// answered that form. libconcord declares three.
const OPEN_FOR_WRITE_DECLARED_PARAMETERS: u8 = 2;

/// Most data packets a [`BurstEnd::Plain`] burst holds, because its packet count, which adds
/// [`BURST_COUNT_EXTRA`], is a one-byte number.
const PLAIN_BURST_MAX_PACKETS: usize = u8::MAX as usize - BURST_COUNT_EXTRA;

/// Most data packets a [`BurstEnd::DonePacket`] burst holds, the chunk size of Logitech's
/// `postresponse` template. A longer file takes several bursts.
const POSTED_BURST_MAX_PACKETS: usize = 500;

/// How the write bursts of a file the host writes are counted and ended. Logitech's desktop
/// app uses both forms on `/sys/hlapi`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BurstEnd {
    /// The packet count is a one-byte number, one plus the data packets, and the burst ends with
    /// its last data packet. Logitech's `getrequest` and `getonremotechanges` templates write
    /// requests this way, and so did the probe whose request the Touch answered. Holds at most
    /// [`PLAIN_BURST_MAX_PACKETS`] data packets.
    Plain,
    /// The packet count is a two-byte number, one plus the data packets plus
    /// [`DONE_PACKET_COUNT`], and a [`DONE_PACKET`] follows the last data packet. Logitech's
    /// `postresponse` template writes answers this way, in bursts of at most
    /// [`POSTED_BURST_MAX_PACKETS`] data packets.
    DonePacket,
}

/// A handshaken connection to the remote that reads and writes files over a [`Transport`].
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
        let mut session = Self::before_handshake(transport);
        session.handshake()?;
        Ok(session)
    }

    /// Returns a session over `transport` that has sent nothing yet. [`Session::restart`] must run
    /// before any other step, because only it drains the input and runs the handshake.
    pub(crate) fn before_handshake(transport: T) -> Self {
        Self {
            transport,
            sequence: SequenceCounter::default(),
        }
    }

    /// Starts the session anew and returns how many pending reports it dropped.
    ///
    /// Receives and drops every report that is still waiting, until none arrives within
    /// [`DRAIN_QUIET`], so that a packet left over from an earlier exchange cannot pass for an
    /// answer. Then it starts the sequence numbers over and runs the handshake.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NeverQuiet`] after [`MAX_DRAINED_REPORTS`] dropped reports,
    /// [`Error::Transport`] when the transport fails, and the errors of the handshake.
    pub(crate) fn restart(&mut self) -> Result<usize, Error> {
        let dropped = self.drain(MAX_DRAINED_REPORTS)?;
        self.sequence = SequenceCounter::default();
        self.handshake()?;
        Ok(dropped)
    }

    /// Receives and drops reports until none arrives within [`DRAIN_QUIET`], and returns how many
    /// it dropped.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NeverQuiet`] once more than `limit` reports arrived, and
    /// [`Error::Transport`] when the transport fails.
    fn drain(&mut self, limit: usize) -> Result<usize, Error> {
        let mut dropped = 0;
        while self
            .transport
            .receive(DRAIN_QUIET)
            .map_err(Error::Transport)?
            .is_some()
        {
            if dropped == limit {
                return Err(Error::NeverQuiet { dropped });
            }
            dropped += 1;
        }
        Ok(dropped)
    }

    /// Runs the handshake over `transport`, reads `/sys/sysinfo`, and returns the session with
    /// what the remote reported.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Session::connect`] and [`Session::read_sysinfo`].
    pub(crate) fn identify(transport: T) -> Result<(Self, SysInfo), Error> {
        let mut session = Self::connect(transport)?;
        let sysinfo = session.read_sysinfo()?;
        Ok((session, sysinfo))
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
        self.read_file_within(path, ANSWER_TIMEOUT)
    }

    /// Reads the whole file at `path` like [`Session::read_file`], but waits up to `timeout` for
    /// each answer to a command frame. Data packets keep [`DATA_TIMEOUT`].
    ///
    /// # Errors
    ///
    /// As [`Session::read_file`].
    pub(crate) fn read_file_within(
        &mut self,
        path: &str,
        timeout: Duration,
    ) -> Result<Vec<u8>, Error> {
        let opened = self.request_within(
            timeout,
            Command::Open,
            &[Parameter::Text(path), Parameter::Text(READ_MODE)],
        )?;
        let numbers = opened.numbers()?;
        let handle = handle_of(&numbers)?;
        let content = match numbers[..] {
            [_, size] => usize::try_from(size)
                .map_err(|_| Error::MalformedAnswer)
                .and_then(|size| self.read_open_file(handle, size, timeout)),
            _ => Err(Error::MalformedAnswer),
        };
        let closed = self.request_within(timeout, Command::Close, &[Parameter::Byte(handle)]);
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
    fn read_open_file(
        &mut self,
        handle: u8,
        size: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>, Error> {
        let mut content = Vec::with_capacity(size);
        while content.len() < size {
            let needed = (size - content.len())
                .div_ceil(DATA_PACKET_PAYLOAD)
                .min(MAX_BURST_PACKETS);
            let announced =
                u8::try_from(needed + BURST_COUNT_EXTRA).map_err(|_| Error::MalformedAnswer)?;
            let burst_sequence = self.send(
                Command::ReadBurst,
                &[Parameter::Byte(handle), Parameter::Byte(announced)],
            )?;
            let report = self.receive_within(timeout, Command::ReadBurst)?;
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

    /// Writes `content` to the file at `path` in write bursts framed as `end`.
    ///
    /// Opens the file with [`WRITE_MODE`] and the size, writes the bursts with
    /// [`Session::write_bursts`], and closes the handle. Once the open answer names a handle, the
    /// handle is closed on every path. `timeout` bounds the wait for each answer.
    ///
    /// # Errors
    ///
    /// Returns [`Error::RequestTooLong`] before anything is sent when `content` does not fit into
    /// one plain burst or its size not into the open's four bytes, [`Error::Refused`] when the
    /// remote refuses a command, [`Error::NoAnswer`] when it stops answering,
    /// [`Error::MalformedAnswer`] or [`Error::UnexpectedAnswer`] when an answer does not fit the
    /// protocol, and [`Error::Transport`] when the transport fails. An error before the close
    /// takes precedence over an error of the close.
    pub(crate) fn write_file(
        &mut self,
        path: &str,
        content: &[u8],
        end: BurstEnd,
        timeout: Duration,
    ) -> Result<(), Error> {
        let too_long = || Error::RequestTooLong {
            length: content.len(),
        };
        if end == BurstEnd::Plain
            && content.len().div_ceil(DATA_PACKET_PAYLOAD) > PLAIN_BURST_MAX_PACKETS
        {
            return Err(too_long());
        }
        let handle = self.open_for_writing(path, content.len(), timeout)?;
        let written = self.write_bursts(handle, content, end, timeout);
        let closed = self.request_within(timeout, Command::Close, &[Parameter::Byte(handle)]);
        written?;
        closed?;
        Ok(())
    }

    /// Opens the file at `path` for writing `size` bytes and returns the handle the remote gave
    /// it, waiting up to `timeout` for the answer.
    ///
    /// The open declares [`OPEN_FOR_WRITE_DECLARED_PARAMETERS`] parameters, although the path,
    /// [`WRITE_MODE`] and the size follow, as Logitech's desktop app writes it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::RequestTooLong`] before anything is sent when `size` does not fit into the
    /// open's four bytes, and the errors of [`Session::request_encoded`] and of reading the
    /// handle.
    pub(crate) fn open_for_writing(
        &mut self,
        path: &str,
        size: usize,
        timeout: Duration,
    ) -> Result<u8, Error> {
        let declared = u32::try_from(size).map_err(|_| Error::RequestTooLong { length: size })?;
        let opened = self.request_encoded(timeout, Command::Open, |sequence| {
            encode_command_declaring(
                Command::Open,
                sequence,
                OPEN_FOR_WRITE_DECLARED_PARAMETERS,
                &[
                    Parameter::Text(path),
                    Parameter::Text(WRITE_MODE),
                    Parameter::Word(declared),
                ],
            )
        })?;
        handle_of(&opened.numbers()?)
    }

    /// Writes `content` to the open file `handle` and waits up to `timeout` for the remote's
    /// answer to each burst.
    ///
    /// A [`BurstEnd::Plain`] write is one burst. A [`BurstEnd::DonePacket`] write is split into
    /// bursts of at most [`POSTED_BURST_MAX_PACKETS`] data packets, each announced with its own
    /// count and ended by a [`DONE_PACKET`], as Logitech's `postresponse` template writes it. The
    /// Touch answered each such burst right after its done packet, so every burst waits for its
    /// answer before the next one starts.
    ///
    /// # Errors
    ///
    /// As [`Session::write_file`].
    fn write_bursts(
        &mut self,
        handle: u8,
        content: &[u8],
        end: BurstEnd,
        timeout: Duration,
    ) -> Result<(), Error> {
        for burst in bursts_of(content, end) {
            self.write_burst(handle, burst, end)?;
            let report = self.receive_within(timeout, Command::WriteBurst)?;
            Answer::parse_any_sequence(&report, Command::WriteBurst)?;
        }
        Ok(())
    }

    /// Sends one write burst: the announcement with the count `end` asks for, the data packets
    /// of `content` with the host's next sequence numbers, and the [`DONE_PACKET`] where `end`
    /// asks for it.
    ///
    /// The announcement gets no answer of its own, as in the probe and in libconcord. The Touch
    /// answered a posted burst with `FE` in place of a sequence number, and its answer to a plain
    /// burst was not recorded, so the caller does not check the sequence number.
    ///
    /// # Errors
    ///
    /// Returns [`Error::RequestTooLong`] when the count does not fit its parameter, and
    /// [`Error::Transport`] when the transport fails.
    fn write_burst(&mut self, handle: u8, content: &[u8], end: BurstEnd) -> Result<(), Error> {
        let packets = content.len().div_ceil(DATA_PACKET_PAYLOAD);
        let too_long = || Error::RequestTooLong {
            length: content.len(),
        };
        let count = match end {
            BurstEnd::Plain => u8::try_from(packets + BURST_COUNT_EXTRA)
                .map(Parameter::Byte)
                .map_err(|_| too_long())?,
            BurstEnd::DonePacket => u16::try_from(packets + BURST_COUNT_EXTRA + DONE_PACKET_COUNT)
                .map(Parameter::Short)
                .map_err(|_| too_long())?,
        };
        self.send(Command::WriteBurst, &[Parameter::Byte(handle), count])?;
        for chunk in content.chunks(DATA_PACKET_PAYLOAD) {
            let packet = encode_data_packet(self.sequence.take(), chunk)?;
            self.transport.send(&packet).map_err(Error::Transport)?;
        }
        if end == BurstEnd::DonePacket {
            self.transport
                .send(&[DONE_PACKET])
                .map_err(Error::Transport)?;
        }
        Ok(())
    }

    /// Sends `command` with the next sequence number and returns its checked answer, waiting
    /// up to `timeout`.
    ///
    /// # Errors
    ///
    /// As [`Session::request_encoded`].
    fn request_within(
        &mut self,
        timeout: Duration,
        command: Command,
        parameters: &[Parameter<'_>],
    ) -> Result<Answer, Error> {
        self.request_encoded(timeout, command, |sequence| {
            encode_command(command, sequence, parameters)
        })
    }

    /// Sends the frame `encode` builds for the next sequence number and returns the checked
    /// answer to `command`, waiting up to `timeout`.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Session::send_encoded`], [`Session::receive_within`] and
    /// [`Answer::parse`].
    fn request_encoded(
        &mut self,
        timeout: Duration,
        command: Command,
        encode: impl FnOnce(u8) -> Result<Vec<u8>, Error>,
    ) -> Result<Answer, Error> {
        let sequence = self.send_encoded(encode)?;
        let report = self.receive_within(timeout, command)?;
        Answer::parse(&report, command, sequence)
    }

    /// Encodes `command` with the next sequence number, sends it, and returns that number.
    ///
    /// # Errors
    ///
    /// As [`Session::send_encoded`].
    fn send(&mut self, command: Command, parameters: &[Parameter<'_>]) -> Result<u8, Error> {
        self.send_encoded(|sequence| encode_command(command, sequence, parameters))
    }

    /// Takes the next sequence number, sends the frame `encode` builds for it, and returns that
    /// number.
    ///
    /// # Errors
    ///
    /// Returns the error of `encode` and [`Error::Transport`].
    fn send_encoded(
        &mut self,
        encode: impl FnOnce(u8) -> Result<Vec<u8>, Error>,
    ) -> Result<u8, Error> {
        let sequence = self.sequence.take();
        let frame = encode(sequence)?;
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

/// Splits `content` into the bursts a write framed as `end` takes: bursts of at most
/// [`PLAIN_BURST_MAX_PACKETS`] or [`POSTED_BURST_MAX_PACKETS`] data packets. Empty content is one
/// empty burst.
pub(crate) fn bursts_of(content: &[u8], end: BurstEnd) -> Vec<&[u8]> {
    let burst_bytes = match end {
        BurstEnd::Plain => PLAIN_BURST_MAX_PACKETS,
        BurstEnd::DonePacket => POSTED_BURST_MAX_PACKETS,
    } * DATA_PACKET_PAYLOAD;
    if content.is_empty() {
        vec![content]
    } else {
        content.chunks(burst_bytes).collect()
    }
}

/// Returns the handle that an open answer with the parameters `numbers` names first.
///
/// # Errors
///
/// Returns [`Error::MalformedAnswer`] when the answer names no handle or one beyond a byte.
fn handle_of(numbers: &[u32]) -> Result<u8, Error> {
    numbers
        .first()
        .and_then(|handle| u8::try_from(*handle).ok())
        .ok_or(Error::MalformedAnswer)
}

#[cfg(test)]
mod hardware_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeRemote, padded};
    use crate::fixtures::{TOUCH_FIRMWARE, TOUCH_PROVISION_INFO_REQUEST, touch_sysinfo};
    use crate::frame::{BURST_COUNT_WIDTH_OFFSET, COMMAND_OFFSET, RefusalCode, SHORT_WIDTH};
    use crate::hlapi::HLAPI_PATH;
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
            .filter(|frame| frame[COMMAND_OFFSET] == Command::ReadBurst.byte())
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

    /// A file of more than [`MAX_BURST_PACKETS`] packets takes a second burst when the remote
    /// sends no more per burst, and each burst announces what is still needed.
    #[test]
    fn reads_a_file_longer_than_one_burst() {
        let content: Vec<u8> = (0..DATA_PACKET_PAYLOAD * MAX_BURST_PACKETS + 10)
            .map(|index| u8::try_from(index % 251).unwrap())
            .collect();
        let remote = FakeRemote::default()
            .with_burst_limit(MAX_BURST_PACKETS)
            .with_file("/long", &content);
        let mut session = Session::connect(remote).unwrap();
        assert_eq!(session.read_file("/long").unwrap(), content);
        let announced: Vec<u8> = read_bursts(&session)
            .iter()
            .map(|frame| frame[BURST_COUNT_WIDTH_OFFSET + 1])
            .collect();
        assert_eq!(announced, [51, 2]);
    }

    /// A long file comes in one burst whose packets the remote numbers past 127, so one of them
    /// starts with `FF` like a command frame, here `FF BE` for the packet numbered 127. The
    /// session reads it as data.
    #[test]
    fn reads_a_burst_whose_packet_starts_like_a_command_frame() {
        /// Data packets in the burst: more than 128, so that the numbers wrap past 127, and more
        /// than 255, so that the burst's count takes two bytes.
        const PACKETS: usize = 300;
        let content: Vec<u8> = (0..DATA_PACKET_PAYLOAD * PACKETS)
            .map(|index| u8::try_from(index % 251).unwrap())
            .collect();
        let remote = FakeRemote::default().with_file("/long", &content);
        let mut session = Session::connect(remote).unwrap();
        assert_eq!(session.read_file("/long").unwrap(), content);
        assert_eq!(read_bursts(&session).len(), 1);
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

    /// Draining stops with an error once more reports arrive than the limit allows, and drops
    /// them all within it.
    #[test]
    fn stops_draining_a_remote_that_never_falls_quiet() {
        /// Reports waiting before the drain.
        const PENDING: u8 = 3;
        let pending =
            || Session::before_handshake(FakeRemote::default().with_pending_packets(PENDING));
        assert!(matches!(
            pending().drain(usize::from(PENDING) - 1),
            Err(Error::NeverQuiet { dropped }) if dropped == usize::from(PENDING) - 1
        ));
        assert_eq!(
            pending().drain(usize::from(PENDING)).unwrap(),
            usize::from(PENDING)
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

    /// Writing a request sends the frames the probe sent on the real Touch: an open that
    /// declares two parameters and carries the size, a burst counting one data packet plus one,
    /// the data packet with the host's next sequence number, and the close.
    #[test]
    fn writes_a_request_with_the_frames_the_touch_answered() {
        let mut session = Session::connect(FakeRemote::default()).unwrap();
        session
            .write_file(
                HLAPI_PATH,
                TOUCH_PROVISION_INFO_REQUEST.as_bytes(),
                BurstEnd::Plain,
                ANSWER_TIMEOUT,
            )
            .unwrap();
        let mut open = vec![0xFF, 0x01, 0x03, 0x02, 0x80];
        open.extend_from_slice(HLAPI_PATH.as_bytes());
        open.extend_from_slice(&[0x00, 0x80, b'W', 0x00, 0x04, 0x00, 0x00, 0x00, 0x38]);
        let mut data = vec![0x05, 0x38];
        data.extend_from_slice(TOUCH_PROVISION_INFO_REQUEST.as_bytes());
        assert_eq!(
            session.transport().sent[HANDSHAKE_FRAMES..],
            [
                open,
                vec![0xFF, 0x03, 0x04, 0x02, 0x01, HANDLE, 0x01, 0x02],
                data,
                vec![0xFF, 0x07, 0x06, 0x01, 0x01, HANDLE],
            ]
        );
        assert_eq!(
            session.transport().written,
            [(
                HLAPI_PATH.to_owned(),
                TOUCH_PROVISION_INFO_REQUEST.as_bytes().to_vec()
            )]
        );
    }

    /// A posted burst counts its packets as a two-byte number that includes the done packet,
    /// and the done packet follows the last data packet.
    #[test]
    fn ends_a_posted_burst_with_a_done_packet() {
        let content = vec![b'x'; DATA_PACKET_PAYLOAD * 2 + 1];
        let mut session = Session::connect(FakeRemote::default()).unwrap();
        session
            .write_file(HLAPI_PATH, &content, BurstEnd::DonePacket, ANSWER_TIMEOUT)
            .unwrap();
        let sent = &session.transport().sent[HANDSHAKE_FRAMES..];
        assert_eq!(
            sent[1],
            [0xFF, 0x03, 0x04, 0x02, 0x01, HANDLE, 0x02, 0x00, 0x05]
        );
        assert_eq!(sent[5], [DONE_PACKET]);
        assert_eq!(session.transport().written[0].1, content);
    }

    /// Returns the write burst announcements a session sent after its handshake.
    fn write_bursts(session: &Session<FakeRemote>) -> Vec<Vec<u8>> {
        session.transport().sent[HANDSHAKE_FRAMES..]
            .iter()
            .filter(|frame| {
                frame.first() == Some(&crate::frame::SERVICE)
                    && frame[COMMAND_OFFSET] == Command::WriteBurst.byte()
            })
            .cloned()
            .collect()
    }

    /// Content longer than one posted burst goes out in bursts of
    /// [`POSTED_BURST_MAX_PACKETS`] data packets within one open, each counted on its own and
    /// ended by a done packet, as Logitech's `postresponse` template writes it.
    #[test]
    fn writes_a_long_posted_answer_in_several_bursts() {
        let content: Vec<u8> = (0..DATA_PACKET_PAYLOAD * POSTED_BURST_MAX_PACKETS * 2 + 7)
            .map(|index| u8::try_from(index % 251).unwrap())
            .collect();
        let mut session = Session::connect(FakeRemote::default()).unwrap();
        session
            .write_file(HLAPI_PATH, &content, BurstEnd::DonePacket, ANSWER_TIMEOUT)
            .unwrap();
        let counts: Vec<Vec<u8>> = write_bursts(&session)
            .iter()
            .map(|frame| {
                frame
                    [BURST_COUNT_WIDTH_OFFSET..=BURST_COUNT_WIDTH_OFFSET + usize::from(SHORT_WIDTH)]
                    .to_vec()
            })
            .collect();
        assert_eq!(
            counts,
            [
                vec![0x02, 0x01, 0xF6],
                vec![0x02, 0x01, 0xF6],
                vec![0x02, 0x00, 0x03]
            ]
        );
        let done_packets = session.transport().sent[HANDSHAKE_FRAMES..]
            .iter()
            .filter(|frame| frame.as_slice() == [DONE_PACKET])
            .count();
        assert_eq!(done_packets, 3);
        assert_eq!(
            session.transport().written,
            [(HLAPI_PATH.to_owned(), content)]
        );
    }

    /// The Touch answers every burst of a long posted answer, so a burst before the last that
    /// gets no answer stops the write, and the file is still closed.
    #[test]
    fn stops_when_a_burst_before_the_last_is_not_answered() {
        let content = vec![b'x'; DATA_PACKET_PAYLOAD * POSTED_BURST_MAX_PACKETS + 1];
        let mut session = Session::connect(FakeRemote::default().ignoring_first_write()).unwrap();
        let result = session.write_file(HLAPI_PATH, &content, BurstEnd::DonePacket, ANSWER_TIMEOUT);
        assert!(matches!(
            result,
            Err(Error::NoAnswer {
                command: Command::WriteBurst
            })
        ));
        assert_eq!(write_bursts(&session).len(), 1);
        assert_eq!(
            session.transport().sent.last().unwrap()[1],
            Command::Close.byte()
        );
    }

    /// Content longer than one plain burst holds is refused before anything is sent.
    #[test]
    fn refuses_a_request_longer_than_one_burst() {
        let content = vec![b'x'; DATA_PACKET_PAYLOAD * PLAIN_BURST_MAX_PACKETS + 1];
        let mut session = Session::connect(FakeRemote::default()).unwrap();
        let result = session.write_file(HLAPI_PATH, &content, BurstEnd::Plain, ANSWER_TIMEOUT);
        assert!(matches!(result, Err(Error::RequestTooLong { .. })));
        assert_eq!(session.transport().sent.len(), HANDSHAKE_FRAMES);
    }

    /// The fake remote answers a posted burst with the frame the Touch sent on 2026-12-08, `FE`
    /// in place of a sequence number followed by the handle, as the protocol document shows.
    #[test]
    fn the_fake_answers_a_posted_burst_as_the_touch_did() {
        let content = *b"x";
        let mut session = Session::connect(FakeRemote::default()).unwrap();
        let handle = session
            .open_for_writing(HLAPI_PATH, content.len(), ANSWER_TIMEOUT)
            .unwrap();
        session
            .write_burst(handle, &content, BurstEnd::DonePacket)
            .unwrap();
        let report = session.transport.receive(ANSWER_TIMEOUT).unwrap().unwrap();
        assert_eq!(report[..6], [0xFF, 0x03, 0xFE, 0x01, 0x01, handle]);
    }

    /// A write burst the remote does not answer is reported, and the file is still closed.
    #[test]
    fn closes_the_file_when_the_write_burst_is_not_answered() {
        let mut session = Session::connect(FakeRemote::default().ignoring_writes()).unwrap();
        let result = session.write_file(
            HLAPI_PATH,
            TOUCH_PROVISION_INFO_REQUEST.as_bytes(),
            BurstEnd::Plain,
            ANSWER_TIMEOUT,
        );
        assert!(matches!(
            result,
            Err(Error::NoAnswer {
                command: Command::WriteBurst
            })
        ));
        assert_eq!(
            session.transport().sent.last().unwrap()[1],
            Command::Close.byte()
        );
    }
}
