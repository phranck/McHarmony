//! Saving and opening backup files: the system's open and save panels, and the file on disk.
//!
//! The panels come from `rfd`. Reading and writing the file are separate functions, so that a
//! test runs them without a panel.

use std::fs;
use std::path::Path;

use mcharmony_config::{BACKUP_FILE_EXTENSION, ConfigurationFiles, decode_backup, encode_backup};
use rfd::AsyncFileDialog;

use crate::texts::Texts;

/// What happened to a panel and the file behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileOutcome<Value> {
    /// The person closed the panel without choosing a file.
    Cancelled,
    /// The file was read or written.
    Done(Value),
    /// The file could not be read or written. The cause is written to standard error.
    Failed,
}

/// A backup file read from disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenedBackup {
    /// The file's name without its folder, as the top bar shows it.
    pub name: String,
    /// The configuration files the backup holds.
    pub files: ConfigurationFiles,
}

/// Shows the open panel for backup files, with the file type named in `texts`, and reads the
/// chosen one.
pub async fn open(texts: &'static Texts) -> FileOutcome<OpenedBackup> {
    let Some(handle) = AsyncFileDialog::new()
        .add_filter(texts.backup_file_type, &[BACKUP_FILE_EXTENSION])
        .pick_file()
        .await
    else {
        return FileOutcome::Cancelled;
    };
    match read(handle.path()) {
        Ok(backup) => FileOutcome::Done(backup),
        Err(error) => {
            eprintln!("The backup could not be opened: {error}");
            FileOutcome::Failed
        }
    }
}

/// Shows the save panel with the file name and file type of `texts`, and writes `files` as a
/// backup to the chosen file.
pub async fn save(texts: &'static Texts, files: ConfigurationFiles) -> FileOutcome<()> {
    let Some(handle) = AsyncFileDialog::new()
        .add_filter(texts.backup_file_type, &[BACKUP_FILE_EXTENSION])
        .set_file_name(format!(
            "{}.{BACKUP_FILE_EXTENSION}",
            texts.backup_file_name
        ))
        .save_file()
        .await
    else {
        return FileOutcome::Cancelled;
    };
    match write(handle.path(), &files) {
        Ok(()) => FileOutcome::Done(()),
        Err(error) => {
            eprintln!("The backup could not be saved: {error}");
            FileOutcome::Failed
        }
    }
}

/// Why a backup file could not be read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// The file could not be read from disk.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// The file's content is not a backup this version can open.
    #[error(transparent)]
    Backup(#[from] mcharmony_config::Error),
}

/// Reads the backup file at `path`.
///
/// # Errors
///
/// Returns [`ReadError::Io`] when the file cannot be read and [`ReadError::Backup`] when it is
/// not a backup this version can open.
pub fn read(path: &Path) -> Result<OpenedBackup, ReadError> {
    let files = decode_backup(&fs::read(path)?)?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(OpenedBackup { name, files })
}

/// Writes `files` as a backup to `path`, replacing a file that is there.
///
/// # Errors
///
/// Returns the error of writing the file.
pub fn write(path: &Path, files: &ConfigurationFiles) -> std::io::Result<()> {
    fs::write(path, encode_backup(files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcharmony_config::fixtures;

    /// Folder name under the system's temporary folder that holds this module's test files, so
    /// that a leftover of an interrupted run can be found.
    const TEST_FOLDER: &str = "mcharmony-backup-file-test";

    /// Creates a folder of its own for the test `name` under the temporary folder and returns
    /// it. The process id keeps two runs apart.
    fn test_folder(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir()
            .join(TEST_FOLDER)
            .join(format!("{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("the test folder can be created");
        folder
    }

    /// A saved backup file opens again with the same files and its own name.
    #[test]
    fn opens_a_saved_backup_file_with_identical_content() {
        let folder = test_folder("round-trip");
        let path = folder.join(format!("Example.{BACKUP_FILE_EXTENSION}"));
        let files = fixtures::files();
        let result = write(&path, &files)
            .map_err(ReadError::from)
            .and_then(|()| read(&path));
        fs::remove_dir_all(&folder).expect("the test folder can be removed");
        let opened = result.expect("the backup opens");
        assert_eq!(opened.files, files);
        assert_eq!(opened.name, format!("Example.{BACKUP_FILE_EXTENSION}"));
    }

    /// A file that is no backup is refused.
    #[test]
    fn refuses_a_file_that_is_not_a_backup() {
        let folder = test_folder("not-a-backup");
        let path = folder.join("notes.txt");
        let result = fs::write(&path, "notes")
            .map_err(ReadError::from)
            .and_then(|()| read(&path));
        fs::remove_dir_all(&folder).expect("the test folder can be removed");
        assert!(matches!(result, Err(ReadError::Backup(_))));
    }
}
