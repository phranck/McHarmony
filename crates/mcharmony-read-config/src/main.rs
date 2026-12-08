//! Reads the configuration files of a connected Harmony Touch and stores each in a directory.
//!
//! Usage: `mcharmony-read-config <directory>`, `mcharmony-read-config --capture-image <directory>`
//! or `mcharmony-read-config --clear-flag`.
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
//! With `--capture-image`, the tool sets and clears the flag the same way, but between them reads
//! only `index.json` and requests the first image it lists. It stores the remote's whole answer
//! to that request unparsed, under the image's name with `.answer`, to show how the remote
//! encodes an image.
//!
//! With `--clear-flag`, the tool reads no configuration and only clears the developer flag in a
//! new session, as the read's own clear does, and prints the flag's value before.

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mcharmony_protocol::{
    HidApi, capture_image_answer, read_configuration, reset_developer_flag, store_new_file,
};

/// How the tool is called, shown when the arguments do not fit.
const USAGE: &str =
    "usage: mcharmony-read-config <directory> | --capture-image <directory> | --clear-flag";

/// The argument that makes the tool only clear the developer flag.
const CLEAR_FLAG_ARGUMENT: &str = "--clear-flag";

/// The argument that makes the tool store the remote's unparsed answer for one image.
const CAPTURE_IMAGE_ARGUMENT: &str = "--capture-image";

/// What the file name of a stored answer adds to the image's name.
const ANSWER_EXTENSION: &str = ".answer";

/// Reads the configuration and stores the files, stores one image's answer, or only clears the
/// flag, and reports how it ended.
fn main() -> ExitCode {
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    match &arguments[..] {
        [argument] if argument == CLEAR_FLAG_ARGUMENT => clear_flag(),
        [argument, directory] if argument == CAPTURE_IMAGE_ARGUMENT => {
            capture_into(Path::new(directory))
        }
        [directory] => read_into(Path::new(directory)),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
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

/// Checks that `directory` is a directory, makes Ctrl-C, SIGTERM and SIGHUP set the returned
/// cancel flag, and opens USB HID, the steps every read that sets the developer flag starts with.
///
/// # Errors
///
/// Returns [`ExitCode::FAILURE`] after printing why one of the steps failed.
fn prepare_read(directory: &Path) -> Result<(Arc<AtomicBool>, HidApi), ExitCode> {
    if !directory.is_dir() {
        eprintln!("{} is not a directory", directory.display());
        return Err(ExitCode::FAILURE);
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let on_interrupt = Arc::clone(&cancel);
    if let Err(error) = ctrlc::set_handler(move || on_interrupt.store(true, Ordering::SeqCst)) {
        eprintln!("cannot catch Ctrl-C, SIGTERM and SIGHUP: {error}");
        return Err(ExitCode::FAILURE);
    }
    open_usb().map(|api| (cancel, api))
}

/// Requests one image, stores the remote's unparsed answer in `directory` and reports how it
/// ended.
fn capture_into(directory: &Path) -> ExitCode {
    let (cancel, api) = match prepare_read(directory) {
        Ok(prepared) => prepared,
        Err(code) => return code,
    };
    let capture = match capture_image_answer(&api, &cancel, show) {
        Ok(Some(capture)) => capture,
        Ok(None) => {
            eprintln!("index.json lists no image");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("capturing failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let name = format!("{}{ANSWER_EXTENSION}", capture.name);
    if let Err(error) = store_new_file(directory, &name, &capture.answer) {
        eprintln!("storing the answer failed: {error}");
        return ExitCode::FAILURE;
    }
    show(&format!(
        "{} bytes of answer stored in {}",
        capture.answer.len(),
        directory.display()
    ));
    ExitCode::SUCCESS
}

/// Reads the configuration, stores the files in `directory` and reports how it ended.
fn read_into(directory: &Path) -> ExitCode {
    let (cancel, api) = match prepare_read(directory) {
        Ok(prepared) => prepared,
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
