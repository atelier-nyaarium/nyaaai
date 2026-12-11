//! What a host does with its sources: the lock's file and the store, changed one call at a time.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::Ids;
use nyaaai_contract::shapes::sources::{
    Author, HeldContent, HeldRefused, HeldRefusedFetch, HeldRefusedListed, HeldRefusedLock,
    HeldRefusedPaste, HeldRefusedReview, ListedPlugin, ListedRefusal, Lock, LockRefusal,
    LockedSource, Pasted, Place, Review, SourceChanged, SourceKind, SourceReviewed, SourceRow,
    SourcesListed, StoreCaps,
};
use nyaaai_process::locks::PathLocks;

use super::lock::{
    NewSource, add_source, approve, is_trusted, pending_of, policy_of, remove_source, roll_back,
    set_auto_update, set_trust, take_fetch,
};
use super::lock_file::{LockRead, read_lock_file, write_lock_file};
use super::parse::parse_source;
use super::review::review;
use super::store::{STORE_CAPS, sweep_store};
use super::update::{SourcePorts, check_update, fetch_source};

//////////////////////////////
//  Interfaces & Types

#[derive(Clone)]
pub struct HeldPorts {
    pub source: SourcePorts,
    /// The lock's file. Its folder is there.
    pub lock_file: PathBuf,
    pub ids: Arc<dyn Ids + Send + Sync>,
    pub caps: Option<StoreCaps>,
}

/// What a change came to, and the lock to store when it made one.
struct Change<T> {
    lock: Option<Lock>,
    answer: Result<T, HeldRefused>,
}

/// Where a new source's files are. A listed plugin has the marketplace source that lists it, and its name there.
struct Placed {
    place: Place,
    from: Option<String>,
    name: Option<String>,
    skills: Option<Vec<String>>,
}

//////////////////////////////
//  Constants

/// The most folders of a store a sweep looks at.
const SWEEP_FOLDERS: usize = 10_000;

static LOCKS: LazyLock<PathLocks> = LazyLock::new(PathLocks::new);

//////////////////////////////
//  Functions & Helpers

fn at_lock(why: LockRefusal) -> HeldRefused {
    HeldRefused::Lock(HeldRefusedLock { why })
}

fn caps_of(ports: &HeldPorts) -> StoreCaps {
    ports.caps.clone().unwrap_or(STORE_CAPS)
}

fn row_of(lock: &Lock, source: &LockedSource) -> SourceRow {
    SourceRow {
        id: source.id.clone(),
        what: source.what,
        name: source.name.clone(),
        place: source.place.clone(),
        from: source.from.clone(),
        current: source.current.clone(),
        pending: pending_of(source).map(|held| held.hash.clone()),
        trusted: is_trusted(lock, source),
        policy: policy_of(lock, source),
    }
}

fn listed(lock: &Lock) -> SourcesListed {
    SourcesListed {
        sources: lock
            .sources
            .iter()
            .map(|source| row_of(lock, source))
            .collect(),
        trusted: lock.trusted.clone(),
    }
}

fn refused_change<T>(answer: HeldRefused) -> Change<T> {
    Change {
        lock: None,
        answer: Err(answer),
    }
}

/// A place's last part, for a source whose files name it nowhere.
fn last_part(place: &Place) -> String {
    let text = match place {
        Place::Local(held) => held.path.replace('\\', "/"),
        Place::Github(held) => format!("{}/{}", held.repo, held.path.as_deref().unwrap_or("")),
    };
    text.split('/')
        .rfind(|part| !part.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| match place {
            Place::Local(_) => "local".to_owned(),
            Place::Github(_) => "github".to_owned(),
        })
}

/// One source of the next lock, or why there is none.
fn changed_source(next: Result<Lock, LockRefusal>, id: &str) -> Change<SourceChanged> {
    let lock = match next {
        Ok(lock) => lock,
        Err(why) => return refused_change(at_lock(why)),
    };
    let Some(source) = lock.sources.iter().find(|held| held.id == id) else {
        return refused_change(at_lock(LockRefusal::Missing));
    };
    let answer = SourceChanged {
        source: row_of(&lock, source),
        took: None,
    };
    Change {
        lock: Some(lock),
        answer: Ok(answer),
    }
}

/// Runs a change with no other on the same lock: reads it, stores the next one, then removes what no source holds.
/// A fetch that ends refused leaves nothing in the store.
async fn alone<T, W>(ports: &HeldPorts, change: W) -> Result<T, HeldRefused>
where
    T: Send + 'static,
    W: FnOnce(Lock) -> BoxFuture<'static, Change<T>> + Send + 'static,
{
    let lock_file = ports.lock_file.clone();
    let store = Arc::clone(&ports.source.local.store.store);
    let at = lock_file.clone();
    LOCKS
        .hold(std::slice::from_ref(&lock_file), move || async move {
            let lock = match read_lock_file(&at) {
                Ok(LockRead::Lock(lock)) => lock,
                _ => return Err(at_lock(LockRefusal::Invalid)),
            };
            let made = change(lock.clone()).await;
            if let Some(next) = &made.lock
                && write_lock_file(&at, next).is_err()
            {
                return Err(at_lock(LockRefusal::Invalid));
            }
            let kept: BTreeSet<String> = made
                .lock
                .as_ref()
                .unwrap_or(&lock)
                .sources
                .iter()
                .flat_map(|source| source.held.iter().map(|held| held.hash.clone()))
                .collect();
            sweep_store(&*store, &kept, SWEEP_FOLDERS);
            made.answer
        })
        .await
}

fn name_in(read: &Review) -> Option<String> {
    read.marketplace
        .as_ref()
        .map(|held| held.name.clone())
        .or_else(|| read.plugin.as_ref().map(|held| held.name.clone()))
        .or_else(|| {
            (read.what == SourceKind::Skill)
                .then(|| read.skills.first().map(|held| held.name.clone()))
                .flatten()
        })
}

/// Where a marketplace in use lists a plugin.
async fn listed_place(
    ports: &SourcePorts,
    lock: &Lock,
    wanted: &ListedPlugin,
    caps: &StoreCaps,
) -> Result<Placed, HeldRefused> {
    let market = lock
        .sources
        .iter()
        .find(|source| source.what == SourceKind::Marketplace && source.name == wanted.marketplace);
    let Some(market) = market else {
        return Err(HeldRefused::Listed(HeldRefusedListed {
            why: ListedRefusal::NoMarketplace,
        }));
    };
    let Some(current) = market.current.clone() else {
        return Err(HeldRefused::Listed(HeldRefusedListed {
            why: ListedRefusal::NotApproved,
        }));
    };
    let read = review(
        &*ports.local.store.store,
        &current,
        SourceKind::Marketplace,
        &market.place,
        &market.name,
        caps,
    )
    .await;
    let read = match read {
        Ok(read) => read,
        Err(why) => {
            return Err(HeldRefused::Review(HeldRefusedReview { why }));
        }
    };
    let plugin = read
        .marketplace
        .as_ref()
        .and_then(|held| held.plugins.iter().find(|held| held.name == wanted.plugin));
    let Some(plugin) = plugin else {
        return Err(HeldRefused::Listed(HeldRefusedListed {
            why: ListedRefusal::NotListed,
        }));
    };
    let Some(place) = plugin.place.clone() else {
        return Err(HeldRefused::Listed(HeldRefusedListed {
            why: ListedRefusal::NoPlace,
        }));
    };
    Ok(Placed {
        place,
        from: Some(market.id.clone()),
        name: Some(plugin.name.clone()),
        skills: plugin.skills.clone(),
    })
}

async fn add_change(
    ports: SourcePorts,
    caps: StoreCaps,
    ids: Arc<dyn Ids + Send + Sync>,
    lock: Lock,
    text: String,
    as_: Option<SourceKind>,
) -> Change<SourceReviewed> {
    let placed = match parse_source(&text) {
        Pasted::Refused(held) => {
            return refused_change(HeldRefused::Paste(HeldRefusedPaste { why: held.reason }));
        }
        Pasted::Place(held) => Placed {
            place: held.place,
            from: None,
            name: None,
            skills: None,
        },
        Pasted::Listed(held) => match listed_place(&ports, &lock, &held.listed, &caps).await {
            Ok(placed) => placed,
            Err(answer) => return refused_change(answer),
        },
    };
    let at = &placed.place;
    let fetched = fetch_source(
        &ports,
        at,
        if placed.from.is_none() {
            as_
        } else {
            Some(SourceKind::Plugin)
        },
        &caps,
        placed.skills.as_deref(),
    )
    .await;
    let fetched = match fetched {
        Ok(fetched) => fetched,
        Err(failed) => {
            return refused_change(HeldRefused::Fetch(HeldRefusedFetch {
                why: failed.why,
                file: failed.file,
            }));
        }
    };
    let read = review(
        &*ports.local.store.store,
        &fetched.hash,
        fetched.what,
        at,
        &last_part(at),
        &caps,
    )
    .await;
    let read = match read {
        Ok(read) => read,
        Err(why) => {
            return refused_change(HeldRefused::Review(HeldRefusedReview { why }));
        }
    };
    let id = ids.new_id();
    let name = placed
        .name
        .clone()
        .or_else(|| name_in(&read))
        .unwrap_or_else(|| last_part(at));
    let source = NewSource {
        id: id.clone(),
        what: fetched.what,
        name,
        place: placed.place.clone(),
        from: placed.from.clone(),
        skills: placed.skills.clone(),
    };
    let added = match add_source(&lock, &source) {
        Ok(added) => added,
        Err(why) => return refused_change(at_lock(why)),
    };
    let content = HeldContent {
        hash: fetched.hash,
        sha: fetched.sha,
        fetched_ms: (ports.now_ms)(),
        approved: None,
    };
    let taken = match take_fetch(&added, &id, &content) {
        Ok(taken) => taken,
        Err(why) => return refused_change(at_lock(why)),
    };
    let Some(source) = taken.lock.sources.iter().find(|held| held.id == id) else {
        return refused_change(at_lock(LockRefusal::Missing));
    };
    let answer = SourceReviewed {
        source: row_of(&taken.lock, source),
        review: read,
        took: Some(taken.took),
    };
    Change {
        lock: Some(taken.lock),
        answer: Ok(answer),
    }
}

/// Adds what a pasted string names: fetches it, names it by its own files, and takes it as a later fetch is taken.
/// So a local folder's content, or a trusted author's, is in use at once; any other waits for `approveHeld`.
/// `as`: the kind a place must be. A `plugin@marketplace` name is placed by that marketplace's listing in use.
pub async fn add_pasted(
    ports: &HeldPorts,
    text: String,
    as_: Option<SourceKind>,
) -> Result<SourceReviewed, HeldRefused> {
    let held = ports.clone();
    let caps = caps_of(ports);
    alone(ports, move |lock| {
        Box::pin(add_change(
            held.source,
            caps,
            Arc::clone(&held.ids),
            lock,
            text,
            as_,
        ))
    })
    .await
}

/// A held source's content as its approver reads it: the named hash, else the one that waits, else the one in use.
pub async fn review_held(
    ports: &HeldPorts,
    id: String,
    hash: Option<String>,
) -> Result<SourceReviewed, HeldRefused> {
    let held = ports.clone();
    let lock = match read_lock_file(&held.lock_file) {
        Ok(LockRead::Lock(lock)) => lock,
        _ => return Err(at_lock(LockRefusal::Invalid)),
    };
    let Some(source) = lock.sources.iter().find(|source| source.id == id) else {
        return Err(at_lock(LockRefusal::Missing));
    };
    let wanted = hash
        .or_else(|| pending_of(source).map(|held| held.hash.clone()))
        .or_else(|| source.current.clone());
    let Some(wanted) = wanted else {
        return Err(at_lock(LockRefusal::UnknownHash));
    };
    if !source.held.iter().any(|content| content.hash == wanted) {
        return Err(at_lock(LockRefusal::UnknownHash));
    }
    let caps = caps_of(&held);
    let read = review(
        &*held.source.local.store.store,
        &wanted,
        source.what,
        &source.place,
        &source.name,
        &caps,
    )
    .await;
    let read = match read {
        Ok(read) => read,
        Err(why) => {
            return Err(HeldRefused::Review(HeldRefusedReview { why }));
        }
    };
    Ok(SourceReviewed {
        source: row_of(&lock, source),
        review: read,
        took: None,
    })
}

/// Puts a held hash in use.
pub async fn approve_held(
    ports: &HeldPorts,
    id: String,
    hash: String,
) -> Result<SourceChanged, HeldRefused> {
    alone(ports, move |lock| {
        Box::pin(async move { changed_source(approve(&lock, &id, &hash), &id) })
    })
    .await
}

/// Back, or forward, to a hash approved before.
pub async fn roll_back_held(
    ports: &HeldPorts,
    id: String,
    hash: String,
) -> Result<SourceChanged, HeldRefused> {
    alone(ports, move |lock| {
        Box::pin(async move { changed_source(roll_back(&lock, &id, &hash), &id) })
    })
    .await
}

pub async fn auto_update_held(
    ports: &HeldPorts,
    id: String,
    on: bool,
) -> Result<SourceChanged, HeldRefused> {
    alone(ports, move |lock| {
        Box::pin(async move { changed_source(set_auto_update(&lock, &id, on), &id) })
    })
    .await
}

/// Fetches a held source again and takes what came by its update policy.
pub async fn update_held(ports: &HeldPorts, id: String) -> Result<SourceChanged, HeldRefused> {
    let held = ports.clone();
    let caps = caps_of(ports);
    alone(ports, move |lock| {
        Box::pin(async move {
            if !lock.sources.iter().any(|source| source.id == id) {
                return refused_change(at_lock(LockRefusal::Missing));
            }
            match check_update(&held.source, &lock, &id, &caps).await {
                Err(failed) => refused_change(HeldRefused::Fetch(HeldRefusedFetch {
                    why: failed.why,
                    file: failed.file,
                })),
                Ok(checked) => match changed_source(Ok(checked.lock), &id) {
                    Change {
                        lock,
                        answer: Ok(mut changed),
                    } => {
                        changed.took = Some(checked.took);
                        Change {
                            lock,
                            answer: Ok(changed),
                        }
                    }
                    other => other,
                },
            }
        })
    })
    .await
}

/// Trusts an author, or stops. Every source of theirs then applies what it fetches.
pub async fn trust_held(
    ports: &HeldPorts,
    author: Author,
    on: bool,
) -> Result<SourcesListed, HeldRefused> {
    alone(ports, move |lock| {
        Box::pin(async move {
            match set_trust(&lock, &author, on) {
                Ok(next) => {
                    let answer = listed(&next);
                    Change {
                        lock: Some(next),
                        answer: Ok(answer),
                    }
                }
                Err(why) => refused_change(at_lock(why)),
            }
        })
    })
    .await
}

/// Removes a source, with what a marketplace listed and the trust given to it. Its content leaves the store.
pub async fn remove_held(ports: &HeldPorts, id: String) -> Result<SourcesListed, HeldRefused> {
    alone(ports, move |lock| {
        Box::pin(async move {
            if !lock.sources.iter().any(|source| source.id == id) {
                return refused_change(at_lock(LockRefusal::Missing));
            }
            let next = remove_source(&lock, &id);
            let answer = listed(&next);
            Change {
                lock: Some(next),
                answer: Ok(answer),
            }
        })
    })
    .await
}

pub async fn list_held(lock_file: &Path) -> Result<SourcesListed, HeldRefused> {
    match read_lock_file(lock_file) {
        Ok(LockRead::Lock(lock)) => Ok(listed(&lock)),
        _ => Err(at_lock(LockRefusal::Invalid)),
    }
}
