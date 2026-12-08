//! The MH frame codec: command frames, their parameters, the remote's answers and data packets.
//!
//! The layout follows `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, sections "Frames" and
//! "Reading a file".

use crate::error::Error;

/// Size in bytes of every input and output report the Touch exchanges. Reports carry no report id.
pub(crate) const REPORT_SIZE: usize = 64;

/// The service byte that opens every command frame and every answer to one.
pub(crate) const SERVICE: u8 = 0xFF;

/// Marker byte that introduces a string parameter, followed by the text and a terminating NUL.
const TEXT_MARKER: u8 = 0x80;

/// Terminator of a string parameter.
const TEXT_TERMINATOR: u8 = 0x00;

/// Top bit the remote sets on the sequence number of an answer and on both header bytes of the
/// data packets it sends. [`SEQUENCE_MASK`] and [`DATA_LENGTH_MASK`] drop it again.
pub(crate) const REMOTE_FLAG: u8 = 0x80;

/// Mask over a sequence number. Sequence numbers run from 0 to 63, so only the low six bits count.
pub(crate) const SEQUENCE_MASK: u8 = 0x3F;

/// Value at the sequence position that marks an answer as a refusal.
pub(crate) const REFUSAL_SEQUENCE: u8 = 0xFF;

/// Number of header bytes in a data packet: the sequence number and the length byte.
pub(crate) const DATA_PACKET_HEADER: usize = 2;

/// Largest payload a data packet carries, which is a report minus the data packet header.
pub(crate) const DATA_PACKET_PAYLOAD: usize = REPORT_SIZE - DATA_PACKET_HEADER;

/// Mask over the length byte of a data packet. Only the low six bits count.
const DATA_LENGTH_MASK: u8 = 0x3F;

/// Byte offset of the sequence number in a data packet.
const DATA_SEQUENCE_OFFSET: usize = 0;

/// Byte offset of the length byte in a data packet.
const DATA_LENGTH_OFFSET: usize = 1;

/// Most data packets the host announces in one read burst, as libconcord does. The count in the
/// remote's answer decides how many data packets are read, and the Touch answers with the count
/// of the whole rest of the file, such as 128 or 1617 data packets in Freebeam's log.
pub(crate) const MAX_BURST_PACKETS: usize = 50;

/// What the packet count of a read burst and of its answer adds to the number of data packets.
/// A burst of n data packets is counted as n + 1.
pub(crate) const BURST_COUNT_EXTRA: usize = 1;

/// Byte offset of the command byte in a frame or answer.
pub(crate) const COMMAND_OFFSET: usize = 1;

/// Byte offset of the sequence number in a frame or answer.
pub(crate) const SEQUENCE_OFFSET: usize = 2;

/// Byte offset of the parameter count in a frame or answer.
pub(crate) const PARAMETER_COUNT_OFFSET: usize = 3;

/// Length of a frame header: service, command, sequence and parameter count.
pub(crate) const HEADER_LENGTH: usize = PARAMETER_COUNT_OFFSET + 1;

/// Byte offset, in a burst announcement, of the width byte of the packet count: the header, then
/// the handle's width byte and value. The width is `01` for a count of one byte and
/// [`SHORT_WIDTH`] for a count of two. Only the fake remote and the tests read it.
#[cfg(test)]
pub(crate) const BURST_COUNT_WIDTH_OFFSET: usize = HEADER_LENGTH + 2;

/// Length byte of a [`Parameter::Byte`], the number of value bytes that follow it.
pub(crate) const BYTE_WIDTH: u8 = 1;

/// Length byte of a [`Parameter::Short`], the number of value bytes that follow it.
pub(crate) const SHORT_WIDTH: u8 = 2;

/// Length byte of a [`Parameter::Word`], the number of value bytes that follow it.
const WORD_WIDTH: u8 = 4;

/// The packet that ends a burst the host writes in Logitech's `postresponse` operation. It is
/// the byte `0x7E` alone, padded like every report, and takes no sequence number. libconcord
/// sends the same packet after the data of a configuration write.
pub(crate) const DONE_PACKET: u8 = 0x7E;

/// What the packet count of a burst ended by a [`DONE_PACKET`] adds for that packet, on top of
/// [`BURST_COUNT_EXTRA`].
pub(crate) const DONE_PACKET_COUNT: usize = 1;

/// Mode string of [`Command::Open`] that opens a file for reading.
pub(crate) const READ_MODE: &str = "R";

/// Mode string of [`Command::Open`] that opens a file for writing.
pub(crate) const WRITE_MODE: &str = "W";

/// Largest number of bytes a numeric parameter may hold, so that it fits a `u32`.
const MAX_NUMBER_WIDTH: usize = WORD_WIDTH as usize;

/// Refusal code `0x04`: the file handle is not valid.
const INVALID_HANDLE_CODE: u8 = 0x04;

/// Refusal code `0x0B`: the path is not offered over USB.
const PATH_NOT_OFFERED_CODE: u8 = 0x0B;

/// Refusal code `0x0C`: the command was not understood.
const NOT_UNDERSTOOD_CODE: u8 = 0x0C;

/// Refusal code `0x0D`: too many files are open.
const TOO_MANY_OPEN_FILES_CODE: u8 = 0x0D;

/// The commands the host sends, as the command byte of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    /// `0x00`, sent only during the handshake.
    Handshake = 0x00,
    /// `0x01`, opens a file. Parameters: the path, the mode `R` for reading or `W` for
    /// writing, and for `W` the size. The answer to an open for reading carries the handle and the
    /// file size, the answer to an open for writing the handle only.
    Open = 0x01,
    /// `0x03`, announces a burst of data packets the host writes to an open file. Parameters: the
    /// handle and the number of packets in the burst, counted as one plus the data packets, and
    /// one more when a done packet `7E` ends the burst. The remote answers once the burst is
    /// complete.
    WriteBurst = 0x03,
    /// `0x04`, lets the remote send a burst of data packets of an open file. Parameters: the
    /// handle and the number of packets announced. The answer repeats the handle and names how
    /// many packets the remote sends, counted as one plus the data packets.
    ReadBurst = 0x04,
    /// `0x07`, closes a file. Parameter: the handle, which the answer repeats.
    Close = 0x07,
    /// `0xFF`, a control command. Its parameter `0x66` resets the file system state.
    Control = 0xFF,
}

impl Command {
    /// Returns the command byte that stands at `COMMAND_OFFSET` of a frame.
    #[must_use]
    pub const fn byte(self) -> u8 {
        self as u8
    }
}

/// One parameter of a command frame, as the host encodes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Parameter<'a> {
    /// A one-byte number, encoded as the length byte [`BYTE_WIDTH`] followed by the value, so the
    /// handle 5 becomes `01 05`.
    Byte(u8),
    /// A two-byte number, encoded as the length byte [`SHORT_WIDTH`] followed by the value in
    /// big-endian order, so 501 becomes `02 01 F5`. The packet count of a burst that may hold
    /// more than 254 packets takes this form.
    Short(u16),
    /// A four-byte number, encoded as the length byte [`WORD_WIDTH`] followed by the value in
    /// big-endian order, so the size 300 becomes `04 00 00 01 2C`. An open for writing carries
    /// the file size in this form.
    Word(u32),
    /// A string, encoded as [`TEXT_MARKER`], the text, and [`TEXT_TERMINATOR`]. The text must not
    /// contain a NUL itself.
    Text(&'a str),
}

impl Parameter<'_> {
    /// Appends the encoded parameter to `frame`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::TextContainsNul`] when a [`Parameter::Text`] holds a NUL byte, which the
    /// remote would read as the end of the string.
    fn encode_into(self, frame: &mut Vec<u8>) -> Result<(), Error> {
        match self {
            Self::Byte(value) => {
                frame.push(BYTE_WIDTH);
                frame.push(value);
            }
            Self::Short(value) => {
                frame.push(SHORT_WIDTH);
                frame.extend_from_slice(&value.to_be_bytes());
            }
            Self::Word(value) => {
                frame.push(WORD_WIDTH);
                frame.extend_from_slice(&value.to_be_bytes());
            }
            Self::Text(text) => {
                if text.bytes().any(|byte| byte == TEXT_TERMINATOR) {
                    return Err(Error::TextContainsNul);
                }
                frame.push(TEXT_MARKER);
                frame.extend_from_slice(text.as_bytes());
                frame.push(TEXT_TERMINATOR);
            }
        }
        Ok(())
    }
}

/// One parameter of a frame, as [`decode_parameters`] reads it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    /// A number of one to [`MAX_NUMBER_WIDTH`] bytes.
    Number(u32),
    /// A string without its terminator. Bytes that are not UTF-8 become replacement characters.
    Text(String),
}

/// Encodes a frame as `FF <command> <sequence> <parameter count> <parameters...>`.
///
/// The host's command frames and the remote's answers share this layout. The frame is returned
/// without padding, and the transport pads it to [`REPORT_SIZE`] with zeros.
///
/// # Errors
///
/// Returns [`Error::FrameTooLong`] when the encoded frame exceeds [`REPORT_SIZE`], and
/// [`Error::TextContainsNul`] when a string parameter holds a NUL byte.
pub(crate) fn encode_command(
    command: Command,
    sequence: u8,
    parameters: &[Parameter<'_>],
) -> Result<Vec<u8>, Error> {
    let count = u8::try_from(parameters.len()).map_err(|_| Error::FrameTooLong {
        length: parameters.len(),
    })?;
    encode_command_declaring(command, sequence, count, parameters)
}

/// Encodes a frame like [`encode_command`], but writes `declared` as the parameter count,
/// whatever number of `parameters` follows.
///
/// The open for writing that the Touch answered declares two parameters and carries three, see
/// `session::OPEN_FOR_WRITE_DECLARED_PARAMETERS`.
///
/// # Errors
///
/// As [`encode_command`].
pub(crate) fn encode_command_declaring(
    command: Command,
    sequence: u8,
    declared: u8,
    parameters: &[Parameter<'_>],
) -> Result<Vec<u8>, Error> {
    let mut frame = vec![SERVICE, command.byte(), sequence, declared];
    for parameter in parameters {
        parameter.encode_into(&mut frame)?;
    }
    if frame.len() > REPORT_SIZE {
        return Err(Error::FrameTooLong {
            length: frame.len(),
        });
    }
    Ok(frame)
}

/// Encodes a data packet the host writes as `<sequence> <length> <payload...>`.
///
/// The host takes `sequence` from its own counter, as for a command frame, and leaves the top
/// bits of both header bytes clear. The packet is returned without padding, and the transport
/// pads it to [`REPORT_SIZE`] with zeros.
///
/// # Errors
///
/// Returns [`Error::FrameTooLong`] when `payload` is longer than [`DATA_PACKET_PAYLOAD`].
pub(crate) fn encode_data_packet(sequence: u8, payload: &[u8]) -> Result<Vec<u8>, Error> {
    let length = u8::try_from(payload.len())
        .ok()
        .filter(|length| usize::from(*length) <= DATA_PACKET_PAYLOAD)
        .ok_or(Error::FrameTooLong {
            length: DATA_PACKET_HEADER + payload.len(),
        })?;
    let mut packet = Vec::with_capacity(DATA_PACKET_HEADER + payload.len());
    packet.push(sequence);
    packet.push(length);
    packet.extend_from_slice(payload);
    Ok(packet)
}

/// Decodes the parameters of a frame or answer that starts with the [`HEADER_LENGTH`] header.
///
/// # Errors
///
/// Returns [`Error::MalformedAnswer`] when the frame is shorter than its header, when a length
/// byte is neither a number width of one to [`MAX_NUMBER_WIDTH`] nor [`TEXT_MARKER`], or when a
/// parameter runs past the end of the frame.
pub(crate) fn decode_parameters(frame: &[u8]) -> Result<Vec<Value>, Error> {
    let count = usize::from(
        *frame
            .get(PARAMETER_COUNT_OFFSET)
            .ok_or(Error::MalformedAnswer)?,
    );
    let mut values = Vec::with_capacity(count);
    let mut offset = HEADER_LENGTH;
    for _ in 0..count {
        let marker = *frame.get(offset).ok_or(Error::MalformedAnswer)?;
        let body = frame.get(offset + 1..).ok_or(Error::MalformedAnswer)?;
        if marker == TEXT_MARKER {
            let length = body
                .iter()
                .position(|byte| *byte == TEXT_TERMINATOR)
                .ok_or(Error::MalformedAnswer)?;
            values.push(Value::Text(
                String::from_utf8_lossy(&body[..length]).into_owned(),
            ));
            offset += 1 + length + 1;
        } else {
            let width = usize::from(marker);
            if width == 0 || width > MAX_NUMBER_WIDTH {
                return Err(Error::MalformedAnswer);
            }
            let number = body
                .get(..width)
                .ok_or(Error::MalformedAnswer)?
                .iter()
                .fold(0_u32, |number, byte| number << 8 | u32::from(*byte));
            values.push(Value::Number(number));
            offset += 1 + width;
        }
    }
    Ok(values)
}

/// Returns the header of `report`, enough to see in an error what arrived.
fn header(report: &[u8]) -> Vec<u8> {
    report.iter().take(HEADER_LENGTH).copied().collect()
}

/// Why the remote refused a command, read from the last byte of a refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalCode {
    /// `INVALID_HANDLE_CODE`, the file handle is not valid.
    InvalidHandle,
    /// `PATH_NOT_OFFERED_CODE`, the path is not offered over USB.
    PathNotOffered,
    /// `NOT_UNDERSTOOD_CODE`, the command was not understood.
    NotUnderstood,
    /// `TOO_MANY_OPEN_FILES_CODE`, too many files are open.
    TooManyOpenFiles,
    /// Any other code. The Touch also refuses some paths with `0x00`, whose meaning is not known.
    Other(u8),
}

impl RefusalCode {
    /// Maps the code byte of a refusal to its meaning.
    #[must_use]
    pub const fn from_byte(byte: u8) -> Self {
        match byte {
            INVALID_HANDLE_CODE => Self::InvalidHandle,
            PATH_NOT_OFFERED_CODE => Self::PathNotOffered,
            NOT_UNDERSTOOD_CODE => Self::NotUnderstood,
            TOO_MANY_OPEN_FILES_CODE => Self::TooManyOpenFiles,
            other => Self::Other(other),
        }
    }

    /// Returns the code byte the remote sends for this refusal.
    #[must_use]
    pub const fn byte(self) -> u8 {
        match self {
            Self::InvalidHandle => INVALID_HANDLE_CODE,
            Self::PathNotOffered => PATH_NOT_OFFERED_CODE,
            Self::NotUnderstood => NOT_UNDERSTOOD_CODE,
            Self::TooManyOpenFiles => TOO_MANY_OPEN_FILES_CODE,
            Self::Other(byte) => byte,
        }
    }
}

/// A checked answer of the remote to a command frame.
///
/// It repeats the service and command bytes, carries the sequence number of the command with
/// [`REMOTE_FLAG`] set, and then the parameter count and the parameters.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Answer {
    /// The whole report the answer arrived in, padding included.
    report: Vec<u8>,
}

impl Answer {
    /// Checks that `report` answers `command` sent with `sequence`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] for a refusal `FF <command> FF 01 01 <code>`, and
    /// [`Error::UnexpectedAnswer`] when the report is shorter than a frame header, does not start
    /// with the service byte, names another command, or carries another sequence number.
    pub(crate) fn parse(report: &[u8], command: Command, sequence: u8) -> Result<Self, Error> {
        Self::check(report, command, Some(sequence))
    }

    /// Checks that `report` answers `command`, and when `sequence` is given, that it carries
    /// that sequence number with [`REMOTE_FLAG`] set.
    ///
    /// # Errors
    ///
    /// As [`Answer::parse`].
    fn check(report: &[u8], command: Command, sequence: Option<u8>) -> Result<Self, Error> {
        let unexpected = || Error::UnexpectedAnswer {
            command,
            report: header(report),
        };
        if report.len() < HEADER_LENGTH
            || report[0] != SERVICE
            || report[COMMAND_OFFSET] != command.byte()
        {
            return Err(unexpected());
        }
        if report[SEQUENCE_OFFSET] == REFUSAL_SEQUENCE {
            return match decode_parameters(report)?.as_slice() {
                [Value::Number(code)] => Err(Error::Refused {
                    command,
                    code: RefusalCode::from_byte(u8::try_from(*code).map_err(|_| unexpected())?),
                }),
                _ => Err(unexpected()),
            };
        }
        if sequence.is_some_and(|sequence| report[SEQUENCE_OFFSET] != sequence | REMOTE_FLAG) {
            return Err(unexpected());
        }
        Ok(Self {
            report: report.to_vec(),
        })
    }

    /// Checks that `report` answers `command`, whatever sequence number it carries.
    ///
    /// The answer to a [`Command::WriteBurst`] is read this way, because the Touch put `FE` in
    /// place of a sequence number into its answer to a posted burst, and its answer to a plain
    /// burst was not recorded.
    ///
    /// # Errors
    ///
    /// As [`Answer::parse`], except that the sequence number is not checked.
    pub(crate) fn parse_any_sequence(report: &[u8], command: Command) -> Result<Self, Error> {
        Self::check(report, command, None)
    }

    /// Decodes the answer's parameters as numbers.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MalformedAnswer`] when a parameter is not a number of one to
    /// [`MAX_NUMBER_WIDTH`] bytes or runs past the end of the report.
    pub(crate) fn numbers(&self) -> Result<Vec<u32>, Error> {
        decode_parameters(&self.report)?
            .into_iter()
            .map(|value| match value {
                Value::Number(number) => Ok(number),
                Value::Text(_) => Err(Error::MalformedAnswer),
            })
            .collect()
    }
}

/// A data packet the remote sent: `<sequence> <length> <data...>`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DataPacket<'a> {
    /// The packet's sequence number, with [`REMOTE_FLAG`] dropped.
    pub(crate) sequence: u8,
    /// The data the packet carries.
    pub(crate) payload: &'a [u8],
}

impl<'a> DataPacket<'a> {
    /// Reads a data packet from `report`.
    ///
    /// Only the low six bits of the sequence and the length byte count.
    ///
    /// A report that starts with [`SERVICE`] is a command frame only when its second byte lacks
    /// [`REMOTE_FLAG`]. The Touch numbers the packets of a long burst with seven bits, so the
    /// packet numbered 127 also starts with `FF`, and its length byte carries [`REMOTE_FLAG`] like
    /// that of every data packet the remote sends, while no command byte of an answer during a
    /// read does.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnexpectedAnswer`] for a command frame where a data packet was expected,
    /// and [`Error::MalformedAnswer`] when the length runs past the end of the report or past
    /// [`DATA_PACKET_PAYLOAD`].
    pub(crate) fn parse(report: &'a [u8]) -> Result<Self, Error> {
        if report.first() == Some(&SERVICE)
            && report
                .get(DATA_LENGTH_OFFSET)
                .is_some_and(|byte| byte & REMOTE_FLAG == 0)
        {
            return Err(Error::UnexpectedAnswer {
                command: Command::ReadBurst,
                report: header(report),
            });
        }
        let sequence = *report
            .get(DATA_SEQUENCE_OFFSET)
            .ok_or(Error::MalformedAnswer)?
            & SEQUENCE_MASK;
        let length = usize::from(
            *report
                .get(DATA_LENGTH_OFFSET)
                .ok_or(Error::MalformedAnswer)?
                & DATA_LENGTH_MASK,
        );
        if length > DATA_PACKET_PAYLOAD {
            return Err(Error::MalformedAnswer);
        }
        let payload = report
            .get(DATA_PACKET_HEADER..DATA_PACKET_HEADER + length)
            .ok_or(Error::MalformedAnswer)?;
        Ok(Self { sequence, payload })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::padded;

    /// A handle as the protocol document writes it, `01 05`.
    const HANDLE: u8 = 5;

    /// The handle example of the protocol document encodes as `01 05`.
    #[test]
    fn encodes_a_one_byte_number_as_in_the_protocol_document() {
        let frame = encode_command(Command::Close, 5, &[Parameter::Byte(HANDLE)]).unwrap();
        assert_eq!(frame, [0xFF, 0x07, 0x05, 0x01, 0x01, 0x05]);
    }

    /// The size example of the protocol document, 300, encodes as `04 00 00 01 2C`.
    #[test]
    fn encodes_a_four_byte_number_in_big_endian_order() {
        let frame = encode_command(Command::Open, 3, &[Parameter::Word(300)]).unwrap();
        assert_eq!(&frame[HEADER_LENGTH..], [0x04, 0x00, 0x00, 0x01, 0x2C]);
    }

    /// A string encodes as `80`, the text and a NUL, as the open frame of `/sys/sysinfo` shows.
    #[test]
    fn encodes_a_string_with_marker_and_terminator() {
        let frame = encode_command(
            Command::Open,
            3,
            &[Parameter::Text("/sys/sysinfo"), Parameter::Text("R")],
        )
        .unwrap();
        let mut expected = vec![0xFF, 0x01, 0x03, 0x02, 0x80];
        expected.extend_from_slice(b"/sys/sysinfo");
        expected.extend_from_slice(&[0x00, 0x80, b'R', 0x00]);
        assert_eq!(frame, expected);
    }

    /// The three handshake frames of the protocol document come out of the codec unchanged.
    #[test]
    fn encodes_the_handshake_frames_of_the_protocol_document() {
        let wake = encode_command(Command::Handshake, 0, &[Parameter::Byte(0)]).unwrap();
        let reset = encode_command(Command::Control, 1, &[Parameter::Byte(0x66)]).unwrap();
        let identity = encode_command(Command::Handshake, 2, &[]).unwrap();
        assert_eq!(padded(&wake), padded(&[0xFF, 0x00, 0x00, 0x01, 0x01]));
        assert_eq!(reset, [0xFF, 0xFF, 0x01, 0x01, 0x01, 0x66]);
        assert_eq!(padded(&identity), padded(&[0xFF, 0x00, 0x02]));
    }

    /// A NUL inside a string would end it early on the remote, so encoding refuses it.
    #[test]
    fn refuses_a_string_with_a_nul_byte() {
        let result = encode_command(Command::Open, 3, &[Parameter::Text("a\0b")]);
        assert!(matches!(result, Err(Error::TextContainsNul)));
    }

    /// A frame that does not fit into one report is refused rather than cut.
    #[test]
    fn refuses_a_frame_longer_than_a_report() {
        let path = "x".repeat(REPORT_SIZE);
        let result = encode_command(Command::Open, 3, &[Parameter::Text(&path)]);
        assert!(matches!(result, Err(Error::FrameTooLong { .. })));
    }

    /// Decoding reads back every kind of parameter that encoding writes.
    #[test]
    fn decodes_what_it_encodes() {
        let frame = encode_command(
            Command::Open,
            3,
            &[
                Parameter::Text("/sys/sysinfo"),
                Parameter::Byte(HANDLE),
                Parameter::Word(300),
            ],
        )
        .unwrap();
        assert_eq!(
            decode_parameters(&frame).unwrap(),
            [
                Value::Text("/sys/sysinfo".to_owned()),
                Value::Number(u32::from(HANDLE)),
                Value::Number(300),
            ]
        );
    }

    /// The open answer the Touch sent for `/sys/sysinfo` carries the handle and the size 234.
    #[test]
    fn reads_handle_and_size_from_an_open_answer() {
        let report = padded(&[
            0xFF, 0x01, 0x83, 0x02, 0x01, 0x01, 0x04, 0x00, 0x00, 0x00, 0xEA,
        ]);
        let answer = Answer::parse(&report, Command::Open, 3).unwrap();
        assert_eq!(answer.numbers().unwrap(), [1, 234]);
    }

    /// A refusal `FF 01 FF 01 01 0B` names the path as not offered.
    #[test]
    fn reads_the_code_of_a_refusal() {
        let report = padded(&[0xFF, 0x01, 0xFF, 0x01, 0x01, 0x0B]);
        let result = Answer::parse(&report, Command::Open, 3);
        assert!(matches!(
            result,
            Err(Error::Refused {
                command: Command::Open,
                code: RefusalCode::PathNotOffered,
            })
        ));
    }

    /// Every documented refusal code maps to its meaning and back to its byte.
    #[test]
    fn maps_every_documented_refusal_code_both_ways() {
        for (byte, code) in [
            (0x04, RefusalCode::InvalidHandle),
            (0x0B, RefusalCode::PathNotOffered),
            (0x0C, RefusalCode::NotUnderstood),
            (0x0D, RefusalCode::TooManyOpenFiles),
            (0x00, RefusalCode::Other(0x00)),
        ] {
            assert_eq!(RefusalCode::from_byte(byte), code);
            assert_eq!(code.byte(), byte);
        }
    }

    /// An answer whose sequence number belongs to another command is not taken as the answer.
    #[test]
    fn rejects_an_answer_with_another_sequence_number() {
        let report = padded(&[0xFF, 0x07, 0x84, 0x00]);
        let result = Answer::parse(&report, Command::Close, 5);
        assert!(matches!(result, Err(Error::UnexpectedAnswer { .. })));
    }

    /// An answer that names another command is not taken as the answer.
    #[test]
    fn rejects_an_answer_to_another_command() {
        let report = padded(&[0xFF, 0x04, 0x85, 0x00]);
        let result = Answer::parse(&report, Command::Close, 5);
        assert!(matches!(result, Err(Error::UnexpectedAnswer { .. })));
    }

    /// A number whose width runs past the end of the report is malformed.
    #[test]
    fn rejects_an_open_answer_whose_number_runs_past_the_report() {
        let report = [0xFF, 0x01, 0x83, 0x01, 0x04, 0x00, 0x00];
        let answer = Answer::parse(&report, Command::Open, 3).unwrap();
        assert!(matches!(answer.numbers(), Err(Error::MalformedAnswer)));
    }

    /// The data packets the Touch sent set the top bits of both header bytes, which do not count.
    #[test]
    fn reads_sequence_and_length_from_the_low_six_bits() {
        let report = padded(&[0x85, 0xC3, b'a', b'b', b'c', b'd']);
        let packet = DataPacket::parse(&report).unwrap();
        assert_eq!(packet.sequence, 5);
        assert_eq!(packet.payload, b"abc");
    }

    /// A data packet may carry a whole payload of 62 bytes.
    #[test]
    fn reads_a_full_data_packet() {
        let mut report = vec![0x85, 0xBE];
        report.extend(std::iter::repeat_n(b'x', DATA_PACKET_PAYLOAD));
        assert_eq!(
            DataPacket::parse(&report).unwrap().payload.len(),
            DATA_PACKET_PAYLOAD
        );
    }

    /// The data packet numbered 127 of a long burst starts with `FF` like a command frame, and is
    /// read as data because its length byte carries the remote's flag. The report has the header
    /// and the first payload bytes the Touch sends for that packet in its answer to `index.json`.
    #[test]
    fn reads_the_data_packet_numbered_127() {
        let report = padded(&[0xFF, 0xBE, 0x22, 0x69]);
        let packet = DataPacket::parse(&report).unwrap();
        assert_eq!(packet.sequence, 63);
        assert_eq!(&packet.payload[..2], b"\"i");
    }

    /// A command frame where a data packet belongs is reported rather than read as data.
    #[test]
    fn rejects_a_command_frame_where_a_data_packet_belongs() {
        let report = padded(&[0xFF, 0x04, 0xFF, 0x01, 0x01, 0x04]);
        assert!(matches!(
            DataPacket::parse(&report),
            Err(Error::UnexpectedAnswer { .. })
        ));
    }

    /// A two-byte number encodes as `02` and the value in big-endian order, as the packet count
    /// of Logitech's `postresponse` write burst.
    #[test]
    fn encodes_a_two_byte_number_in_big_endian_order() {
        let frame = encode_command(Command::WriteBurst, 4, &[Parameter::Short(501)]).unwrap();
        assert_eq!(&frame[HEADER_LENGTH..], [0x02, 0x01, 0xF5]);
    }

    /// A data packet the host writes carries the sequence number, the payload length and the
    /// payload, without the top bits the remote sets, as the measured `/sys/hlapi` write.
    #[test]
    fn encodes_a_host_data_packet() {
        assert_eq!(
            encode_data_packet(6, b"abc").unwrap(),
            [0x06, 0x03, b'a', b'b', b'c']
        );
    }

    /// A payload longer than a data packet holds is refused rather than cut.
    #[test]
    fn refuses_a_data_packet_payload_longer_than_a_packet() {
        let payload = [0; DATA_PACKET_PAYLOAD + 1];
        assert!(matches!(
            encode_data_packet(6, &payload),
            Err(Error::FrameTooLong { .. })
        ));
    }

    /// The answer to a write burst is taken whatever its sequence number, because which number
    /// the Touch puts there has not been measured.
    #[test]
    fn takes_a_write_burst_answer_with_any_sequence_number() {
        let report = padded(&[0xFF, 0x03, 0x8B, 0x00]);
        assert!(Answer::parse_any_sequence(&report, Command::WriteBurst).is_ok());
    }

    /// A refused write burst is still reported as refused.
    #[test]
    fn reports_a_refused_write_burst() {
        let report = padded(&[0xFF, 0x03, 0xFF, 0x01, 0x01, 0x04]);
        assert!(matches!(
            Answer::parse_any_sequence(&report, Command::WriteBurst),
            Err(Error::Refused {
                command: Command::WriteBurst,
                code: RefusalCode::InvalidHandle,
            })
        ));
    }
}
