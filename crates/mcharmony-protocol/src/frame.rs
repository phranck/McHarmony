//! The MH frame codec: command frames, their parameters, the remote's answers and data packets.
//!
//! The layout follows `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, section "Frames".

use crate::error::Error;

/// Size in bytes of every input and output report the Touch exchanges. Reports carry no report id.
pub const REPORT_SIZE: usize = 64;

/// The service byte that opens every command frame and every answer to one.
pub const SERVICE: u8 = 0xFF;

/// Marker byte that introduces a string parameter, followed by the text and a terminating NUL.
pub(crate) const TEXT_MARKER: u8 = 0x80;

/// Terminator of a string parameter.
const TEXT_TERMINATOR: u8 = 0x00;

/// Bit the remote sets on the sequence number of an answer.
pub(crate) const ANSWER_SEQUENCE_FLAG: u8 = 0x80;

/// Value at the sequence position that marks an answer as a refusal.
pub(crate) const REFUSAL_SEQUENCE: u8 = 0xFF;

/// Number of header bytes in a data packet: the sequence number and the length byte.
const DATA_PACKET_HEADER: usize = 2;

/// Largest payload a data packet carries, which is a report minus the data packet header.
pub const DATA_PACKET_PAYLOAD: usize = REPORT_SIZE - DATA_PACKET_HEADER;

/// Mask over the length byte of a data packet. Only the low six bits count.
const DATA_LENGTH_MASK: u8 = 0x3F;

/// Byte offset of the command byte in a frame or answer.
const COMMAND_OFFSET: usize = 1;

/// Byte offset of the sequence number in a frame or answer.
const SEQUENCE_OFFSET: usize = 2;

/// Byte offset of the parameter count in a frame or answer.
const PARAMETER_COUNT_OFFSET: usize = 3;

/// Byte offset of the refusal code in a refusal, which reads `FF <command> FF 01 01 <code>`.
const REFUSAL_CODE_OFFSET: usize = 5;

/// Length byte of a [`Parameter::Byte`], the number of value bytes that follow it.
const BYTE_WIDTH: u8 = 1;

/// Length byte of a [`Parameter::Word`], the number of value bytes that follow it.
const WORD_WIDTH: u8 = 4;

/// Largest number of bytes a numeric parameter in an answer may hold, so that it fits a `u32`.
const MAX_NUMBER_WIDTH: usize = WORD_WIDTH as usize;

/// The commands the host sends, as the command byte of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    /// `0x00`, sent only during the handshake.
    Handshake = 0x00,
    /// `0x01`, opens a file. Parameters: the path, the mode `R` or `W`, and for `W` the size.
    Open = 0x01,
    /// `0x04`, lets the remote send a burst of data packets of an open file. Parameters: the
    /// handle and the number of packets in the burst, counted as one plus the data packets.
    ReadBurst = 0x04,
    /// `0x07`, closes a file. Parameter: the handle.
    Close = 0x07,
    /// `0xFF`, a control command. Its parameter `0x66` resets the file system state. The value
    /// `0x00` would reboot the remote, which McHarmony never sends.
    Control = 0xFF,
}

impl Command {
    /// Returns the command byte that stands at offset 1 of a frame.
    #[must_use]
    pub const fn byte(self) -> u8 {
        self as u8
    }
}

/// One parameter of a command frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter<'a> {
    /// A one-byte number, encoded as the length byte `01` followed by the value, so the handle 5
    /// becomes `01 05`.
    Byte(u8),
    /// A four-byte number, encoded as the length byte `04` followed by the value in big-endian
    /// order, so the size 300 becomes `04 00 00 01 2C`.
    Word(u32),
    /// A string, encoded as the marker byte `80`, the text, and a terminating NUL. The text must
    /// not contain a NUL itself.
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

/// Encodes a command frame as `FF <command> <sequence> <parameter count> <parameters...>`.
///
/// The frame is returned without padding. The transport pads it to [`REPORT_SIZE`] with zeros.
///
/// # Errors
///
/// Returns [`Error::FrameTooLong`] when the encoded frame exceeds [`REPORT_SIZE`], and
/// [`Error::TextContainsNul`] when a string parameter holds a NUL byte.
pub fn encode_command(
    command: Command,
    sequence: u8,
    parameters: &[Parameter<'_>],
) -> Result<Vec<u8>, Error> {
    let mut frame = vec![
        SERVICE,
        command.byte(),
        sequence,
        u8::try_from(parameters.len()).map_err(|_| Error::FrameTooLong {
            length: parameters.len(),
        })?,
    ];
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

/// Why the remote refused a command, read from the last byte of a refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalCode {
    /// `0x04`, the file handle is not valid.
    InvalidHandle,
    /// `0x0B`, the path is not offered over USB.
    PathNotOffered,
    /// `0x0C`, the command was not understood.
    NotUnderstood,
    /// `0x0D`, too many files are open.
    TooManyOpenFiles,
    /// Any other code. The Touch also refuses some paths with `0x00`, whose meaning is not known.
    Other(u8),
}

impl RefusalCode {
    /// Maps the code byte of a refusal to its meaning.
    #[must_use]
    pub const fn from_byte(byte: u8) -> Self {
        match byte {
            0x04 => Self::InvalidHandle,
            0x0B => Self::PathNotOffered,
            0x0C => Self::NotUnderstood,
            0x0D => Self::TooManyOpenFiles,
            other => Self::Other(other),
        }
    }
}

/// A checked answer of the remote to a command frame.
///
/// It repeats the service and command bytes, carries the sequence number of the command with the
/// top bit set, and then the parameter count and the parameters.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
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
    pub fn parse(report: &[u8], command: Command, sequence: u8) -> Result<Self, Error> {
        let unexpected = || Error::UnexpectedAnswer {
            command,
            report: report
                .iter()
                .take(PARAMETER_COUNT_OFFSET + 1)
                .copied()
                .collect(),
        };
        if report.len() <= PARAMETER_COUNT_OFFSET
            || report[0] != SERVICE
            || report[COMMAND_OFFSET] != command.byte()
        {
            return Err(unexpected());
        }
        if report[SEQUENCE_OFFSET] == REFUSAL_SEQUENCE {
            let code = report
                .get(REFUSAL_CODE_OFFSET)
                .copied()
                .ok_or_else(unexpected)?;
            return Err(Error::Refused {
                command,
                code: RefusalCode::from_byte(code),
            });
        }
        if report[SEQUENCE_OFFSET] != sequence | ANSWER_SEQUENCE_FLAG {
            return Err(unexpected());
        }
        Ok(Self {
            report: report.to_vec(),
        })
    }

    /// Decodes the answer's parameters as numbers.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MalformedAnswer`] when a parameter is not a number of one to four bytes or
    /// runs past the end of the report.
    pub fn numbers(&self) -> Result<Vec<u32>, Error> {
        let count = usize::from(self.report[PARAMETER_COUNT_OFFSET]);
        let mut numbers = Vec::with_capacity(count);
        let mut offset = PARAMETER_COUNT_OFFSET + 1;
        for _ in 0..count {
            let width = usize::from(*self.report.get(offset).ok_or(Error::MalformedAnswer)?);
            if width == 0 || width > MAX_NUMBER_WIDTH {
                return Err(Error::MalformedAnswer);
            }
            let value = self
                .report
                .get(offset + 1..offset + 1 + width)
                .ok_or(Error::MalformedAnswer)?
                .iter()
                .fold(0_u32, |number, byte| number << 8 | u32::from(*byte));
            numbers.push(value);
            offset += 1 + width;
        }
        Ok(numbers)
    }
}

/// Returns the payload of a data packet `<sequence> <length> <data...>`.
///
/// Only the low six bits of the length byte count.
///
/// # Errors
///
/// Returns [`Error::UnexpectedAnswer`] for a command frame where a data packet was expected, and
/// [`Error::MalformedAnswer`] when the length runs past the end of the report or past
/// [`DATA_PACKET_PAYLOAD`].
pub fn data_packet_payload(report: &[u8]) -> Result<&[u8], Error> {
    if report.first() == Some(&SERVICE) {
        return Err(Error::UnexpectedAnswer {
            command: Command::ReadBurst,
            report: report
                .iter()
                .take(PARAMETER_COUNT_OFFSET + 1)
                .copied()
                .collect(),
        });
    }
    let length = usize::from(*report.get(1).ok_or(Error::MalformedAnswer)? & DATA_LENGTH_MASK);
    if length > DATA_PACKET_PAYLOAD {
        return Err(Error::MalformedAnswer);
    }
    report
        .get(DATA_PACKET_HEADER..DATA_PACKET_HEADER + length)
        .ok_or(Error::MalformedAnswer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::padded;

    #[test]
    fn encodes_a_one_byte_number_as_in_the_protocol_document() {
        let frame = encode_command(Command::Close, 5, &[Parameter::Byte(5)]).unwrap();
        assert_eq!(frame, [0xFF, 0x07, 0x05, 0x01, 0x01, 0x05]);
    }

    #[test]
    fn encodes_a_four_byte_number_in_big_endian_order() {
        let frame = encode_command(Command::Open, 3, &[Parameter::Word(300)]).unwrap();
        assert_eq!(&frame[4..], [0x04, 0x00, 0x00, 0x01, 0x2C]);
    }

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

    #[test]
    fn encodes_the_handshake_frames_of_the_protocol_document() {
        let wake = encode_command(Command::Handshake, 0, &[Parameter::Byte(0)]).unwrap();
        let reset = encode_command(Command::Control, 1, &[Parameter::Byte(0x66)]).unwrap();
        let identity = encode_command(Command::Handshake, 2, &[]).unwrap();
        assert_eq!(padded(&wake), padded(&[0xFF, 0x00, 0x00, 0x01, 0x01]));
        assert_eq!(reset, [0xFF, 0xFF, 0x01, 0x01, 0x01, 0x66]);
        assert_eq!(padded(&identity), padded(&[0xFF, 0x00, 0x02]));
    }

    #[test]
    fn refuses_a_string_with_a_nul_byte() {
        let result = encode_command(Command::Open, 3, &[Parameter::Text("a\0b")]);
        assert!(matches!(result, Err(Error::TextContainsNul)));
    }

    #[test]
    fn refuses_a_frame_longer_than_a_report() {
        let path = "x".repeat(REPORT_SIZE);
        let result = encode_command(Command::Open, 3, &[Parameter::Text(&path)]);
        assert!(matches!(result, Err(Error::FrameTooLong { .. })));
    }

    #[test]
    fn reads_handle_and_size_from_an_open_answer() {
        let report = padded(&[
            0xFF, 0x01, 0x83, 0x02, 0x01, 0x05, 0x04, 0x00, 0x00, 0x00, 0xEA,
        ]);
        let answer = Answer::parse(&report, Command::Open, 3).unwrap();
        assert_eq!(answer.numbers().unwrap(), [5, 234]);
    }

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

    #[test]
    fn maps_every_documented_refusal_code() {
        assert_eq!(RefusalCode::from_byte(0x04), RefusalCode::InvalidHandle);
        assert_eq!(RefusalCode::from_byte(0x0B), RefusalCode::PathNotOffered);
        assert_eq!(RefusalCode::from_byte(0x0C), RefusalCode::NotUnderstood);
        assert_eq!(RefusalCode::from_byte(0x0D), RefusalCode::TooManyOpenFiles);
        assert_eq!(RefusalCode::from_byte(0x00), RefusalCode::Other(0x00));
    }

    #[test]
    fn rejects_an_answer_with_another_sequence_number() {
        let report = padded(&[0xFF, 0x07, 0x84, 0x00]);
        let result = Answer::parse(&report, Command::Close, 5);
        assert!(matches!(result, Err(Error::UnexpectedAnswer { .. })));
    }

    #[test]
    fn rejects_an_answer_to_another_command() {
        let report = padded(&[0xFF, 0x04, 0x85, 0x00]);
        let result = Answer::parse(&report, Command::Close, 5);
        assert!(matches!(result, Err(Error::UnexpectedAnswer { .. })));
    }

    #[test]
    fn rejects_an_open_answer_whose_number_runs_past_the_report() {
        let mut report = vec![0xFF, 0x01, 0x83, 0x01, 0x04];
        report.extend_from_slice(&[0x00, 0x00]);
        let answer = Answer::parse(&report, Command::Open, 3).unwrap();
        assert!(matches!(answer.numbers(), Err(Error::MalformedAnswer)));
    }

    #[test]
    fn reads_only_the_low_six_bits_of_the_data_length() {
        let report = padded(&[0x05, 0xC3, b'a', b'b', b'c', b'd']);
        assert_eq!(data_packet_payload(&report).unwrap(), b"abc");
    }

    #[test]
    fn reads_a_full_data_packet() {
        let mut report = vec![0x05, 0x3E];
        report.extend(std::iter::repeat_n(b'x', DATA_PACKET_PAYLOAD));
        assert_eq!(
            data_packet_payload(&report).unwrap().len(),
            DATA_PACKET_PAYLOAD
        );
    }

    #[test]
    fn rejects_a_command_frame_where_a_data_packet_belongs() {
        let report = padded(&[0xFF, 0x04, 0xFF, 0x01, 0x01, 0x04]);
        assert!(matches!(
            data_packet_payload(&report),
            Err(Error::UnexpectedAnswer { .. })
        ));
    }
}
