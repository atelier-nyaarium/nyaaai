//! Changes to the stored lock, each from one lock to the next.

use nyaaai_contract::shapes::sources::{
    Author, AuthorMarketplace, AuthorOwner, HeldContent, Lock, LockRefusal, LockedSource, Place,
    SourceKind, Took, UpdatePolicy,
};
use nyaaai_contract::text::ascii_lower;

/// The next lock, or why there is none.
pub type Locked = Result<Lock, LockRefusal>;

/// `current`: the content in use came again. `applied`: it is in use now. `offered`: it waits for approval.
pub struct Taken {
    pub lock: Lock,
    pub took: Took,
}

/// What `addSource` takes: a source that holds nothing yet.
pub struct NewSource {
    pub id: String,
    pub what: SourceKind,
    pub name: String,
    pub place: Place,
    pub from: Option<String>,
}

pub fn empty_lock() -> Lock {
    Lock {
        sources: Vec::new(),
        trusted: Vec::new(),
    }
}

fn source_of<'a>(lock: &'a Lock, id: &str) -> Option<&'a LockedSource> {
    lock.sources.iter().find(|source| source.id == id)
}

fn same_place(left: &Place, right: &Place) -> bool {
    match (left, right) {
        (Place::Local(left), Place::Local(right)) => left.path == right.path,
        (Place::Github(left), Place::Github(right)) => {
            ascii_lower(&left.owner) == ascii_lower(&right.owner)
                && ascii_lower(&left.repo) == ascii_lower(&right.repo)
                && left.ref_ == right.ref_
                && left.sha == right.sha
                && left.path == right.path
        }
        _ => false,
    }
}

fn same_author(left: &Author, right: &Author) -> bool {
    match left {
        Author::Marketplace(left) => {
            matches!(right, Author::Marketplace(right) if left.id == right.id)
        }
        Author::Owner(left) => {
            matches!(right, Author::Owner(right) if ascii_lower(&left.owner) == ascii_lower(&right.owner))
        }
    }
}

fn changed(
    lock: &Lock,
    id: &str,
    change: impl FnOnce(&LockedSource) -> Result<LockedSource, LockRefusal>,
) -> Locked {
    let Some(held) = source_of(lock, id) else {
        return Err(LockRefusal::Missing);
    };
    let next = change(held)?;
    let mut out = lock.clone();
    out.sources = lock
        .sources
        .iter()
        .map(|source| {
            if source.id == id {
                next.clone()
            } else {
                source.clone()
            }
        })
        .collect();
    Ok(out)
}

/// A listed id, or the same place under the same kind, is refused. `from` names a marketplace source.
pub fn add_source(lock: &Lock, source: &NewSource) -> Locked {
    let taken = lock.sources.iter().any(|held| {
        held.id == source.id || (held.what == source.what && same_place(&held.place, &source.place))
    });
    if taken {
        return Err(LockRefusal::Exists);
    }
    if let Some(from) = &source.from
        && source_of(lock, from).map(|held| held.what) != Some(SourceKind::Marketplace)
    {
        return Err(LockRefusal::Missing);
    }
    let added = LockedSource {
        id: source.id.clone(),
        what: source.what,
        name: source.name.clone(),
        place: source.place.clone(),
        from: source.from.clone(),
        auto_update: None,
        held: Vec::new(),
        current: None,
    };
    let mut out = lock.clone();
    out.sources.push(added);
    Ok(out)
}

/// With what a marketplace listed, and the trust given to it.
pub fn remove_source(lock: &Lock, id: &str) -> Lock {
    let mut out = lock.clone();
    out.sources
        .retain(|source| source.id != id && source.from.as_deref() != Some(id));
    out.trusted
        .retain(|author| !matches!(author, Author::Marketplace(held) if held.id == id));
    out
}

/// The newest content. A hash held before moves there, still approved.
pub fn record_fetch(lock: &Lock, id: &str, content: &HeldContent) -> Locked {
    changed(lock, id, |source| {
        let seen = source
            .held
            .iter()
            .find(|held| held.hash == content.hash)
            .cloned();
        let mut rest: Vec<HeldContent> = source
            .held
            .iter()
            .filter(|held| held.hash != content.hash)
            .cloned()
            .collect();
        let merged = match seen {
            Some(mut held) => {
                if content.sha.is_some() {
                    held.sha = content.sha.clone();
                }
                held.fetched_ms = content.fetched_ms;
                held
            }
            None => HeldContent {
                hash: content.hash.clone(),
                sha: content.sha.clone(),
                fetched_ms: content.fetched_ms,
                approved: None,
            },
        };
        rest.push(merged);
        let mut next = source.clone();
        next.held = rest;
        Ok(next)
    })
}

/// Approves a held hash and puts it in use.
pub fn approve(lock: &Lock, id: &str, hash: &str) -> Locked {
    changed(lock, id, |source| {
        if !source.held.iter().any(|held| held.hash == hash) {
            return Err(LockRefusal::UnknownHash);
        }
        let mut next = source.clone();
        for held in &mut next.held {
            if held.hash == hash {
                held.approved = Some(());
            }
        }
        next.current = Some(hash.to_owned());
        Ok(next)
    })
}

/// Back, or forward, to a hash approved before.
pub fn roll_back(lock: &Lock, id: &str, hash: &str) -> Locked {
    changed(lock, id, |source| {
        match source.held.iter().find(|held| held.hash == hash) {
            Some(held) if held.approved.is_some() => {
                let mut next = source.clone();
                next.current = Some(hash.to_owned());
                Ok(next)
            }
            Some(_) => Err(LockRefusal::Unapproved),
            None => Err(LockRefusal::UnknownHash),
        }
    })
}

/// A local folder has no author, so no setting.
pub fn set_auto_update(lock: &Lock, id: &str, on: bool) -> Locked {
    changed(lock, id, |source| {
        if matches!(source.place, Place::Local(_)) {
            return Err(LockRefusal::NoAuthor);
        }
        let mut next = source.clone();
        next.auto_update = if on { Some(()) } else { None };
        Ok(next)
    })
}

/// A marketplace author names a marketplace source.
pub fn set_trust(lock: &Lock, author: &Author, on: bool) -> Locked {
    if matches!(author, Author::Marketplace(held) if source_of(lock, &held.id).map(|source| source.what) != Some(SourceKind::Marketplace))
    {
        return Err(LockRefusal::Missing);
    }
    let mut next = lock.clone();
    next.trusted.retain(|held| !same_author(held, author));
    if on {
        next.trusted.push(author.clone());
    }
    Ok(next)
}

/// Whose word a source is: the marketplace that lists it, and its repository's owner.
pub fn authors_of(source: &LockedSource) -> Vec<Author> {
    let listed = if source.what == SourceKind::Marketplace {
        Some(source.id.as_str())
    } else {
        source.from.as_deref()
    };
    let mut authors = Vec::new();
    if let Some(id) = listed {
        authors.push(Author::Marketplace(AuthorMarketplace { id: id.to_owned() }));
    }
    if let Place::Github(held) = &source.place {
        authors.push(Author::Owner(AuthorOwner {
            owner: held.owner.clone(),
        }));
    }
    authors
}

pub fn is_trusted(lock: &Lock, source: &LockedSource) -> bool {
    authors_of(source)
        .iter()
        .any(|author| lock.trusted.iter().any(|held| same_author(held, author)))
}

/// A local folder is its person's own. Trust implies auto update.
pub fn update_policy(lock: &Lock, id: &str) -> Option<UpdatePolicy> {
    let source = source_of(lock, id)?;
    if matches!(source.place, Place::Local(_)) {
        return Some(UpdatePolicy::Apply);
    }
    Some(
        if source.auto_update.is_some() || is_trusted(lock, source) {
            UpdatePolicy::Apply
        } else {
            UpdatePolicy::Offer
        },
    )
}

/// The newest content, when it is not the one in use.
pub fn pending_of(source: &LockedSource) -> Option<&HeldContent> {
    let newest = source.held.last()?;
    if source.current.as_deref() == Some(newest.hash.as_str()) {
        None
    } else {
        Some(newest)
    }
}

/// Records a later fetch and puts it in use where the policy applies it.
/// A hash approved before and not in use was rolled away from: it is offered, never applied.
/// A local folder's content always applies.
pub fn take_fetch(lock: &Lock, id: &str, content: &HeldContent) -> Result<Taken, LockRefusal> {
    let source = source_of(lock, id);
    let policy = update_policy(lock, id);
    let (Some(source), Some(policy)) = (source, policy) else {
        return Err(LockRefusal::Missing);
    };
    let recorded = record_fetch(lock, id, content)?;
    if source.current.as_deref() == Some(content.hash.as_str()) {
        return Ok(Taken {
            lock: recorded,
            took: Took::Current,
        });
    }
    let left = source
        .held
        .iter()
        .any(|held| held.hash == content.hash && held.approved.is_some());
    if policy == UpdatePolicy::Offer || (left && !matches!(source.place, Place::Local(_))) {
        return Ok(Taken {
            lock: recorded,
            took: Took::Offered,
        });
    }
    let applied = approve(&recorded, id, &content.hash)?;
    Ok(Taken {
        lock: applied,
        took: Took::Applied,
    })
}
