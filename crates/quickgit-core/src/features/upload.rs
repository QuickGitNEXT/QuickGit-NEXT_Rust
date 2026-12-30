//! Copying device files into a work tree.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// What an upload did.
#[derive(Debug, Default)]
pub struct Upload {
    /// Files now in the work tree, ready to stage.
    pub written: Vec<PathBuf>,
    /// One message per file or folder that could not be copied.
    pub failed: Vec<String>,
}

/// Copy a file or folder to `dest`, merging into what is already there.
///
/// Files with the same name are overwritten. Nothing else in an existing folder
/// is removed. Hidden files are included. A file that cannot be copied is
/// reported and the rest of the folder is still copied.
pub fn copy_merge(src: &Path, dest: &Path) -> Result<Upload, String> {
    // Copying a file onto itself truncates it, and copying a folder into itself
    // never terminates, so reject both before touching anything.
    let real_src = fs::canonicalize(src).map_err(|e| e.to_string())?;
    if let (Some(parent), Some(name)) = (dest.parent(), dest.file_name()) {
        if let Ok(parent) = fs::canonicalize(parent) {
            if parent.join(name).starts_with(&real_src) {
                return Err("source and destination overlap".into());
            }
        }
    }
    let mut upload = Upload::default();
    copy_into(src, dest, &mut upload);
    Ok(upload)
}

fn copy_into(src: &Path, dest: &Path, upload: &mut Upload) {
    // Never import Git metadata: merged into the repository it would corrupt
    // it, and in a subfolder it would create an embedded repository.
    if src.file_name().is_some_and(|n| n == ".git") {
        return;
    }
    if let Err(e) = copy_entry(src, dest, upload) {
        upload.failed.push(format!("{}: {e}", src.display()));
    }
}

fn copy_entry(src: &Path, dest: &Path, upload: &mut Upload) -> io::Result<()> {
    // Replace a link itself rather than writing through it, possibly outside the repo.
    if fs::symlink_metadata(dest).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(dest)?;
    }
    if src.is_dir() {
        fs::create_dir_all(dest)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_into(&entry.path(), &dest.join(entry.file_name()), upload);
        }
    } else {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        // Not `fs::copy`: it also copies permissions. Shared storage has no
        // executable bit, so that would strip it from scripts such as `gradlew`.
        // Writing into the existing file keeps the mode Git already knows.
        // Open the source first so a failed read never truncates the target.
        let mut from = fs::File::open(src)?;
        let mut to = fs::File::create(dest)?;
        io::copy(&mut from, &mut to)?;
        upload.written.push(dest.to_path_buf());
    }
    Ok(())
}
