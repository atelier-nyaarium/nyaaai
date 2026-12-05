//! OS path semantics.

use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fmt::{self, Display, Formatter};
use std::fs;
use std::io;
use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf, is_separator};

////////////////////////////////
//  Interfaces & Types

/// Root-resolution refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unresolved {
    /// Leaves root.
    Outside,
    /// Dangling link.
    Dangling,
    /// Missing-tail `..` is refused.
    Up,
    /// Windows path alias.
    Alias,
    /// Filesystem walk failed.
    Unreadable,
    /// Root does not resolve.
    NoRoot,
}

/// Root-relative `/` path; `.` denotes root, or refusal.
pub type ResolvedIn = Result<String, Unresolved>;

/// Path-shape refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathRefused {
    Dangling,
    Up,
    Alias,
}

enum Part<'a> {
    Up,
    Name(&'a OsStr),
}

////////////////////////////////
//  Constants

const WINDOWS: bool = cfg!(windows);

////////////////////////////////
//  Classes

impl Unresolved {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Outside => "outside",
            Self::Dangling => "dangling",
            Self::Up => "up",
            Self::Alias => "alias",
            Self::Unreadable => "unreadable",
            Self::NoRoot => "noRoot",
        }
    }
}

impl PathRefused {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dangling => "dangling",
            Self::Up => "up",
            Self::Alias => "alias",
        }
    }

    /// Extracts a path refusal.
    pub fn of(error: &io::Error) -> Option<Self> {
        error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<Self>())
            .copied()
    }
}

impl Display for PathRefused {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "the path is refused: {}", self.as_str())
    }
}

impl Error for PathRefused {}

impl From<PathRefused> for Unresolved {
    fn from(why: PathRefused) -> Self {
        match why {
            PathRefused::Dangling => Self::Dangling,
            PathRefused::Up => Self::Up,
            PathRefused::Alias => Self::Alias,
        }
    }
}

////////////////////////////////
//  Functions & Helpers

fn refused(why: PathRefused) -> io::Error {
    io::Error::other(why)
}

fn not_folder(held: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotADirectory,
        format!("{} is not a folder", held.display()),
    )
}

/// Trailing separators require directories.
fn ends_in_separator(whole: &Path) -> bool {
    whole
        .as_os_str()
        .as_encoded_bytes()
        .last()
        .is_some_and(|last| last.is_ascii() && is_separator(char::from(*last)))
}

/// Windows aliases trailing dots, spaces, and streams.
fn aliased(part: &OsStr) -> bool {
    let bytes = part.as_encoded_bytes();
    bytes.ends_with(b".") || bytes.ends_with(b" ") || bytes.contains(&b':')
}

fn colon_in(part: &OsStr) -> bool {
    part.as_encoded_bytes().contains(&b':')
}

/// Appends without replacing drive prefixes.
fn appended(base: &Path, tail: &OsStr) -> PathBuf {
    let mut whole = OsString::from(base.as_os_str());
    whole.push(MAIN_SEPARATOR_STR);
    whole.push(tail);
    PathBuf::from(whole)
}

/// Resolves lexically; performs no filesystem reads.
pub fn lexical_path(base: &Path, target: &Path) -> PathBuf {
    let whole = if target.has_root() {
        target.to_owned()
    } else {
        base.join(target)
    };
    let mut held = PathBuf::new();
    for part in whole.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                held.pop();
            }
            other => held.push(other),
        }
    }
    held
}

/// Real path, missing tail as written. Follows each link before `..`.
/// Dangling links, missing-tail `..` and Windows aliases fail.
pub fn resolved_path(target: &Path) -> io::Result<PathBuf> {
    if target.as_os_str().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "an empty path names nothing",
        ));
    }
    let whole = if target.has_root() {
        target.to_owned()
    } else {
        appended(&std::env::current_dir()?, target.as_os_str())
    };
    let mut root = PathBuf::new();
    let mut parts = Vec::new();
    for component in whole.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => root.push(component),
            Component::CurDir => {}
            Component::ParentDir => parts.push(Part::Up),
            Component::Normal(name) => parts.push(Part::Name(name)),
        }
    }
    let folder_only = ends_in_separator(&whole);
    let mut held = fs::canonicalize(&root)?;
    for (at, part) in parts.iter().enumerate() {
        let Part::Name(name) = part else {
            if !fs::metadata(&held)?.is_dir() {
                return Err(not_folder(&held));
            }
            held.pop();
            continue;
        };
        if WINDOWS && colon_in(name) {
            return Err(refused(PathRefused::Alias));
        }
        let next = held.join(name);
        match fs::canonicalize(&next) {
            Ok(found) => held = found,
            // Treat nonfolders as missing paths.
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                // Detect dangling links.
                if fs::symlink_metadata(&next).is_ok() {
                    return Err(refused(PathRefused::Dangling));
                }
                let mut rest = Vec::new();
                for each in &parts[at..] {
                    match each {
                        Part::Up => return Err(refused(PathRefused::Up)),
                        Part::Name(name) => rest.push(*name),
                    }
                }
                if WINDOWS && rest.iter().any(|name| aliased(name)) {
                    return Err(refused(PathRefused::Alias));
                }
                held.extend(rest);
                return Ok(held);
            }
            Err(error) => return Err(error),
        }
    }
    if folder_only && !fs::metadata(&held)?.is_dir() {
        return Err(not_folder(&held));
    }
    Ok(held)
}

/// Checks resolved path containment.
pub fn is_inside(child: &Path, parent: &Path) -> io::Result<bool> {
    let parent = resolved_path(parent)?;
    Ok(resolved_path(child)?.starts_with(parent))
}

/// Real root-relative path, `.` for the root. Leaving the root as written is `Outside` before any read.
pub fn resolve_in(root: &Path, raw: &str) -> ResolvedIn {
    let Ok(base) = fs::canonicalize(root) else {
        return Err(Unresolved::NoRoot);
    };
    let written = lexical_path(&base, Path::new(raw));
    if !written.starts_with(&base) {
        let as_given = std::env::current_dir().map(|cwd| lexical_path(&cwd, root));
        if !as_given.is_ok_and(|as_given| written.starts_with(as_given)) {
            return Err(Unresolved::Outside);
        }
    }
    let target = if Path::new(raw).has_root() {
        PathBuf::from(raw)
    } else {
        appended(&base, OsStr::new(raw))
    };
    let real = match resolved_path(&target) {
        Ok(real) => real,
        Err(error) => {
            return Err(PathRefused::of(&error).map_or(Unresolved::Unreadable, Unresolved::from));
        }
    };
    let Ok(relative) = real.strip_prefix(&base) else {
        return Err(Unresolved::Outside);
    };
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    Ok(if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    })
}
