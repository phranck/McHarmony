//! Reads the configuration files of a connected Harmony Touch and stores each in a directory.
//!
//! Usage: `mcharmony-read-config <directory>` or `mcharmony-read-config --clear-flag`. With
//! `--clear-flag` the tool reads no configuration and only clears the developer flag
//! `/tde/enable` in a new session, as the read's own clear does, and prints the flag's value before
//! and after. Otherwise the directory must exist. Each file is created in
//! it under the name it was requested with, and an existing file is never overwritten. The files
//! hold the owner's devices and account data, so the directory belongs outside the repository.
//!
//! The read sets the developer flag `/tde/enable` and clears it again before the program stores
//! anything, also after an error. Ctrl-C does not end the process at once: it stops the read
//! before the next file, and the flag is cleared first. Each step can wait for the remote up to
//! the protocol's deadlines. The console shows only masked progress.

use std::env;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mcharmony_protocol::{ConfigurationFile, HidApi, read_configuration, reset_developer_flag};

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

/// Clears the developer flag in a new session and prints its value before and after.
fn clear_flag() -> ExitCode {
    let api = match HidApi::new() {
        Ok(api) => api,
        Err(error) => {
            eprintln!("cannot open USB HID: {error}");
            return ExitCode::FAILURE;
        }
    };
    match reset_developer_flag(&api, |line| println!("{line}")) {
        Ok(reset) => {
            println!("before {:?}, after {:?}", reset.before, reset.after);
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
        eprintln!("cannot catch Ctrl-C: {error}");
        return ExitCode::FAILURE;
    }
    let api = match HidApi::new() {
        Ok(api) => api,
        Err(error) => {
            eprintln!("cannot open USB HID: {error}");
            return ExitCode::FAILURE;
        }
    };
    let files = match read_configuration(&api, &cancel, |line| println!("{line}")) {
        Ok(files) => files,
        Err(error) => {
            eprintln!("reading failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    for file in &files {
        if let Err(error) = store(directory, file) {
            eprintln!("storing a file failed: {error}");
            return ExitCode::FAILURE;
        }
    }
    println!("{} files stored in {}", files.len(), directory.display());
    ExitCode::SUCCESS
}

/// Creates `file` in `directory` under its name and writes its content.
///
/// # Errors
///
/// Returns an error when the name is not a plain file name, which would leave `directory`, or
/// when the file exists or cannot be written.
fn store(directory: &Path, file: &ConfigurationFile) -> std::io::Result<()> {
    let name = Path::new(&file.name);
    if !matches!(
        name.components().collect::<Vec<_>>()[..],
        [Component::Normal(_)]
    ) {
        return Err(std::io::Error::other(
            "the remote named a file that is not a plain file name",
        ));
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join(name))?
        .write_all(file.content.as_bytes())
}
