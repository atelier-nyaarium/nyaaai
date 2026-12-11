//! A fetch from either kind of place, and a later fetch of a source the lock holds.

use std::sync::Arc;

use nyaaai_contract::shapes::sources::{
    FetchRefused, HeldContent, Lock, Place, SourceKind, StoreCaps, Took,
};

use crate::sources::fetch::{Fetched, LocalPorts, fetch_local};
use crate::sources::github::{GitHubPorts, fetch_github};
use crate::sources::lock::take_fetch;
use crate::sources::store::refusal;

#[derive(Clone)]
pub struct SourcePorts {
    pub local: LocalPorts,
    pub github: GitHubPorts,
    pub now_ms: Arc<dyn Fn() -> u64 + Send + Sync>,
}

/// The next lock, what the fetch came to, and the hash fetched.
pub struct Checked {
    pub hash: String,
    pub lock: Lock,
    pub took: Took,
}

pub async fn fetch_source(
    ports: &SourcePorts,
    place: &Place,
    as_: Option<SourceKind>,
    caps: &StoreCaps,
    skills: Option<&[String]>,
) -> Fetched {
    match place {
        Place::Local(place) => fetch_local(&ports.local, place, as_, caps, skills).await,
        Place::Github(place) => {
            fetch_github(&ports.github, &ports.local.store, place, as_, caps, skills).await
        }
    }
}

/// Fetches a held source again as the kind it is, and takes what came by its update policy.
pub async fn check_update(
    ports: &SourcePorts,
    lock: &Lock,
    id: &str,
    caps: &StoreCaps,
) -> Result<Checked, FetchRefused> {
    let Some(source) = lock.sources.iter().find(|held| held.id == id) else {
        return Err(refusal(
            nyaaai_contract::shapes::sources::FetchRefusal::Missing,
            None,
        ));
    };
    let fetched = fetch_source(
        ports,
        &source.place,
        Some(source.what),
        caps,
        source.skills.as_deref(),
    )
    .await?;
    let content = HeldContent {
        hash: fetched.hash.clone(),
        sha: fetched.sha.clone(),
        fetched_ms: (ports.now_ms)(),
        approved: None,
    };
    match take_fetch(lock, id, &content) {
        Ok(taken) => Ok(Checked {
            hash: fetched.hash,
            lock: taken.lock,
            took: taken.took,
        }),
        Err(_) => Err(refusal(
            nyaaai_contract::shapes::sources::FetchRefusal::Missing,
            None,
        )),
    }
}
