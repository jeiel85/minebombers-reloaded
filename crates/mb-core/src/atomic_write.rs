//! Replacing a file without ever leaving a half-written one behind.
//!
//! The record files (`PLAYERS.DAT`, `HIGHSCOR.DAT`, ...) are read back only when they have exactly the
//! expected length; anything else is treated as "no records". A plain `std::fs::write` truncates the old file
//! first, so a full disk or a crash in the middle of a save left a short file, and the next save then wrote an
//! empty table over every player's statistics. Writing a sibling file and renaming it over the old one means
//! the old file stays as it was until the new one is complete.
use std::io::Write;
use std::path::{Path, PathBuf};

/// Input: the file to replace and its new contents.
/// Output: `Ok` once `path` holds exactly `contents`; on error `path` is left as it was before the call.
/// Why: see the module comment; a failed save must not destroy the records that were already there.
pub fn write_atomic(path: &Path, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
  let temp = temp_path(path)?;
  let result = write_and_replace(&temp, path, contents.as_ref());
  if result.is_err() {
    // The original error is what the caller needs; a temp file that cannot be removed either is only clutter
    // that the next successful save overwrites.
    let _ = std::fs::remove_file(&temp);
  }
  result
}

fn temp_path(path: &Path) -> std::io::Result<PathBuf> {
  let name = path.file_name().ok_or_else(|| {
    std::io::Error::new(
      std::io::ErrorKind::InvalidInput,
      format!("'{}' does not name a file", path.display()),
    )
  })?;
  let mut temp_name = name.to_os_string();
  temp_name.push(".tmp");
  Ok(path.with_file_name(temp_name))
}

fn write_and_replace(temp: &Path, path: &Path, contents: &[u8]) -> std::io::Result<()> {
  let mut file = std::fs::File::create(temp)?;
  file.write_all(contents)?;
  file.sync_all()?;
  drop(file);
  // `rename` replaces an existing target on both Windows and Unix
  std::fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mb-atomic-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
  }

  #[test]
  fn replaces_the_file_and_leaves_no_temp_file() {
    let dir = test_dir("replace");
    let path = dir.join("PLAYERS.DAT");
    std::fs::write(&path, b"old contents").unwrap();

    write_atomic(&path, b"new").unwrap();

    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    assert!(!dir.join("PLAYERS.DAT.tmp").exists());
    std::fs::remove_dir_all(&dir).unwrap();
  }

  #[test]
  fn creates_a_missing_file() {
    let dir = test_dir("create");
    let path = dir.join("HIGHSCOR.DAT");

    write_atomic(&path, [1u8, 2, 3]).unwrap();

    assert_eq!(std::fs::read(&path).unwrap(), [1, 2, 3]);
    std::fs::remove_dir_all(&dir).unwrap();
  }

  #[test]
  fn a_failed_write_keeps_the_old_file() {
    let dir = test_dir("fail");
    let path = dir.join("PLAYERS.DAT");
    std::fs::write(&path, b"every player's statistics").unwrap();
    // A directory where the temp file should go makes creating it fail, as a full disk or a read-only
    // folder would.
    std::fs::create_dir(dir.join("PLAYERS.DAT.tmp")).unwrap();

    assert!(write_atomic(&path, b"").is_err());

    assert_eq!(std::fs::read(&path).unwrap(), b"every player's statistics");
    std::fs::remove_dir_all(&dir).unwrap();
  }
}
