//! Lets only one copy of the app run at a time.
//!
//! The running copy holds an exclusive lock on a file in the temp folder. The system drops the
//! lock when the process ends, however it ends, so a crash never leaves the app unable to
//! start. Copies would otherwise share, and overwrite, one QSPICE temp folder.
use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

/// Another copy holds the lock.
#[derive(Debug)]
pub struct AlreadyRunning;

/// Claims the app for this process. Keep what is returned alive for as long as the app runs.
pub fn claim() -> Result<Option<File>, AlreadyRunning> {
    claim_at(&std::env::temp_dir().join("rc_filter_lab.lock"))
}

/// `Ok(None)` means the lock could not be tried at all: starting anyway beats never starting.
fn claim_at(path: &Path) -> Result<Option<File>, AlreadyRunning> {
    let opened = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path);
    let Ok(file) = opened else {
        return Ok(None);
    };
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Err(AlreadyRunning),
        Err(TryLockError::Error(_)) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_claim_fails_until_the_first_is_dropped() {
        let path = std::env::temp_dir().join(format!("rc_lab_lock_test_{}", std::process::id()));
        let first = claim_at(&path).expect("nothing else holds it");
        assert!(first.is_some());
        assert!(claim_at(&path).is_err());
        drop(first);
        assert!(claim_at(&path).is_ok());
        let _ = std::fs::remove_file(&path);
    }
}
