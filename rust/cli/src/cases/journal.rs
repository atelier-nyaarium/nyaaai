//! Journal cases: records of launched trees.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use nyaaai_contract::id::CountedIds;
use nyaaai_process::finders::{Found, Liveness, OwnerIdentity, SavedProcess, StaleFinder};
use nyaaai_process::jobs::JobJournal;
use nyaaai_process::journal::{JournalPorts, JournalStore, LivenessCheck, ProcessJournal};
use nyaaai_process::threads::lock;
use nyaaai_testkit::cases::{CASE_ID_PREFIX, CaseContext, Outcome};

use super::shapes::*;

/// One `find` answer the case drives.
struct FoundPlan {
    kill: Vec<u32>,
    keep: Vec<String>,
}

/// The consumer's store, in memory.
struct CaseStore {
    records: Mutex<Vec<SavedProcess>>,
    fails: bool,
    bound: Mutex<Option<SavedProcess>>,
}

impl JournalStore for CaseStore {
    fn read(&self) -> Result<Vec<SavedProcess>, String> {
        if self.fails {
            return Err("the store cannot be read".to_owned());
        }
        Ok(lock(&self.records).clone())
    }

    fn reserve(&self, record: &SavedProcess) -> Result<(), String> {
        lock(&self.records).push(record.clone());
        Ok(())
    }

    fn bind(&self, record: &SavedProcess) -> Result<(), String> {
        let mut records = lock(&self.records);
        match records.iter_mut().find(|held| held.marker == record.marker) {
            Some(held) => *held = record.clone(),
            None => records.push(record.clone()),
        }
        *lock(&self.bound) = Some(record.clone());
        Ok(())
    }

    fn retire(&self, records: &[SavedProcess]) -> Result<(), String> {
        let marks: Vec<String> = records.iter().map(|held| held.marker.clone()).collect();
        lock(&self.records).retain(|held| !marks.contains(&held.marker));
        Ok(())
    }
}

/// Finds from the plans, one a call.
struct CaseFinder {
    plans: Mutex<VecDeque<Option<FoundPlan>>>,
    stamps: BTreeMap<u32, String>,
    killed: Arc<Mutex<Vec<u32>>>,
}

impl StaleFinder for CaseFinder {
    fn find(&self, saved: &[SavedProcess]) -> Option<Found> {
        let plan = lock(&self.plans)
            .pop_front()
            .expect("a find plan is waiting");
        let plan = plan?;
        Some(Found {
            kill: plan.kill,
            keep: saved
                .iter()
                .filter(|held| plan.keep.contains(&held.marker))
                .cloned()
                .collect(),
        })
    }

    fn stamp(&self, pid: u32) -> Option<String> {
        self.stamps.get(&pid).cloned()
    }

    fn kill(&self, pid: u32) {
        lock(&self.killed).push(pid);
    }
}

fn owner_of(owner: &JournalOwner) -> OwnerIdentity {
    OwnerIdentity {
        owner_id: owner.owner_id.clone(),
        pid: owner.pid as u32,
        created: owner.created.clone(),
        generation: owner.generation,
    }
}

fn owner_out(owner: &OwnerIdentity) -> JournalOwner {
    JournalOwner {
        owner_id: owner.owner_id.clone(),
        pid: u64::from(owner.pid),
        created: owner.created.clone(),
        generation: owner.generation,
    }
}

fn record_of(record: &JournalRecord) -> SavedProcess {
    SavedProcess {
        marker: record.marker.clone(),
        pid: record.pid.map(|pid| pid as u32),
        created: record.created.clone(),
        owner: owner_of(&record.owner),
    }
}

fn record_out(record: &SavedProcess) -> JournalRecord {
    JournalRecord {
        marker: record.marker.clone(),
        pid: record.pid.map(u64::from),
        created: record.created.clone(),
        owner: owner_out(&record.owner),
    }
}

/// One `ProcessJournal` over fake ports, driven by steps.
pub fn run(input: JournalRunInput, _context: &CaseContext) -> Outcome<JournalRunResult> {
    let killed: Arc<Mutex<Vec<u32>>> = Arc::default();
    let store = Arc::new(CaseStore {
        records: Mutex::new(input.records.iter().map(record_of).collect()),
        fails: input.store_fails.is_some(),
        bound: Mutex::new(None),
    });
    let has_finder = input.finder.is_some();
    let (plans, stamps) = match input.finder {
        Some(finder) => {
            let plans: VecDeque<Option<FoundPlan>> = finder
                .finds
                .iter()
                .map(|found| match found {
                    JournalFound::None => None,
                    JournalFound::Object(held) => Some(FoundPlan {
                        kill: held.kill.iter().map(|pid| *pid as u32).collect(),
                        keep: held.keep.clone(),
                    }),
                })
                .collect();
            let stamps: BTreeMap<u32, String> = finder
                .stamps
                .iter()
                .filter_map(|(pid, stamp)| pid.parse::<u32>().ok().map(|pid| (pid, stamp.clone())))
                .collect();
            (plans, stamps)
        }
        None => (VecDeque::new(), BTreeMap::new()),
    };
    let finder = has_finder.then(|| {
        Arc::new(CaseFinder {
            plans: Mutex::new(plans),
            stamps,
            killed: Arc::clone(&killed),
        }) as Arc<dyn StaleFinder>
    });
    let liveness = input.liveness;
    let check: LivenessCheck = Box::new(move |owner| {
        match liveness.get(&format!("{}.{}", owner.owner_id, owner.generation)) {
            Some(JournalLiveness::Live) => Liveness::Live,
            Some(JournalLiveness::Dead) => Liveness::Dead,
            _ => Liveness::Unknown,
        }
    });
    let journal = ProcessJournal::new(JournalPorts {
        store: Arc::clone(&store) as Arc<dyn JournalStore>,
        owner: owner_of(&input.owner),
        ids: Arc::new(CountedIds::new(CASE_ID_PREFIX)),
        finder,
        liveness: Some(check),
    });
    let mut answers = Vec::new();
    let mut markers: Vec<String> = Vec::new();
    for step in input.steps {
        match step {
            JournalStep::Object1(_) => {
                let marker = journal.reserve()?;
                markers.push(marker.clone());
                answers.push(JournalOutcome::Object1(JournalOutcomeObject1 {
                    reserved: marker,
                }));
            }
            JournalStep::Object2(held) => {
                let marker = marker_at(&markers, held.bind).to_owned();
                journal.bind(&marker, held.pid as u32);
                let bound = lock(&store.bound)
                    .clone()
                    .ok_or_else(|| "the journal did not bind".to_owned())?;
                answers.push(JournalOutcome::Object2(JournalOutcomeObject2 {
                    bound: record_out(&bound),
                }));
            }
            JournalStep::Object3(held) => {
                let marker = marker_at(&markers, held.retire).to_owned();
                journal.retire(&marker);
                answers.push(JournalOutcome::Object3(JournalOutcomeObject3 {}));
            }
            JournalStep::Object4(_) => {
                answers.push(JournalOutcome::Object4(JournalOutcomeObject4 {
                    swept: journal.sweep() as u64,
                }));
            }
        }
    }
    Ok(JournalRunResult {
        steps: answers,
        killed: lock(&killed).iter().map(|pid| u64::from(*pid)).collect(),
        records: lock(&store.records).iter().map(record_out).collect(),
    })
}

fn marker_at(markers: &[String], at: u64) -> &str {
    markers
        .get(at.saturating_sub(1) as usize)
        .map(String::as_str)
        .expect("the step left a marker")
}
