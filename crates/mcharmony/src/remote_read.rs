//! Reads the configuration of the connected Harmony Touch on a thread of its own, so that the
//! window stays responsive while the remote answers.
//!
//! The read is [`mcharmony_protocol::read_configuration`], which sets the developer flag
//! `/tde/enable` for the read and clears it again on every path. A cancel stops the read before
//! the next file, and the flag is cleared before the read ends.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;

use iced::futures::channel::oneshot;
use mcharmony_config::ConfigurationFiles;
use mcharmony_protocol::{ConfigurationError, ConfigurationFile, HidApi, read_configuration};

/// How a read of the remote's configuration ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadOutcome {
    /// The remote sent these files, and the developer flag is cleared.
    Read(ConfigurationFiles),
    /// The read was cancelled, and the developer flag is cleared.
    Cancelled,
    /// The read failed, and the developer flag is cleared or was never set.
    Failed,
    /// Clearing the developer flag failed, or the flag still held another value afterwards, so
    /// the remote may stay in developer mode.
    FlagMaybeSet,
}

impl ReadOutcome {
    /// Sorts the `result` of [`read_configuration`] into an outcome the window reacts to, and
    /// writes every error to standard error.
    #[must_use]
    pub fn of(result: Result<Vec<ConfigurationFile>, ConfigurationError>) -> Self {
        match result {
            Ok(files) => Self::Read(
                files
                    .into_iter()
                    .map(|file| (file.name, file.content))
                    .collect(),
            ),
            Err(ConfigurationError::Cancelled) => Self::Cancelled,
            Err(error) => {
                eprintln!("The remote's configuration could not be read: {error}");
                match error {
                    ConfigurationError::ClearFailed(_)
                    | ConfigurationError::FlagStillSet { .. } => Self::FlagMaybeSet,
                    _ => Self::Failed,
                }
            }
        }
    }
}

/// Reads the configuration of the first Harmony Touch in the USB device list on a new thread,
/// and returns how the read ended.
///
/// Nothing happens until the returned future is first polled, so a task that is dropped unrun
/// never touches USB. Setting `cancel` stops the read before the next file. The read's masked
/// progress goes to standard error.
pub async fn read(cancel: Arc<AtomicBool>) -> ReadOutcome {
    let (sender, receiver) = oneshot::channel();
    thread::spawn(move || {
        let outcome = match HidApi::new() {
            Ok(api) => ReadOutcome::of(read_configuration(&api, &cancel, |line| {
                eprintln!("{line}");
            })),
            Err(error) => {
                eprintln!("USB access is not available: {error}");
                ReadOutcome::Failed
            }
        };
        let _ = sender.send(outcome);
    });
    receiver.await.unwrap_or(ReadOutcome::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcharmony_protocol::Error;

    /// The name of a file the tests read.
    const FILE_NAME: &str = "Settings.json";

    /// The text of the file the tests read.
    const FILE_TEXT: &str = r#"{"Language":"en"}"#;

    /// The files of a successful read become the configuration files under their names.
    #[test]
    fn keeps_every_file_of_a_read_under_its_name() {
        let outcome = ReadOutcome::of(Ok(vec![ConfigurationFile {
            name: FILE_NAME.to_owned(),
            content: FILE_TEXT.to_owned(),
        }]));
        let ReadOutcome::Read(files) = outcome else {
            panic!("a read, got {outcome:?}");
        };
        assert_eq!(files.get(FILE_NAME), Some(FILE_TEXT));
        assert_eq!(files.len(), 1);
    }

    /// A failed clear and a flag that stays set warn that the flag may be set, a cancel is only a
    /// cancel, and every other error is a failed read.
    #[test]
    fn tells_a_flag_that_may_be_set_from_a_failed_read() {
        assert_eq!(
            ReadOutcome::of(Err(ConfigurationError::ClearFailed(Error::NotConnected))),
            ReadOutcome::FlagMaybeSet
        );
        assert_eq!(
            ReadOutcome::of(Err(ConfigurationError::FlagStillSet {
                value: "1".to_owned()
            })),
            ReadOutcome::FlagMaybeSet
        );
        assert_eq!(
            ReadOutcome::of(Err(ConfigurationError::Cancelled)),
            ReadOutcome::Cancelled
        );
        assert_eq!(
            ReadOutcome::of(Err(ConfigurationError::Protocol(Error::NotConnected))),
            ReadOutcome::Failed
        );
        assert_eq!(
            ReadOutcome::of(Err(ConfigurationError::InvalidIndex)),
            ReadOutcome::Failed
        );
    }
}
