//! What the McHarmony command line tools share.
//!
//! The crate depends only on `hidapi` and `ctrlc`, so the protocol crate's own binary can use it
//! without a cycle.

use std::io::{self, Write};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hidapi::HidApi;

/// Writes `line` to standard output and ignores a failed write, so that a closed pipe can never
/// stop a tool before it has cleared the developer flag or made the remote abort.
pub fn show(line: &str) {
    let _ = writeln!(io::stdout(), "{line}");
}

/// Returns a cancel that Ctrl-C, SIGTERM and SIGHUP set instead of ending the process.
///
/// # Errors
///
/// Returns the error of `ctrlc` when the handler cannot be installed, for example because the
/// process installed one before.
pub fn cancel_on_signals() -> Result<Arc<AtomicBool>, ctrlc::Error> {
    let cancel = Arc::new(AtomicBool::new(false));
    let on_signal = Arc::clone(&cancel);
    ctrlc::set_handler(move || on_signal.store(true, Ordering::SeqCst))?;
    Ok(cancel)
}

/// Returns the cancel of [`cancel_on_signals`] for a tool, or prints why the signals cannot be
/// caught.
///
/// # Errors
///
/// Returns [`ExitCode::FAILURE`] after printing the error of [`cancel_on_signals`].
pub fn catch_signals() -> Result<Arc<AtomicBool>, ExitCode> {
    cancel_on_signals().map_err(|error| {
        eprintln!("cannot catch Ctrl-C, SIGTERM and SIGHUP: {error}");
        ExitCode::FAILURE
    })
}

/// Opens USB HID for a tool, or prints why it cannot.
///
/// # Errors
///
/// Returns [`ExitCode::FAILURE`] after printing the error when `hidapi` cannot start.
pub fn open_usb() -> Result<HidApi, ExitCode> {
    HidApi::new().map_err(|error| {
        eprintln!("cannot open USB HID: {error}");
        ExitCode::FAILURE
    })
}
