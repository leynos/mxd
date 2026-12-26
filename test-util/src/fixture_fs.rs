//! Capability-scoped filesystem helpers for staging and reading files.
//!
//! Tests stage files at paths they have just created (usually inside a
//! `TempDir`). These helpers open the file's parent directory as a
//! `cap_std::fs::Dir` handle and perform the operation through it, so callers
//! need no ambient `std::fs` calls. The ambient authority is requested here,
//! once, rather than scattered through the callers.
//!
//! # Permitted scope
//!
//! Use the helpers for fixture staging in tests, for the validator's
//! configuration read, and for `postgres::worker` verification of the selected
//! worker binary. The validator read takes an operator-supplied path
//! (`MXD_VALIDATOR_CONFIG`). The readers and `metadata`
//! follow symbolic links the way the standard library does, so an
//! operator-selected file may be a link to a file outside its directory. Do
//! not use the helpers in the server's own production code paths; those take
//! explicit capability handles instead.

use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};

use cap_std::{
    ambient_authority,
    fs::{Dir, Permissions, PermissionsExt as _},
};

/// The most symbolic links the readers follow before giving up.
const MAX_LINK_HOPS: usize = 40;

/// Split `path` into the directory that holds it and its file name.
fn parent_and_name(path: &Path) -> io::Result<(PathBuf, PathBuf)> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} has no file name", path.display()),
        )
    })?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    Ok((parent, PathBuf::from(name)))
}

/// Open the directory that holds `path` and return it with the file name.
fn open_parent(path: &Path) -> io::Result<(Dir, PathBuf)> {
    let (parent, name) = parent_and_name(path)?;
    Ok((Dir::open_ambient_dir(parent, ambient_authority())?, name))
}

/// The nearest ancestor of `dir` that exists, treating an empty path as `.`.
fn nearest_existing_ancestor(dir: &Path) -> io::Result<PathBuf> {
    dir.ancestors()
        .map(|ancestor| {
            if ancestor.as_os_str().is_empty() {
                Path::new(".")
            } else {
                ancestor
            }
        })
        .find(|ancestor| ancestor.is_dir())
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("no existing ancestor of {}", dir.display()),
            )
        })
}

/// The part of `parent` below its nearest existing ancestor `existing`.
///
/// A relative `parent` whose ancestor is the working directory (`.`) is wholly
/// missing; `.` itself has nothing missing.
fn missing_suffix<'a>(parent: &'a Path, existing: &Path) -> io::Result<&'a Path> {
    if parent == Path::new(".") {
        Ok(Path::new(""))
    } else if existing == Path::new(".") && parent.is_relative() {
        Ok(parent)
    } else {
        parent
            .strip_prefix(existing)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
    }
}

/// Write `contents` to the file at `path`, creating or truncating it.
///
/// # Errors
///
/// Returns an error if the parent directory cannot be opened or the file
/// cannot be written.
///
/// # Examples
///
/// ```
/// use test_util::fixture_fs::{read_to_string, write_file};
///
/// let dir = tempfile::tempdir()?;
/// let path = dir.path().join("note.txt");
/// write_file(&path, b"hello")?;
/// assert_eq!(
///     read_to_string(&path)?,
///     "hello",
///     "the file reads back as written"
/// );
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn write_file(path: &Path, contents: &[u8]) -> io::Result<()> {
    let (dir, name) = open_parent(path)?;
    dir.write(name, contents)
}

/// Write `contents` to the file at `path`, creating missing parent directories.
///
/// A relative `path` is resolved against the working directory.
///
/// # Errors
///
/// Returns an error if no ancestor of `path` exists, a directory cannot be
/// created, or the file cannot be written.
///
/// # Examples
///
/// ```
/// use test_util::fixture_fs::{read_to_string, write_file_creating_parents};
///
/// let dir = tempfile::tempdir()?;
/// let path = dir.path().join("a").join("b").join("note.txt");
/// write_file_creating_parents(&path, b"nested")?;
/// assert_eq!(read_to_string(&path)?, "nested", "the parents were created");
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn write_file_creating_parents(path: &Path, contents: &[u8]) -> io::Result<()> {
    let (parent, _) = parent_and_name(path)?;
    let existing = nearest_existing_ancestor(&parent)?;
    let missing = missing_suffix(&parent, &existing)?;
    if !missing.as_os_str().is_empty() {
        Dir::open_ambient_dir(&existing, ambient_authority())?.create_dir_all(missing)?;
    }
    write_file(path, contents)
}

/// Write `contents` to the file at `path` and mark it executable (mode 0o755).
///
/// # Errors
///
/// Returns an error if the file cannot be written or its permissions cannot
/// be changed.
///
/// # Examples
///
/// ```
/// use std::os::unix::fs::PermissionsExt as _;
///
/// use test_util::fixture_fs::write_executable;
///
/// let dir = tempfile::tempdir()?;
/// let path = dir.path().join("run.sh");
/// write_executable(&path, b"#!/bin/sh\n")?;
/// let mode = std::fs::metadata(&path)?.permissions().mode();
/// assert_eq!(mode & 0o777, 0o755, "the script is executable");
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn write_executable(path: &Path, contents: &[u8]) -> io::Result<()> {
    let (dir, name) = open_parent(path)?;
    dir.write(&name, contents)?;
    dir.set_permissions(&name, Permissions::from_mode(0o755))
}

/// Resolves a symbolic link's target relative to the directory holding
/// `current`.
fn resolve_link_target(current: &Path, target: PathBuf) -> io::Result<PathBuf> {
    if target.is_absolute() {
        return Ok(target);
    }
    let (parent, _) = parent_and_name(current)?;
    Ok(parent.join(target))
}

/// Opens the parent of `current` and returns the directory, file name, and
/// next link target when `current` is a symbolic link.
fn open_link_step(current: &Path) -> io::Result<(Dir, PathBuf, Option<PathBuf>)> {
    let (dir, name) = open_parent(current)?;
    if !dir.symlink_metadata(&name)?.is_symlink() {
        return Ok((dir, name, None));
    }
    let target = dir.read_link_contents(&name)?;
    let next = resolve_link_target(current, target)?;
    Ok((dir, name, Some(next)))
}

/// Resolves `path` through symbolic links and returns its containing directory
/// handle and final file name.
fn resolve_final(path: &Path) -> io::Result<(Dir, PathBuf)> {
    let mut current = path.to_path_buf();
    for _ in 0..=MAX_LINK_HOPS {
        let (dir, name, next) = open_link_step(&current)?;
        match next {
            None => return Ok((dir, name)),
            Some(target) => current = target,
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("too many symbolic links while reading {}", path.display()),
    ))
}

/// Read the whole file at `path` into bytes, following symbolic links.
///
/// A link may point outside the directory that holds it: each hop re-opens the
/// directory that holds the link's target, up to a bounded number of hops.
/// This crate-internal helper backs [`read_to_string`] and `postgres::worker`
/// digest verification.
///
/// # Errors
///
/// Returns an error if the file cannot be opened or the chain of links is too
/// long.
pub(crate) fn read_bytes(path: &Path) -> io::Result<Vec<u8>> {
    let (dir, name) = resolve_final(path)?;
    dir.read(&name)
}

/// Read a UTF-8 configuration file, admitting at most `limit` source bytes.
///
/// The extra byte distinguishes an exact fit from an oversized file. As for
/// [`read_to_string`], the final component may be a symbolic link.
///
/// # Errors
///
/// Propagates file errors and rejects excess bytes before UTF-8 decoding.
///
/// # Examples
///
/// ```
/// use test_util::fixture_fs::{read_to_string_bounded, write_file};
/// let dir = tempfile::tempdir()?;
/// let path = dir.path().join("config");
/// write_file(&path, b"abc")?;
/// assert!(
///     read_to_string_bounded(&path, 2).is_err(),
///     "three bytes exceed two"
/// );
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn read_to_string_bounded(path: &Path, limit: u64) -> io::Result<String> {
    let (dir, name) = resolve_final(path)?;
    read_bounded(dir.open(name)?, limit)
}

fn read_bounded(reader: impl Read, limit: u64) -> io::Result<String> {
    let probe = limit.checked_add(1).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "no room for a lookahead byte")
    })?;
    let mut input = reader.take(probe);
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes)?;
    if input.limit() == 0 {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            format!("file exceeds {limit} bytes"),
        ));
    }
    String::from_utf8(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Query metadata for `path`, following symbolic links.
///
/// # Errors
///
/// Returns an error if the file cannot be inspected or the chain of links is
/// too long.
#[cfg(any(test, feature = "postgres"))]
pub(crate) fn metadata(path: &Path) -> io::Result<cap_std::fs::Metadata> {
    let (dir, name) = resolve_final(path)?;
    dir.metadata(&name)
}

/// Read the whole file at `path` into a string, following symbolic links.
///
/// A link may point outside the directory that holds it: each hop re-opens the
/// directory that holds the link's target, up to a bounded number of hops.
///
/// # Errors
///
/// Returns an error if the file cannot be opened, is not valid UTF-8, or the
/// chain of links is too long.
///
/// # Examples
///
/// ```
/// use test_util::fixture_fs::{read_to_string, write_file};
///
/// let dir = tempfile::tempdir()?;
/// let path = dir.path().join("note.txt");
/// write_file(&path, b"hello")?;
/// assert_eq!(
///     read_to_string(&path)?,
///     "hello",
///     "the file reads back as written"
/// );
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn read_to_string(path: &Path) -> io::Result<String> {
    let bytes = read_bytes(path)?;
    String::from_utf8(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

#[cfg(test)]
#[path = "fixture_fs_tests.rs"]
mod tests;
