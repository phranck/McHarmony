//! Captures what a connected Harmony Touch sends during a reverse sync.
//!
//! Usage: `mcharmony-capture <output-file>`. The file must not exist yet, because it is never
//! overwritten. It receives one JSON line per hlapi exchange, each written as soon as the
//! exchange happened, and may hold the remote's configuration and account data, so it belongs
//! outside the repository. The console shows only masked progress. Ctrl-C ends the process at
//! once, and the file then holds every exchange up to that moment.

use std::env;
use std::fs::OpenOptions;
use std::process::ExitCode;

use mcharmony_protocol::{HidApi, capture_reverse_sync};

/// How the tool is called, shown when the output file is missing.
const USAGE: &str = "usage: mcharmony-capture <output-file>";

/// Runs the capture and reports how it ended.
fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    let (Some(path), None) = (arguments.next(), arguments.next()) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    let file = match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(file) => file,
        Err(error) => {
            eprintln!("cannot create {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let api = match HidApi::new() {
        Ok(api) => api,
        Err(error) => {
            eprintln!("cannot open USB HID: {error}");
            return ExitCode::FAILURE;
        }
    };
    match capture_reverse_sync(&api, file, |line| println!("{line}")) {
        Ok(summary) => {
            println!(
                "{:?} after {} exchanges, written to {}",
                summary.outcome,
                summary.exchanges,
                path.display()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("capture failed: {error}");
            ExitCode::FAILURE
        }
    }
}
