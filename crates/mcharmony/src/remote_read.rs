//! Reads the configuration of the connected Harmony Touch in a child process, so that the
//! developer flag is cleared however the window's process ends.
//!
//! The read is [`mcharmony_protocol::read_configuration`], which sets the developer flag
//! `/tde/enable` for the read and clears it again on every path inside its own process. The window
//! starts McHarmony a second time with [`READ_REMOTE_ARGUMENT`], and that child runs [`serve`].
//! The child takes the end of its standard input as a cancel. The window closes that input to
//! cancel, and the system closes it when the window's process ends by any route: the close
//! button, the Quit menu item, Cmd+Q or a signal. Ctrl-C, SIGTERM and SIGHUP sent to the child
//! itself cancel it as well. A cancelled read stops before the next file and clears the flag before
//! the child exits. The child writes how the read ended to its standard output as one JSON value
//! of [`ReadOutcome`], and its progress to standard error.
//!
//! The child runs in a process group of its own, so that a signal to the window's group does not
//! reach it. It holds an exclusive lock on [`READ_LOCK_FILE`] from before it opens the remote
//! until it exits, so that a read never starts while a child of an earlier window still clears
//! the flag.

use std::env;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use iced::futures::channel::oneshot;
use mcharmony_config::ConfigurationFiles;
use mcharmony_protocol::{ConfigurationError, HidApi, RemoteConfiguration, read_configuration};
use serde::{Deserialize, Serialize};

/// The argument that starts McHarmony as the child process that reads the remote, instead of
/// opening the window.
pub const READ_REMOTE_ARGUMENT: &str = "--read-remote";

/// What McHarmony writes to standard error, before the error, when the system gives no access to
/// USB devices.
pub const USB_UNAVAILABLE: &str = "USB access is not available";

/// The file whose exclusive lock a child holds while it reads, in the directory
/// [`read_lock_path`] names.
const READ_LOCK_FILE: &str = "mcharmony-read.lock";

/// The environment variable that names the user's runtime directory on Linux, where the lock file
/// lies. Without it, the lock file lies in the system's temporary directory, which macOS keeps per
/// user.
const RUNTIME_DIRECTORY_VARIABLE: &str = "XDG_RUNTIME_DIR";

/// How long a child waits for the lock of another child before it gives up and reads nothing.
/// The other child stops after the file it is reading. That file arrives, or the read ends at the
/// first missed deadline, at most the 30 seconds of an hlapi step. The clear that follows waits at
/// most a few 2-second deadlines, so two minutes cover both with room.
const READ_LOCK_WAIT: Duration = Duration::from_secs(120);

/// Writes one line to standard error, and ignores a failed write, so that a closed terminal or a
/// gone reader can never end the read with a panic.
macro_rules! log {
    ($($line:tt)*) => {{
        let _ = writeln!(io::stderr(), $($line)*);
    }};
}

/// How a read of the remote's configuration ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadOutcome {
    /// The remote sent these files and images, and the developer flag is cleared.
    Read(ConfigurationFiles),
    /// The read was cancelled, and the developer flag is cleared.
    Cancelled,
    /// The read failed, and the developer flag is cleared or was never set. Also the outcome when
    /// the child process ended without a report, for example after a panic.
    Failed,
    /// Clearing the developer flag failed, or the flag still held another value afterwards, so
    /// the remote may stay in developer mode.
    FlagMaybeSet,
}

impl ReadOutcome {
    /// Sorts the `result` of [`read_configuration`] into an outcome the window reacts to.
    #[must_use]
    pub fn of(result: Result<RemoteConfiguration, ConfigurationError>) -> Self {
        match result {
            Ok(configuration) => Self::Read(
                configuration
                    .files
                    .into_iter()
                    .map(|file| (file.name, file.content))
                    .collect::<ConfigurationFiles>()
                    .with_images(
                        configuration
                            .images
                            .into_iter()
                            .map(|image| (image.name, image.content)),
                    ),
            ),
            Err(ConfigurationError::Cancelled) => Self::Cancelled,
            Err(ConfigurationError::ClearFailed(_) | ConfigurationError::FlagStillSet { .. }) => {
                Self::FlagMaybeSet
            }
            Err(_) => Self::Failed,
        }
    }

    /// Reads the outcome from the `report` a child process wrote. A report that is empty or no
    /// outcome means the child ended without finishing, and gives [`ReadOutcome::Failed`].
    #[must_use]
    pub fn from_report(report: &[u8]) -> Self {
        serde_json::from_slice(report).unwrap_or(Self::Failed)
    }
}

/// Cancels the read it was created with. Dropping it does not cancel.
#[derive(Debug)]
pub struct CancelHandle(mpsc::Sender<()>);

impl CancelHandle {
    /// Asks the running read to stop before the next file. The flag is cleared before the read
    /// ends, and the read still reports how it ended.
    pub fn cancel(&self) {
        // Once the read has ended, nothing listens any more, and there is nothing to cancel.
        let _ = self.0.send(());
    }
}

/// Returns a read of the first Harmony Touch in the USB device list in a child process, and the
/// handle that cancels it.
///
/// Nothing happens until the returned future is first polled, so a task that is dropped unrun
/// starts no process. The future ends with how the read ended.
pub fn read() -> (CancelHandle, impl Future<Output = ReadOutcome>) {
    let (sender, receiver) = mpsc::channel();
    let read = async move {
        let command = match env::current_exe() {
            Ok(program) => {
                let mut command = Command::new(program);
                command.arg(READ_REMOTE_ARGUMENT);
                #[cfg(unix)]
                std::os::unix::process::CommandExt::process_group(&mut command, 0);
                command
            }
            Err(error) => {
                log!("McHarmony cannot find its own program to read the remote: {error}");
                return ReadOutcome::Failed;
            }
        };
        let (outcome_sender, outcome) = oneshot::channel();
        thread::spawn(move || {
            // When the window has gone meanwhile, nobody waits for the outcome any more.
            let _ = outcome_sender.send(run_child(command, receiver));
        });
        outcome.await.unwrap_or(ReadOutcome::Failed)
    };
    (CancelHandle(sender), read)
}

/// Runs `command` as the child that reads the remote, closes its standard input once `cancel`
/// receives a cancel or its sender is gone, and returns the outcome the child reported.
///
/// The thread that closes the input lives on after the child has ended, until the sender of
/// `cancel` is gone, so that waiting for the child never waits for the window. The wait for the
/// child ends, because every receive of the protocol has a deadline, the drain of a new session
/// has a limit, and the lock wait has [`READ_LOCK_WAIT`].
fn run_child(mut command: Command, cancel: mpsc::Receiver<()>) -> ReadOutcome {
    let mut child = match command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn() {
        Ok(child) => child,
        Err(error) => {
            log!("The process that reads the remote could not be started: {error}");
            return ReadOutcome::Failed;
        }
    };
    let input = child.stdin.take();
    thread::spawn(move || {
        let _ = cancel.recv();
        drop(input);
    });
    match child.wait_with_output() {
        Ok(output) => ReadOutcome::from_report(&output.stdout),
        Err(error) => {
            log!("The process that reads the remote could not be awaited: {error}");
            ReadOutcome::Failed
        }
    }
}

/// Runs in the child process: reads the remote's configuration, writes how the read ended to
/// standard output as JSON, and returns whether the report was written.
///
/// The read is cancelled when standard input ends or the process receives Ctrl-C, SIGTERM or
/// SIGHUP. Without a way to catch those signals it reads nothing and reports
/// [`ReadOutcome::Failed`], because a signal could then end the read with the flag set. It reads
/// only once it holds the lock [`read_lock_path`] names, and reports [`ReadOutcome::Failed`]
/// without touching the remote when the lock cannot be had within [`READ_LOCK_WAIT`].
#[must_use]
pub fn serve() -> ExitCode {
    let outcome = read_until_cancelled();
    match serde_json::to_writer(io::stdout(), &outcome) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log!("The outcome of the read could not be reported: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Reads the remote's configuration with a cancel that standard input's end and the signals
/// [`serve`] names set, and writes every error to standard error.
fn read_until_cancelled() -> ReadOutcome {
    let cancel = Arc::new(AtomicBool::new(false));
    let on_signal = Arc::clone(&cancel);
    if let Err(error) = ctrlc::set_handler(move || on_signal.store(true, Ordering::SeqCst)) {
        log!("Ctrl-C, SIGTERM and SIGHUP cannot be caught, so the remote is not read: {error}");
        return ReadOutcome::Failed;
    }
    let on_end = Arc::clone(&cancel);
    thread::spawn(move || cancel_at_end_of(io::stdin(), &on_end));
    let _lock = match lock_reads(&read_lock_path(), READ_LOCK_WAIT) {
        Ok(lock) => lock,
        Err(error) => {
            log!("The lock of the reads could not be taken, so the remote is not read: {error}");
            return ReadOutcome::Failed;
        }
    };
    let api = match HidApi::new() {
        Ok(api) => api,
        Err(error) => {
            log!("{USB_UNAVAILABLE}: {error}");
            return ReadOutcome::Failed;
        }
    };
    let result = read_configuration(&api, &cancel, |line| log!("{line}"));
    if let Err(error) = &result {
        log!("The remote's configuration could not be read: {error}");
    }
    ReadOutcome::of(result)
}

/// Returns the path of the lock file every read takes: [`READ_LOCK_FILE`] in the directory
/// [`RUNTIME_DIRECTORY_VARIABLE`] names, or in the system's temporary directory.
fn read_lock_path() -> PathBuf {
    env::var_os(RUNTIME_DIRECTORY_VARIABLE)
        .map_or_else(env::temp_dir, PathBuf::from)
        .join(READ_LOCK_FILE)
}

/// Opens the file at `path`, creating it when it is missing, waits up to `wait` for an exclusive
/// lock on it, and returns the file, which holds the lock until it is dropped or the process ends.
///
/// # Errors
///
/// Returns the error of opening or locking the file, and an error of the kind
/// [`io::ErrorKind::TimedOut`] when another holder keeps the lock longer than `wait`. The thread
/// that waited for the lock then releases it as soon as it gets it.
fn lock_reads(path: &Path, wait: Duration) -> io::Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let locked = file.lock().map(|()| file);
        // After a timeout nobody waits any more, and the file and its lock go with this thread.
        let _ = sender.send(locked);
    });
    receiver
        .recv_timeout(wait)
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

/// Waits until `input` ends, or cannot be read any more, and then sets `cancel`. The window's
/// side of the child's standard input ends when the window cancels the read and when its process
/// ends.
fn cancel_at_end_of(mut input: impl Read, cancel: &AtomicBool) {
    let _ = io::copy(&mut input, &mut io::sink());
    cancel.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcharmony_config::fixtures::{LOGO, LOGO_PNG};
    use mcharmony_protocol::{ConfigurationFile, ConfigurationImage, Error};

    /// The name of a file the tests read.
    const FILE_NAME: &str = "Settings.json";

    /// The text of the file the tests read.
    const FILE_TEXT: &str = r#"{"Language":"en"}"#;

    /// The shell that runs the stand-ins for the child process.
    const SHELL: &str = "sh";

    /// The shell's argument that runs the script after it.
    const SCRIPT_ARGUMENT: &str = "-c";

    /// A child that ends the way a panic ends a Rust program: with exit status 101 and nothing on
    /// standard output.
    const PANICKING_CHILD: &str = "exit 101";

    /// A child that waits for the end of its standard input and then reports a cancelled read.
    const CANCELLED_CHILD: &str = r#"cat > /dev/null; printf '"Cancelled"'"#;

    /// Returns a command that runs `script` in [`SHELL`].
    fn child(script: &str) -> Command {
        let mut command = Command::new(SHELL);
        command.args([SCRIPT_ARGUMENT, script]);
        command
    }

    /// The files and images of a successful read become the configuration files and images under
    /// their names, the images byte for byte.
    #[test]
    fn keeps_every_file_and_image_of_a_read_under_its_name() {
        let outcome = ReadOutcome::of(Ok(RemoteConfiguration {
            files: vec![ConfigurationFile {
                name: FILE_NAME.to_owned(),
                content: FILE_TEXT.to_owned(),
            }],
            images: vec![ConfigurationImage {
                name: LOGO.to_owned(),
                content: LOGO_PNG.to_vec(),
            }],
        }));
        let ReadOutcome::Read(files) = outcome else {
            panic!("a read, got {outcome:?}");
        };
        assert_eq!(files.get(FILE_NAME), Some(FILE_TEXT));
        assert_eq!(files.len(), 1);
        assert_eq!(files.image(LOGO), Some(LOGO_PNG));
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

    /// Every outcome comes back from the report the child writes, a read with its images byte for
    /// byte, and an empty or broken report is a failed read.
    #[test]
    fn reads_every_outcome_back_from_its_report() {
        let files = [(FILE_NAME, FILE_TEXT)]
            .into_iter()
            .collect::<ConfigurationFiles>()
            .with_images([(LOGO, LOGO_PNG)]);
        for outcome in [
            ReadOutcome::Read(files),
            ReadOutcome::Cancelled,
            ReadOutcome::Failed,
            ReadOutcome::FlagMaybeSet,
        ] {
            let report = serde_json::to_vec(&outcome).unwrap();
            assert_eq!(ReadOutcome::from_report(&report), outcome);
        }
        assert_eq!(ReadOutcome::from_report(b""), ReadOutcome::Failed);
        assert_eq!(ReadOutcome::from_report(b"{"), ReadOutcome::Failed);
    }

    /// A child that panics, and so reports nothing, is a failed read.
    #[test]
    fn turns_a_panicking_read_into_a_failed_one() {
        let (_sender, receiver) = mpsc::channel();
        assert_eq!(
            run_child(child(PANICKING_CHILD), receiver),
            ReadOutcome::Failed
        );
    }

    /// A cancel closes the child's standard input, and the child's report comes back.
    #[test]
    fn cancels_the_child_by_closing_its_input() {
        let (sender, receiver) = mpsc::channel();
        CancelHandle(sender).cancel();
        assert_eq!(
            run_child(child(CANCELLED_CHILD), receiver),
            ReadOutcome::Cancelled
        );
    }

    /// The child sets its cancel once its standard input ends.
    #[test]
    fn cancels_the_read_when_the_input_ends() {
        let cancel = AtomicBool::new(false);
        cancel_at_end_of(io::empty(), &cancel);
        assert!(cancel.load(Ordering::SeqCst));
    }

    /// The child's cancel follows the end of a real pipe: it stays unset while the writer lives
    /// and writes, and is set once the writer is dropped.
    #[test]
    fn cancels_the_read_when_the_writer_of_the_pipe_ends() {
        let (reader, mut writer) = io::pipe().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let on_end = Arc::clone(&cancel);
        let reading = thread::spawn(move || cancel_at_end_of(reader, &on_end));
        writer.write_all(FILE_TEXT.as_bytes()).unwrap();
        assert!(!cancel.load(Ordering::SeqCst));
        drop(writer);
        reading.join().unwrap();
        assert!(cancel.load(Ordering::SeqCst));
    }

    /// How long the test of the lock lets a second reader wait for a held lock.
    const SHORT_LOCK_WAIT: Duration = Duration::from_millis(50);

    /// A second reader waits for a held lock and gives up after its wait, and gets the lock once
    /// the first holder has let it go.
    #[test]
    fn lets_one_read_at_a_time_hold_the_lock() {
        let path = env::temp_dir().join(format!(
            "mcharmony-test-{}-{READ_LOCK_FILE}",
            std::process::id()
        ));
        let first = lock_reads(&path, SHORT_LOCK_WAIT).unwrap();
        let second = lock_reads(&path, SHORT_LOCK_WAIT);
        assert_eq!(
            second.map(drop).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        drop(first);
        let third = lock_reads(&path, READ_LOCK_WAIT);
        assert!(third.is_ok());
        drop(third);
        std::fs::remove_file(&path).unwrap();
    }
}
