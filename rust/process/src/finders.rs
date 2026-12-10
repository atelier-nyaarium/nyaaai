//! Processes a crashed host left behind.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use nyaaai_contract::text::is_space;

use crate::spawn::kill_process;

////////////////////////////////
//  Interfaces & Types

/// One host instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerIdentity {
    pub owner_id: String,
    pub pid: u32,
    /// Process creation stamp.
    pub created: String,
    pub generation: i64,
}

/// A process a journal records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedProcess {
    pub marker: String,
    /// Absent until bound.
    pub pid: Option<u32>,
    /// Process creation stamp.
    pub created: Option<String>,
    pub owner: OwnerIdentity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liveness {
    Live,
    Dead,
    Unknown,
}

/// What to kill, and records still running.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Found {
    pub kill: Vec<u32>,
    pub keep: Vec<SavedProcess>,
}

/// Finds recorded processes still running. Blocks.
pub trait StaleFinder: Send + Sync {
    /// None when no scan can run.
    fn find(&self, saved: &[SavedProcess]) -> Option<Found>;

    /// A new process's identity.
    fn stamp(&self, _pid: u32) -> Option<String> {
        None
    }

    fn kill(&self, pid: u32);
}

/// Linux: a process carries its record's marker in its environment under `name`.
pub struct MarkerFinder {
    pub name: String,
}

////////////////////////////////
//  Constants

/// Fields after the name in `/proc/<pid>/stat`, up to `starttime`.
const START_FIELD: usize = 19;

////////////////////////////////
//  Functions & Helpers

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Linux `ESRCH`.
const NO_SUCH_PROCESS: i32 = 3;

/// A read failure a scan passes over.
fn passed(error: &std::io::Error) -> bool {
    // Ended during the scan, or another user's: never one this user launched.
    matches!(
        error.kind(),
        ErrorKind::NotFound | ErrorKind::PermissionDenied
    ) || error.raw_os_error() == Some(NO_SUCH_PROCESS)
}

/// Every readable process environment; None when `/proc` cannot be scanned.
pub fn proc_environs() -> Option<Vec<(u32, String)>> {
    let mut live = Vec::new();
    for entry in fs::read_dir("/proc").ok()? {
        let name = entry.ok()?.file_name().to_string_lossy().into_owned();
        if !is_digits(&name) {
            continue;
        }
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        match fs::read(format!("/proc/{name}/environ")) {
            Ok(bytes) => live.push((pid, String::from_utf8_lossy(&bytes).into_owned())),
            Err(error) if passed(&error) => {}
            Err(_) => return None,
        }
    }
    Some(live)
}

////////////////////////////////
//  Classes

impl StaleFinder for MarkerFinder {
    fn find(&self, saved: &[SavedProcess]) -> Option<Found> {
        if saved.is_empty() {
            return Some(Found::default());
        }
        let wanted: BTreeSet<String> = saved
            .iter()
            .map(|each| format!("{}={}", self.name, each.marker))
            .collect();
        let mut found = Found::default();
        let mut seen = BTreeSet::new();
        for (pid, environ) in proc_environs()? {
            if let Some(entry) = environ.split('\0').find(|each| wanted.contains(*each)) {
                found.kill.push(pid);
                seen.insert(entry[self.name.len() + 1..].to_owned());
            }
        }
        found.keep = saved
            .iter()
            .filter(|each| seen.contains(&each.marker))
            .cloned()
            .collect();
        Some(found)
    }

    fn kill(&self, pid: u32) {
        kill_process(pid);
    }
}

////////////////////////////////
//  Functions

/// Stable process identity where the OS gives one: Linux only.
pub fn process_start_stamp(pid: u32) -> Option<String> {
    let bytes = fs::read(format!("/proc/{pid}/stat")).ok()?;
    let stat = String::from_utf8_lossy(&bytes);
    // The name may hold spaces, parentheses and any bytes.
    let close = stat.rfind(')')?;
    stat[close + 1..]
        .split(is_space)
        .filter(|field| !field.is_empty())
        .nth(START_FIELD)
        .map(str::to_owned)
}

pub fn owner_liveness(owner: &OwnerIdentity) -> Liveness {
    if let Some(stamp) = process_start_stamp(owner.pid) {
        return if stamp == owner.created {
            Liveness::Live
        } else {
            Liveness::Dead
        };
    }
    if cfg!(target_os = "linux") && !Path::new(&format!("/proc/{}", owner.pid)).exists() {
        return Liveness::Dead;
    }
    Liveness::Unknown
}

/// None off Linux.
pub fn platform_finder(marker_name: &str) -> Option<MarkerFinder> {
    cfg!(target_os = "linux").then(|| MarkerFinder {
        name: marker_name.to_owned(),
    })
}
