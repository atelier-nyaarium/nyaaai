//! Records of launched trees, so a later host can end them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use nyaaai_contract::id::Ids;

use crate::finders::{Liveness, OwnerIdentity, SavedProcess, StaleFinder, owner_liveness};
use crate::jobs::JobJournal;
use crate::threads::lock;

////////////////////////////////
//  Interfaces & Types

/// The consumer's store, shared by every host instance. Blocks.
pub trait JournalStore: Send + Sync {
    /// An error when unreadable.
    fn read(&self) -> Result<Vec<SavedProcess>, String>;
    /// Before the launch.
    fn reserve(&self, record: &SavedProcess) -> Result<(), String>;
    /// Replaces the reserved record.
    fn bind(&self, record: &SavedProcess) -> Result<(), String>;
    fn retire(&self, records: &[SavedProcess]) -> Result<(), String>;
}

pub type LivenessCheck = Box<dyn Fn(&OwnerIdentity) -> Liveness + Send + Sync>;

pub struct JournalPorts {
    pub store: Arc<dyn JournalStore>,
    pub owner: OwnerIdentity,
    pub ids: Arc<dyn Ids + Send + Sync>,
    /// None where no finder runs: nothing is verified.
    pub finder: Option<Arc<dyn StaleFinder>>,
    /// Defaults to `owner_liveness`.
    pub liveness: Option<LivenessCheck>,
}

/// A record is retired only once its tree is seen gone.
pub struct ProcessJournal {
    ports: JournalPorts,
    records: Mutex<BTreeMap<String, SavedProcess>>,
}

struct Ended {
    gone: Vec<SavedProcess>,
    killed: usize,
}

////////////////////////////////
//  Classes

impl ProcessJournal {
    pub fn new(ports: JournalPorts) -> Self {
        Self {
            ports,
            records: Mutex::new(BTreeMap::new()),
        }
    }

    /// Ends what dead owners left running. Answers the processes killed.
    pub fn sweep(&self) -> usize {
        let Ok(saved) = self.ports.store.read() else {
            return 0;
        };
        let mut verdicts: BTreeMap<String, Liveness> = BTreeMap::new();
        let mut stale = Vec::new();
        for record in saved {
            if record.owner.owner_id == self.ports.owner.owner_id {
                continue;
            }
            let key = format!("{}.{}", record.owner.owner_id, record.owner.generation);
            let verdict = *verdicts
                .entry(key)
                .or_insert_with(|| match &self.ports.liveness {
                    Some(check) => check(&record.owner),
                    None => owner_liveness(&record.owner),
                });
            if verdict == Liveness::Dead {
                stale.push(record);
            }
        }
        let ended = self.ended(&stale);
        if !ended.gone.is_empty() {
            let _ = self.ports.store.retire(&ended.gone);
        }
        ended.killed
    }

    /// Kills what the finder sees, then looks again. A record still seen stays.
    fn ended(&self, records: &[SavedProcess]) -> Ended {
        let Some(finder) = &self.ports.finder else {
            return Ended {
                gone: records.to_vec(),
                killed: 0,
            };
        };
        if records.is_empty() {
            return Ended {
                gone: Vec::new(),
                killed: 0,
            };
        }
        let Some(found) = finder.find(records) else {
            return Ended {
                gone: Vec::new(),
                killed: 0,
            };
        };
        for pid in &found.kill {
            finder.kill(*pid);
        }
        let killed = found.kill.len();
        // Nothing killed: the first look stands.
        let left = if killed == 0 {
            found
        } else {
            let Some(left) = finder.find(records) else {
                return Ended {
                    gone: Vec::new(),
                    killed,
                };
            };
            left
        };
        let running: BTreeSet<&str> = left.keep.iter().map(|each| each.marker.as_str()).collect();
        Ended {
            gone: records
                .iter()
                .filter(|each| !running.contains(each.marker.as_str()))
                .cloned()
                .collect(),
            killed,
        }
    }

    fn record(&self, marker: &str) -> SavedProcess {
        lock(&self.records)
            .get(marker)
            .cloned()
            .unwrap_or_else(|| SavedProcess {
                marker: marker.to_owned(),
                pid: None,
                created: None,
                owner: self.ports.owner.clone(),
            })
    }
}

impl JobJournal for ProcessJournal {
    fn reserve(&self) -> Result<String, String> {
        let owner = &self.ports.owner;
        let marker = format!(
            "{}.{}.{}",
            owner.owner_id,
            owner.generation,
            self.ports.ids.new_id()
        );
        let record = SavedProcess {
            marker: marker.clone(),
            pid: None,
            created: None,
            owner: owner.clone(),
        };
        self.ports.store.reserve(&record)?;
        lock(&self.records).insert(marker.clone(), record);
        Ok(marker)
    }

    fn bind(&self, marker: &str, pid: u32) {
        let created = self
            .ports
            .finder
            .as_ref()
            .and_then(|finder| finder.stamp(pid));
        let record = SavedProcess {
            pid: Some(pid),
            created,
            ..self.record(marker)
        };
        lock(&self.records).insert(marker.to_owned(), record.clone());
        let _ = self.ports.store.bind(&record);
    }

    /// Kills what is left of the tree first; a record still running stays.
    fn retire(&self, marker: &str) {
        let record = self.record(marker);
        lock(&self.records).remove(marker);
        let ended = self.ended(&[record]);
        if !ended.gone.is_empty() {
            let _ = self.ports.store.retire(&ended.gone);
        }
    }
}
