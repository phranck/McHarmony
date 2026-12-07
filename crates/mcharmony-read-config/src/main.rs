//! Reads the configuration files of a connected Harmony Touch and stores each in a directory.
//!
//! Usage: `mcharmony-read-config <directory>` or `mcharmony-read-config --clear-flag`.
//!
//! With a directory, the directory must exist. Each file and each image is created in it under
//! the name it was requested with, and an existing file is never overwritten. The files hold the owner's devices
//! and account data, so the directory belongs outside the repository.
//!
//! The read sets the developer flag `/tde/enable` and clears it again before the program stores
//! anything, also after an error or a panic. Ctrl-C, SIGTERM and SIGHUP do not end the process
//! at once: they stop the read before the next file, and the flag is cleared first. Each step can
//! wait for the remote up to the protocol's deadlines. The console shows only masked progress.
//!
//! With `--clear-flag`, the tool reads no configuration and only clears the developer flag in a
//! new session, as the read's own clear does, and prints the flag's value before.

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mcharmony_protocol::{HidApi, read_configuration, reset_developer_flag, store_new_file};

/// How the tool is called, shown when the arguments do not fit.
const USAGE: &str = "usage: mcharmony-read-config <directory> | --clear-flag";

/// The argument that makes the tool only clear the developer flag.
const CLEAR_FLAG_ARGUMENT: &str = "--clear-flag";

/// Reads the configuration and stores the files, or only clears the flag, and reports how it
/// ended.
fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    let (Some(argument), None) = (arguments.next(), arguments.next()) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    if argument == CLEAR_FLAG_ARGUMENT {
        return clear_flag();
    }
    read_into(Path::new(&argument))
}

/// Writes `line` to standard output and ignores a failed write, so that a closed pipe can never
/// stop the program before it has cleared the flag.
fn show(line: &str) {
    let _ = writeln!(io::stdout(), "{line}");
}

/// Opens USB HID, or reports why it cannot.
///
/// # Errors
///
/// Returns [`ExitCode::FAILURE`] after printing the error when `hidapi` cannot start.
fn open_usb() -> Result<HidApi, ExitCode> {
    HidApi::new().map_err(|error| {
        eprintln!("cannot open USB HID: {error}");
        ExitCode::FAILURE
    })
}

/// Clears the developer flag in a new session and prints its value before.
fn clear_flag() -> ExitCode {
    let api = match open_usb() {
        Ok(api) => api,
        Err(code) => return code,
    };
    match reset_developer_flag(&api, show) {
        Ok(before) => {
            show(&format!("cleared, the flag held {before:?} before"));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("clearing failed: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Reads the configuration, stores the files in `directory` and reports how it ended.
fn read_into(directory: &Path) -> ExitCode {
    if !directory.is_dir() {
        eprintln!("{} is not a directory", directory.display());
        return ExitCode::FAILURE;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let on_interrupt = Arc::clone(&cancel);
    if let Err(error) = ctrlc::set_handler(move || on_interrupt.store(true, Ordering::SeqCst)) {
        eprintln!("cannot catch Ctrl-C, SIGTERM and SIGHUP: {error}");
        return ExitCode::FAILURE;
    }
    let api = match open_usb() {
        Ok(api) => api,
        Err(code) => return code,
    };
    let configuration = match read_configuration(&api, &cancel, show) {
        Ok(configuration) => configuration,
        Err(error) => {
            eprintln!("reading failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let files = configuration
        .files
        .iter()
        .map(|file| (file.name.as_str(), file.content.as_bytes()));
    let images = configuration
        .images
        .iter()
        .map(|image| (image.name.as_str(), image.content.as_slice()));
    let mut stored = 0;
    for (name, content) in files.chain(images) {
        if let Err(error) = store_new_file(directory, name, content) {
            eprintln!("storing a file failed: {error}");
            return ExitCode::FAILURE;
        }
        stored += 1;
    }
    show(&format!("{stored} files stored in {}", directory.display()));
    ExitCode::SUCCESS
}
