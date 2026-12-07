//! Captures the configuration of a connected Harmony Touch with a reverse sync.
//!
//! Usage: `mcharmony-capture <output-file>`. The file must not exist yet, because it is never
//! overwritten. It receives one JSON line per hlapi exchange and holds the remote's real
//! configuration and account data, so it belongs outside the repository. The console shows
//! only masked progress. Ctrl-C stops the run at once.

use std::env;
use std::fs::OpenOptions;
use std::io::BufWriter;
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
    match capture_reverse_sync(&api, BufWriter::new(file), |line| println!("{line}")) {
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
