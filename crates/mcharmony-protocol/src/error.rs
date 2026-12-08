//! The errors of talking to the remote.

use crate::frame::{Command, RefusalCode};

/// The error a transport reports, boxed so that each transport keeps its own error type.
pub type TransportError = Box<dyn std::error::Error + Send + Sync>;

/// Everything that can go wrong between the host and the remote.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The USB transport failed to send or receive a report.
    #[error("USB transport failed: {0}")]
    Transport(#[source] TransportError),

    /// No remote with the Harmony Touch's USB ids is connected.
    #[error("no Harmony Touch is connected")]
    NotConnected,

    /// The remote sent no report before the deadline.
    #[error("the remote did not answer {command:?} in time")]
    NoAnswer {
        /// The command whose answer or data packets were awaited.
        command: Command,
    },

    /// The remote refused a command.
    #[error("the remote refused {command:?} with {code:?}")]
    Refused {
        /// The refused command.
        command: Command,
        /// The reason the remote gave.
        code: RefusalCode,
    },

    /// A report arrived that does not answer the command that was sent.
    #[error("unexpected answer to {command:?}: {report:02X?}")]
    UnexpectedAnswer {
        /// The command whose answer was awaited.
        command: Command,
        /// The first bytes of the report that arrived, enough to see what it was.
        report: Vec<u8>,
    },

    /// A data packet carries another sequence number than the one that follows the last, so a
    /// packet got lost.
    #[error("data packet {received} arrived where {expected} was due")]
    OutOfSequence {
        /// The sequence number that was due.
        expected: u8,
        /// The sequence number that arrived.
        received: u8,
    },

    /// The remote kept sending reports while a new session waited for it to fall quiet.
    #[error("the remote sent more than {dropped} reports without falling quiet")]
    NeverQuiet {
        /// How many reports were dropped before giving up.
        dropped: usize,
    },

    /// An answer or a data packet is shorter or differently built than the protocol says.
    #[error("the remote sent a malformed answer")]
    MalformedAnswer,

    /// A command frame would not fit into one report.
    #[error("a frame of {length} bytes does not fit into a report")]
    FrameTooLong {
        /// The length the encoded frame would have.
        length: usize,
    },

    /// The text the remote offered on `/sys/hlapi` is not `Response,` followed by a JSON object.
    #[error("the remote's hlapi answer is not `Response,` and a JSON object")]
    HlapiAnswer,

    /// The remote answered an hlapi request with a status code other than success.
    #[error("the remote answered an hlapi request with the status code `{code}`")]
    HlapiStatus {
        /// The status code the answer carries, empty when it carries none.
        code: String,
    },

    /// Content to write is longer than the write can carry: a plain write fits into one burst,
    /// the count of a burst into its parameter, and the size of a file into the open's four
    /// bytes.
    #[error("{length} bytes are longer than the write can carry")]
    RequestTooLong {
        /// The number of bytes that were to be written.
        length: usize,
    },

    /// A string parameter contains a NUL byte, which the remote reads as the string's end.
    #[error("a string parameter contains a NUL byte")]
    TextContainsNul,

    /// `/sys/sysinfo` lacks a line the app needs.
    #[error("/sys/sysinfo has no `{key}` line")]
    MissingSysInfo {
        /// The key of the missing line.
        key: &'static str,
    },

    /// A line of `/sys/sysinfo` holds a value that cannot be read.
    #[error("/sys/sysinfo has an unreadable `{key}` value")]
    InvalidSysInfo {
        /// The key of the unreadable line.
        key: &'static str,
    },

    /// `/sys/sysinfo` names a USB product id that McHarmony does not support.
    #[error("the remote reports the unsupported USB product id {product_id:#06x}")]
    UnsupportedModel {
        /// The product id the remote reported.
        product_id: u16,
    },
}
