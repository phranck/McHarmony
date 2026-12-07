//! Storing what the remote sent in a new file, without ever overwriting one.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Component, Path};

/// Creates the file `name` in `directory` and writes `content` to it.
///
/// `name` comes from the remote or from a measurement, so it must be a plain file name that stays
/// inside `directory`, and an existing file is never overwritten.
///
/// # Errors
///
/// Returns an error when `name` is not a plain file name, when the file exists already, and when
/// it cannot be created or written.
pub fn store_new_file(directory: &Path, name: &str, content: &[u8]) -> io::Result<()> {
    let name = Path::new(name);
    if !matches!(
        name.components().collect::<Vec<_>>()[..],
        [Component::Normal(_)]
    ) {
        return Err(io::Error::other(format!(
            "{} is not a plain file name",
            name.display()
        )));
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join(name))?
        .write_all(content)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new directory under the system's temporary directory for one test, named after `test`.
    fn scratch(test: &str) -> std::path::PathBuf {
        let directory =
            std::env::temp_dir().join(format!("mcharmony-store-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    /// A plain name is created with its content, and a second store under that name is refused.
    #[test]
    fn creates_a_file_once() {
        let directory = scratch("once");
        store_new_file(&directory, "a.json", b"{}").unwrap();
        assert_eq!(std::fs::read(directory.join("a.json")).unwrap(), b"{}");
        assert!(store_new_file(&directory, "a.json", b"[]").is_err());
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// A name that would leave the directory or name a directory is refused.
    #[test]
    fn refuses_a_name_that_is_not_a_plain_file_name() {
        let directory = scratch("names");
        for name in ["../a.json", "sub/a.json", "/a.json", ".."] {
            assert!(store_new_file(&directory, name, b"{}").is_err(), "{name}");
        }
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
