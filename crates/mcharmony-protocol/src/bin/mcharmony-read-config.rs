//! Reads the configuration files of a connected Harmony Touch and stores each in a directory.
//!
//! Usage: `mcharmony-read-config <directory>`. The directory must exist. Each file is created in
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

use mcharmony_protocol::{ConfigurationFile, HidApi, read_configuration};

/// How the tool is called, shown when the directory is missing.
const USAGE: &str = "usage: mcharmony-read-config <directory>";

/// Reads the configuration, stores the files and reports how it ended.
fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    let (Some(directory), None) = (arguments.next(), arguments.next()) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    let directory = Path::new(&directory);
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
