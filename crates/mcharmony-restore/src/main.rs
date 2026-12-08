//! Restores a McHarmony backup file onto a connected Harmony Touch.
//!
//! Usage: `mcharmony-restore <backup file> <new file for the current state> [--write]`.
//!
//! Without `--write`, the tool checks the backup and that the file for the current state can be
//! created, and sends nothing to the remote.
//!
//! With `--write`, it reads the remote's current configuration and saves it as a new backup file
//! at the second path. An existing file is never overwritten. Only once that file is written does
//! the restore start a full sync that answers the remote's requests from the backup. When the
//! save fails, nothing is written to the remote but the developer flag, which the read sets and
//! clears again. The backup must belong to the same account and remote as the connected Touch.
//!
//! Ctrl-C, SIGTERM and SIGHUP do not end the process at once. They stop the read before the next
//! file, or make the remote abort the sync while it still asks for a configuration resource. The
//! console shows only masked progress.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mcharmony_cli::{catch_signals, open_usb, show};
use mcharmony_config::{decode_backup, encode_backup};
use mcharmony_protocol::{
    AbortResult, ConfigurationFile, RestoreError, SaveError, check_backup, mask,
    restore_configuration, store_new_file,
};

/// How the tool is called, shown when the arguments do not fit.
const USAGE: &str =
    "usage: mcharmony-restore <backup file> <new file for the current state> [--write]";

/// The argument that lets the tool write to the remote.
const WRITE_ARGUMENT: &str = "--write";

/// The directory a file name without a directory part is created in.
const CURRENT_DIRECTORY: &str = ".";

/// What the arguments ask for.
#[derive(Debug, PartialEq, Eq)]
struct Request {
    /// The backup file to restore.
    backup: PathBuf,
    /// The new backup file the remote's current configuration is saved to.
    current: PathBuf,
    /// Whether the tool may write to the remote, which [`WRITE_ARGUMENT`] allows.
    write: bool,
}

/// Checks the backup, and restores it when the arguments allow it, and reports how it ended.
fn main() -> ExitCode {
    let Some(request) = parse_arguments(env::args_os().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    let backup = match read_backup(&request.backup) {
        Ok(backup) => backup,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = check_backup(&backup) {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    if let Err(error) = new_file_place(&request.current) {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    if !request.write {
        show(&format!(
            "the file is a valid backup; nothing was sent to the remote, and with \
             {WRITE_ARGUMENT} its account and remote are checked against the connected Touch \
             before anything is written"
        ));
        return ExitCode::SUCCESS;
    }
    restore(&backup, &request.current)
}

/// Reads the [`Request`] from the arguments after the program name, or returns `None` when they
/// do not fit [`USAGE`].
fn parse_arguments(arguments: impl IntoIterator<Item = OsString>) -> Option<Request> {
    let arguments: Vec<OsString> = arguments.into_iter().collect();
    let (backup, current, write) = match arguments.as_slice() {
        [backup, current] => (backup, current, false),
        [backup, current, flag] if flag == WRITE_ARGUMENT => (backup, current, true),
        _ => return None,
    };
    Some(Request {
        backup: PathBuf::from(backup),
        current: PathBuf::from(current),
        write,
    })
}

/// Reads the backup file at `path` as the files the protocol crate restores.
///
/// # Errors
///
/// Returns a message when the file cannot be read or is not a backup this build opens.
fn read_backup(path: &Path) -> Result<Vec<ConfigurationFile>, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let files = decode_backup(&bytes)
        .map_err(|error| format!("{} cannot be opened: {error}", path.display()))?;
    Ok(ConfigurationFile::all_in(&files))
}

/// Returns the directory and the file name a new file at `path` is created under.
///
/// # Errors
///
/// Returns a message when the file exists already, its directory does not exist, or it has no
/// file name in UTF-8.
fn new_file_place(path: &Path) -> Result<(&Path, &str), String> {
    let directory = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new(CURRENT_DIRECTORY),
    };
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("{} has no file name in UTF-8", path.display()))?;
    if !directory.is_dir() {
        return Err(format!("{} is not a directory", directory.display()));
    }
    if path.exists() {
        return Err(format!("{} exists already", path.display()));
    }
    Ok((directory, name))
}

/// Saves `files`, the remote's current configuration, as a new backup file at `path`.
///
/// # Errors
///
/// Returns the error of [`new_file_place`] and of creating and writing the file.
fn save_current(path: &Path, files: &[ConfigurationFile]) -> Result<(), SaveError> {
    let (directory, name) = new_file_place(path)?;
    let files = ConfigurationFile::into_set(files.iter().cloned());
    store_new_file(directory, name, &encode_backup(&files))?;
    Ok(())
}

/// Restores `backup` onto the connected Touch after saving its current configuration at
/// `current`, and reports how it ended.
fn restore(backup: &[ConfigurationFile], current: &Path) -> ExitCode {
    let cancel = match catch_signals() {
        Ok(cancel) => cancel,
        Err(code) => return code,
    };
    let api = match open_usb() {
        Ok(api) => api,
        Err(code) => return code,
    };
    let save = |files: &[ConfigurationFile]| save_current(current, files);
    match restore_configuration(&api, backup, save, &cancel, show) {
        Ok(()) => {
            show(&format!(
                "restored; the configuration before is saved in {}",
                current.display()
            ));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}", failure_line(&error));
            if let Some(warning) = unknown_state_warning(&error, current) {
                eprintln!("{warning}");
            }
            ExitCode::FAILURE
        }
    }
}

/// Returns the line that says the restore failed, with every part of `error` that may name the
/// account or the remote masked.
fn failure_line(error: &RestoreError) -> String {
    mask(&format!("restoring failed: {error}"))
}

/// Returns the line that warns that the remote's configuration is not known after `error`, which
/// names the file at `current` the configuration before is saved in. That is the case when the
/// remote finished the sync after a refused request, or when it did not confirm the abort the
/// restore asked for. Returns `None` for every other error.
fn unknown_state_warning(error: &RestoreError, current: &Path) -> Option<String> {
    let reason = match (error, error.abort()) {
        (RestoreError::FinishedDespiteRefusal, _) => {
            "the remote finished the sync after a refused request".to_owned()
        }
        (_, Some(AbortResult::Unconfirmed | AbortResult::Finished)) => error.abort()?.to_string(),
        _ => return None,
    };
    Some(format!(
        "warning: {reason}, so the remote's configuration is not known; the configuration before \
         is saved in {}",
        current.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcharmony_protocol::Outcome;

    /// A folder of its own under the system's temporary folder for the test `name`. The process
    /// id keeps two runs apart.
    fn scratch(name: &str) -> PathBuf {
        let folder =
            env::temp_dir().join(format!("mcharmony-restore-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Invented configuration files.
    fn files() -> Vec<ConfigurationFile> {
        [mcharmony_config::INDEX, mcharmony_config::ACTIVITY_LIST]
            .into_iter()
            .map(|name| ConfigurationFile {
                name: name.to_owned(),
                content: format!("{{\"file\":\"{name}\"}}"),
            })
            .collect()
    }

    /// Two paths check the backup only, and `--write` after them allows the restore. Anything
    /// else does not fit.
    #[test]
    fn reads_the_arguments() {
        let request = |write| Request {
            backup: PathBuf::from("old.mcharmony"),
            current: PathBuf::from("now.mcharmony"),
            write,
        };
        let parse = |arguments: &[&str]| parse_arguments(arguments.iter().map(OsString::from));
        assert_eq!(
            parse(&["old.mcharmony", "now.mcharmony"]),
            Some(request(false))
        );
        assert_eq!(
            parse(&["old.mcharmony", "now.mcharmony", WRITE_ARGUMENT]),
            Some(request(true))
        );
        for arguments in [
            &["old.mcharmony"][..],
            &["old.mcharmony", "now.mcharmony", "--force"],
            &[WRITE_ARGUMENT, "old.mcharmony", "now.mcharmony"],
        ] {
            assert_eq!(parse(arguments), None, "{arguments:?}");
        }
    }

    /// The current configuration is saved as a backup file that opens again with every file,
    /// and the read of that file gives the same files back.
    #[test]
    fn saves_the_current_configuration_as_a_backup_that_opens_again() {
        let folder = scratch("save");
        let path = folder.join("now.mcharmony");
        let saved = save_current(&path, &files());
        let opened = read_backup(&path);
        fs::remove_dir_all(&folder).unwrap();
        saved.unwrap();
        let mut expected = files();
        expected.sort_by(|one, other| one.name.cmp(&other.name));
        assert_eq!(opened.unwrap(), expected);
    }

    /// An existing file is never overwritten, so the save fails and the restore does not start.
    #[test]
    fn refuses_to_overwrite_a_file() {
        let folder = scratch("existing");
        let path = folder.join("now.mcharmony");
        fs::write(&path, "kept").unwrap();
        let saved = save_current(&path, &files());
        let kept = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert!(saved.is_err());
        assert_eq!(kept, "kept");
    }

    /// A file in a directory that does not exist cannot be saved.
    #[test]
    fn refuses_a_directory_that_does_not_exist() {
        let path = env::temp_dir()
            .join(format!("mcharmony-restore-missing-{}", std::process::id()))
            .join("now.mcharmony");
        assert!(new_file_place(&path).is_err());
    }

    /// A confirmed abort and an error that leaves the remote as it was get no warning. An abort
    /// that is not confirmed, a remote that finished instead of aborting, and a remote that
    /// finished after a refused request each get a line that names the saved file.
    #[test]
    fn warns_when_the_remote_state_is_not_known() {
        let current = Path::new("now.mcharmony");
        let not_finished = |abort| RestoreError::NotFinished {
            outcome: Outcome::Idle,
            abort,
        };
        assert_eq!(
            unknown_state_warning(&not_finished(AbortResult::Confirmed), current),
            None
        );
        assert_eq!(
            unknown_state_warning(&RestoreError::Canceled, current),
            None
        );
        for error in [
            not_finished(AbortResult::Unconfirmed),
            not_finished(AbortResult::Finished),
            RestoreError::FinishedDespiteRefusal,
        ] {
            let warning = unknown_state_warning(&error, current).unwrap();
            assert!(warning.contains("now.mcharmony"), "{warning}");
        }
    }

    /// The failure line masks what may name the account or the remote.
    #[test]
    fn masks_the_failure_line() {
        let error = RestoreError::InvalidBackup {
            reason: "owner@example.com".to_owned(),
        };
        assert!(!failure_line(&error).contains("owner@example.com"));
    }

    /// A bare file name is created in the current directory.
    #[test]
    fn places_a_bare_file_name_in_the_current_directory() {
        let name = format!("mcharmony-restore-bare-{}.mcharmony", std::process::id());
        assert_eq!(
            new_file_place(Path::new(&name)).unwrap(),
            (Path::new(CURRENT_DIRECTORY), name.as_str())
        );
    }
}
