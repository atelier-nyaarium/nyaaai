//! Held content: one folder per content hash, under a folder the host names.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use nyaaai_contract::order::sorted_texts;
use nyaaai_contract::sha256::sha256_hex;
use nyaaai_contract::shapes::sources::{FetchRefusal, FetchRefused, StoreCaps};
use nyaaai_contract::text::{has_control, utf8_bytes};
use nyaaai_process::folder::{EntryKind, Folder};

use crate::sources::parse::inner_path;

/// A file, or why the files end here.
pub enum Incoming {
    File(SourceFile),
    Refused(FetchRefused),
}

pub struct SourceFile {
    /// Under the source's root, `/` between parts.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// A held folder's hash and files.
pub struct HeldFiles {
    pub hash: String,
    pub files: Vec<String>,
}

/// A held folder, or why there is none.
pub type Held = Result<HeldFiles, FetchRefused>;

/// Sorted file paths. `more`: past the cap.
pub struct Listed {
    pub files: Vec<String>,
    pub more: bool,
}

/// A held folder's files and its tree hash as it is now.
pub struct HeldNow {
    pub files: Vec<String>,
    pub hash: String,
}

pub const STORE_CAPS: StoreCaps = StoreCaps {
    files: 2000,
    file_bytes: 2 * 1024 * 1024,
    total_bytes: 32 * 1024 * 1024,
};

/// Folders no source's content takes in, at any depth.
const LEFT_OUT: [&str; 2] = [".git", "node_modules"];

/// A cap as a size, never below zero and never past `usize`.
pub fn size_of(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// In a folder no source's content takes in.
pub fn left_out(path: &str) -> bool {
    path.split('/').any(|part| LEFT_OUT.contains(&part))
}

/// A path a source may hold: whole, inside its root, and not left out.
pub fn held_path(path: &str) -> bool {
    if path.is_empty() || has_control(path) || path.contains('\\') {
        return false;
    }
    let parts: Vec<&str> = path.split('/').collect();
    if inner_path(&parts).as_deref() != Some(path) {
        return false;
    }
    !left_out(path)
}

/// SHA-256 over a line per file, sorted: its path, a tab, its own SHA-256.
pub fn tree_hash(files: &BTreeMap<String, String>) -> String {
    let lines: Vec<String> = files
        .iter()
        .map(|(path, hash)| format!("{path}\t{hash}\n"))
        .collect();
    let sorted = sorted_texts(&lines);
    sha256_hex(&utf8_bytes(&sorted.join("")))
}

/// Every file under a folder, by level. Links and left-out folders are passed over.
pub fn list_tree(folder: &dyn Folder, under: &str, max: usize) -> Option<Listed> {
    let mut files = Vec::new();
    let mut level = vec![under.to_owned()];
    let mut seen = 0usize;
    while !level.is_empty() {
        let mut next = Vec::new();
        for at in level {
            let listed = folder.list(&at, max.saturating_sub(seen)).ok()?;
            if listed.more {
                return Some(Listed {
                    files: sorted_texts(&files),
                    more: true,
                });
            }
            seen += listed.entries.len();
            for entry in listed.entries {
                let inner = if at == "." {
                    entry.name.clone()
                } else {
                    format!("{at}/{}", entry.name)
                };
                match entry.kind {
                    EntryKind::File => files.push(inner),
                    EntryKind::Folder if !LEFT_OUT.contains(&entry.name.as_str()) => {
                        next.push(inner)
                    }
                    _ => {}
                }
            }
        }
        level = next;
    }
    Some(Listed {
        files: sorted_texts(&files),
        more: false,
    })
}

pub fn refusal(why: FetchRefusal, file: Option<&str>) -> FetchRefused {
    FetchRefused {
        why,
        file: file.map(str::to_owned),
    }
}

/// A folder being written under `temp`.
pub struct Holding {
    store: Arc<dyn Folder>,
    temp: String,
    caps: StoreCaps,
    hashes: BTreeMap<String, String>,
    total: u64,
    live: bool,
}

impl Holding {
    pub fn begin(
        store: Arc<dyn Folder>,
        temp: &str,
        caps: &StoreCaps,
    ) -> Result<Self, FetchRefused> {
        if !store.make_folder(temp).is_ok() {
            return Err(refusal(FetchRefusal::Failed, None));
        }
        Ok(Self {
            store,
            temp: temp.to_owned(),
            caps: caps.clone(),
            hashes: BTreeMap::new(),
            total: 0,
            live: true,
        })
    }

    pub fn take(&mut self, path: &str, bytes: &[u8]) -> Result<(), FetchRefused> {
        if !held_path(path) || self.hashes.contains_key(path) {
            return Err(self.fail(refusal(FetchRefusal::BadPath, Some(path))));
        }
        if u64::try_from(self.hashes.len()).unwrap_or(u64::MAX) == self.caps.files {
            return Err(self.fail(refusal(FetchRefusal::TooManyFiles, None)));
        }
        let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.total += length;
        if length > self.caps.file_bytes || self.total > self.caps.total_bytes {
            return Err(self.fail(refusal(FetchRefusal::TooLarge, Some(path))));
        }
        if self
            .store
            .create(&format!("{}/{}", self.temp, path), bytes)
            .is_err()
        {
            return Err(self.fail(refusal(FetchRefusal::Failed, Some(path))));
        }
        self.hashes.insert(path.to_owned(), sha256_hex(bytes));
        Ok(())
    }

    pub fn refuse(mut self, refusal: FetchRefused) -> FetchRefused {
        self.fail(refusal)
    }

    pub fn finish(mut self) -> Held {
        if self.hashes.is_empty() {
            return Err(self.fail(refusal(FetchRefusal::Empty, None)));
        }
        let hash = tree_hash(&self.hashes);
        let files = sorted_texts(&self.hashes.keys().cloned().collect::<Vec<_>>());
        let moved = self.store.rename(&self.temp, &hash);
        if moved.is_ok() {
            self.live = false;
            return Ok(HeldFiles { hash, files });
        }
        let _ = self.store.remove_tree(&self.temp);
        self.live = false;
        match moved {
            Err(nyaaai_process::folder::FolderFault::Exists) => Ok(HeldFiles { hash, files }),
            _ => Err(refusal(FetchRefusal::Failed, None)),
        }
    }

    fn fail(&mut self, refusal: FetchRefused) -> FetchRefused {
        let _ = self.store.remove_tree(&self.temp);
        self.live = false;
        refusal
    }
}

impl Drop for Holding {
    fn drop(&mut self) {
        if self.live {
            let _ = self.store.remove_tree(&self.temp);
        }
    }
}

/// Writes files under `temp`, a name no hash is, then names the folder by their tree hash.
/// A hash held before keeps its folder. Nothing is left under `temp`.
pub fn hold(
    store: Arc<dyn Folder>,
    temp: &str,
    files: impl IntoIterator<Item = Incoming>,
    caps: &StoreCaps,
) -> Held {
    let mut holding = Holding::begin(store, temp, caps)?;
    for item in files {
        match item {
            Incoming::Refused(refused) => return Err(holding.refuse(refused)),
            Incoming::File(file) => holding.take(&file.path, &file.bytes)?,
        }
    }
    holding.finish()
}

/// A held folder's files and its tree hash as it is now. Undefined: not held, or not readable within the caps.
pub fn held_now(store: &dyn Folder, hash: &str, caps: &StoreCaps) -> Option<HeldNow> {
    let listed = list_tree(store, hash, size_of(caps.files))?;
    if listed.more {
        return None;
    }
    let mut hashes = BTreeMap::new();
    let mut total = 0u64;
    for at in listed.files {
        let bytes = store.read(&at, size_of(caps.file_bytes)).ok()?;
        total += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if total > caps.total_bytes {
            return None;
        }
        hashes.insert(at[hash.len() + 1..].to_owned(), sha256_hex(&bytes));
    }
    let files = sorted_texts(&hashes.keys().cloned().collect::<Vec<_>>());
    Some(HeldNow {
        files,
        hash: tree_hash(&hashes),
    })
}

/// Removes every folder of the store that `kept` does not name.
pub fn sweep_store(store: &dyn Folder, kept: &BTreeSet<String>, max: usize) {
    let Ok(listed) = store.list(".", max) else {
        return;
    };
    for entry in listed.entries {
        if entry.kind == EntryKind::Folder && !kept.contains(&entry.name) {
            let _ = store.remove_tree(&entry.name);
        }
    }
}
