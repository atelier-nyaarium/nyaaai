//! Sources cases: pasted strings, source files and the lock.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nyaaai_agentic::sources::fetch::{LocalPorts, OpenFolder, StorePorts};
use nyaaai_agentic::sources::front_matter::front_matter as read_front_matter;
use nyaaai_agentic::sources::github::GitHubPorts;
use nyaaai_agentic::sources::lock::{
    Locked, NewSource, add_source, approve, empty_lock, is_trusted, pending_of, record_fetch,
    remove_source, roll_back, set_auto_update, set_trust, take_fetch, update_policy,
};
use nyaaai_agentic::sources::parse::{
    holds_kind, kind_of, parse_source, read_marketplace, read_plugin, read_skill, skill_folders,
};
use nyaaai_agentic::sources::review::{review as review_held, skill_commands};
use nyaaai_agentic::sources::store::{
    Incoming, STORE_CAPS, SourceFile, held_path as may_hold, hold as hold_files, sweep_store,
    tree_hash as hash_tree,
};
use nyaaai_agentic::sources::update::{SourcePorts, check_update, fetch_source};
use nyaaai_contract::base64::base64_decode;
use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::headers::header_of;
use nyaaai_contract::shapes::sources::{HeldContent, SourceKind, StoreCaps};
use nyaaai_contract::shapes::step::HeaderList;
use nyaaai_contract::text::utf8_bytes;
use nyaaai_process::folder::{Folder, disk_folder};
use nyaaai_testkit::cases::{CaseContext, Outcome, block_on, failed};
use nyaaai_testkit::scheduler::{FakeScheduler, TimerWheel};
use nyaaai_testkit::scripted_fetch::{ScriptedChunk, ScriptedEnd, ScriptedExchange, ScriptedFetch};
use nyaaai_testkit::tree::{dumped, plant};

use super::shapes::*;

const STORE: &str = "store";

const SOURCE: &str = "source";

const TEMP: &str = ".incoming";

fn take(
    next: Locked,
    lock: &mut nyaaai_contract::shapes::sources::Lock,
    answers: &mut Vec<String>,
) {
    match next {
        Ok(next) => {
            *lock = next;
            answers.push("ok".to_owned());
        }
        Err(reason) => answers.push(reason.as_str().to_owned()),
    }
}

fn bytes_of(text: Option<&str>, base64: Option<&str>) -> Outcome<Vec<u8>> {
    if let Some(text) = text {
        return Ok(utf8_bytes(text));
    }
    match base64 {
        None => Ok(Vec::new()),
        Some(text) => base64_decode(text).ok_or_else(|| "not base64".to_owned()),
    }
}

fn store_of(
    root: &Path,
    tree: Option<&[nyaaai_testkit::tree_shapes::TreeEntry]>,
) -> Outcome<Arc<dyn Folder>> {
    let at = root.join(STORE);
    fs::create_dir_all(&at).map_err(failed)?;
    if let Some(tree) = tree {
        plant(&at, tree).map_err(failed)?;
    }
    let folder = disk_folder(&at).map_err(failed)?;
    Ok(Arc::new(folder))
}

fn exchange(
    status: i64,
    headers: Option<&HeaderList>,
    text: Option<&str>,
    base64: Option<&str>,
    end: Option<&str>,
) -> Outcome<ScriptedExchange> {
    let bytes = bytes_of(text, base64)?;
    let end = match end {
        None | Some("closed") => ScriptedEnd::Closed,
        Some("dropped") => ScriptedEnd::Dropped,
        Some("refused") => ScriptedEnd::Refused,
        Some(_) => return Err("not an end".to_owned()),
    };
    Ok(ScriptedExchange {
        status: status as u16,
        headers: headers.cloned().unwrap_or_default(),
        chunks: vec![ScriptedChunk { bytes, delay_ms: 0 }],
        head_ms: 0,
        end,
        error: None,
    })
}

fn fetch_exchanges(input: &[SourcesFetchInputNetItem]) -> Outcome<Vec<ScriptedExchange>> {
    input
        .iter()
        .map(|held| {
            exchange(
                held.status,
                held.headers.as_ref(),
                held.text.as_deref(),
                held.base64.as_deref(),
                held.end.map(|end| end.as_str()),
            )
        })
        .collect()
}

fn update_exchanges(input: &[SourcesUpdateInputNetItem]) -> Outcome<Vec<ScriptedExchange>> {
    input
        .iter()
        .map(|held| {
            exchange(
                held.status,
                held.headers.as_ref(),
                held.text.as_deref(),
                held.base64.as_deref(),
                held.end.map(|end| end.as_str()),
            )
        })
        .collect()
}

fn asked(played: &ScriptedFetch) -> Vec<SourcesFetchResultAskedItem> {
    played
        .requests()
        .iter()
        .map(|request| SourcesFetchResultAskedItem {
            url: request.url.clone(),
            accept: header_of(&request.headers, "accept")
                .unwrap_or("")
                .to_owned(),
            token: header_of(&request.headers, "authorization").is_some(),
        })
        .collect()
}

fn asked_update(played: &ScriptedFetch) -> Vec<SourcesUpdateResultAskedItem> {
    played
        .requests()
        .iter()
        .map(|request| SourcesUpdateResultAskedItem {
            url: request.url.clone(),
            accept: header_of(&request.headers, "accept")
                .unwrap_or("")
                .to_owned(),
            token: header_of(&request.headers, "authorization").is_some(),
        })
        .collect()
}

struct Ports {
    ports: SourcePorts,
    played: Arc<ScriptedFetch>,
    store: PathBuf,
    caps: StoreCaps,
}

fn ports_of(
    context: &CaseContext,
    folder: Option<&[nyaaai_testkit::tree_shapes::TreeEntry]>,
    net: Vec<ScriptedExchange>,
    token: Option<&str>,
    store: Option<&[nyaaai_testkit::tree_shapes::TreeEntry]>,
    caps: Option<&StoreCaps>,
    now_ms: u64,
) -> Outcome<Ports> {
    let root = context.tmp()?;
    let store_folder = store_of(root, store)?;
    let source = root.join(SOURCE);
    let mut opened = None;
    if folder.is_some() {
        fs::create_dir_all(&source).map_err(failed)?;
        if let Some(folder) = folder {
            plant(&source, folder).map_err(failed)?;
        }
        opened = Some(Arc::new(disk_folder(&source).map_err(failed)?) as Arc<dyn Folder>);
    }
    let open: OpenFolder = match opened {
        Some(held) => Arc::new(move |_| {
            let held = Arc::clone(&held);
            Box::pin(async move { Some(held) })
        }),
        None => Arc::new(|_| Box::pin(async { None })),
    };
    let scheduler = Arc::new(FakeScheduler::new(Arc::new(TimerWheel::new(0))));
    let played = Arc::new(ScriptedFetch::new(net, scheduler));
    let token = token.map(|token| {
        let token = token.to_owned();
        Arc::new(move || {
            let token = token.clone();
            let held: nyaaai_contract::future::BoxFuture<'static, Option<String>> =
                Box::pin(async move { Some(token) });
            held
        })
            as Arc<
                dyn Fn() -> nyaaai_contract::future::BoxFuture<'static, Option<String>>
                    + Send
                    + Sync,
            >
    });
    let ports = SourcePorts {
        local: LocalPorts {
            store: StorePorts {
                store: store_folder,
                temp: Arc::new(|| TEMP.to_owned()),
            },
            open,
        },
        github: GitHubPorts {
            fetch: played.clone(),
            user_agent: "cases/1.0".to_owned(),
            token,
            cancel: CancelToken::new(),
            budget: None,
        },
        now_ms: Arc::new(move || now_ms),
    };
    Ok(Ports {
        ports,
        played,
        store: root.join(STORE),
        caps: caps.cloned().unwrap_or(STORE_CAPS),
    })
}

pub fn parse(input: SourcesParseInput) -> Outcome<SourcesParseResult> {
    Ok(SourcesParseResult {
        pasted: parse_source(&input.text),
    })
}

pub fn front_matter(input: SourcesFrontMatterInput) -> Outcome<SourcesFrontMatterResult> {
    Ok(SourcesFrontMatterResult {
        matter: read_front_matter(&input.text),
    })
}

pub fn marketplace(input: SourcesMarketplaceInput) -> Outcome<SourcesMarketplaceResult> {
    Ok(SourcesMarketplaceResult {
        marketplace: read_marketplace(&input.text, &input.at),
    })
}

pub fn plugin(input: SourcesPluginInput) -> Outcome<SourcesPluginResult> {
    Ok(SourcesPluginResult {
        plugin: read_plugin(&input.text),
    })
}

pub fn skill(input: SourcesSkillInput) -> Outcome<SourcesSkillResult> {
    Ok(SourcesSkillResult {
        skill: read_skill(&input.text)
            .map(|(header, body)| SourcesSkillResultSkill { header, body }),
    })
}

pub fn kind(input: SourcesKindInput) -> Outcome<SourcesKindResult> {
    Ok(SourcesKindResult {
        kind: kind_of(&input.files),
        holds: SourceKind::ALL
            .into_iter()
            .filter(|what| holds_kind(&input.files, *what))
            .collect(),
        skills: skill_folders(&input.files),
    })
}

pub fn lock(input: SourcesLockInput) -> Outcome<SourcesLockResult> {
    let mut lock = empty_lock();
    let mut answers = Vec::new();
    for step in input.steps {
        match step {
            SourcesLockInputStepsItem::Add(held) => {
                let source = NewSource {
                    id: held.source.id,
                    what: held.source.what,
                    name: held.source.name,
                    place: held.source.place,
                    from: held.source.from,
                };
                take(add_source(&lock, &source), &mut lock, &mut answers);
            }
            SourcesLockInputStepsItem::Remove(held) => {
                lock = remove_source(&lock, &held.id);
                answers.push("ok".to_owned());
            }
            SourcesLockInputStepsItem::Fetch(held) => {
                let content = HeldContent {
                    hash: held.content.hash,
                    sha: held.content.sha,
                    fetched_ms: held.content.fetched_ms,
                    approved: None,
                };
                take(
                    record_fetch(&lock, &held.id, &content),
                    &mut lock,
                    &mut answers,
                );
            }
            SourcesLockInputStepsItem::Take(held) => {
                let content = HeldContent {
                    hash: held.content.hash,
                    sha: held.content.sha,
                    fetched_ms: held.content.fetched_ms,
                    approved: None,
                };
                match take_fetch(&lock, &held.id, &content) {
                    Ok(taken) => {
                        lock = taken.lock;
                        answers.push(taken.took.as_str().to_owned());
                    }
                    Err(reason) => answers.push(reason.as_str().to_owned()),
                }
            }
            SourcesLockInputStepsItem::Approve(held) => {
                take(
                    approve(&lock, &held.id, &held.hash),
                    &mut lock,
                    &mut answers,
                );
            }
            SourcesLockInputStepsItem::RollBack(held) => {
                take(
                    roll_back(&lock, &held.id, &held.hash),
                    &mut lock,
                    &mut answers,
                );
            }
            SourcesLockInputStepsItem::AutoUpdate(held) => {
                take(
                    set_auto_update(&lock, &held.id, held.on),
                    &mut lock,
                    &mut answers,
                );
            }
            SourcesLockInputStepsItem::Trust(held) => {
                take(
                    set_trust(&lock, &held.author, held.on),
                    &mut lock,
                    &mut answers,
                );
            }
            SourcesLockInputStepsItem::Policy(held) => answers.push(
                update_policy(&lock, &held.id)
                    .map_or("missing", |policy| policy.as_str())
                    .to_owned(),
            ),
        }
    }
    let sources = lock
        .sources
        .iter()
        .map(|source| SourcesLockResultSourcesItem {
            id: source.id.clone(),
            trusted: is_trusted(&lock, source),
            pending: pending_of(source).map(|held| held.hash.clone()),
        })
        .collect();
    Ok(SourcesLockResult {
        answers,
        lock,
        sources,
    })
}

pub fn held_path(input: SourcesHeldPathInput) -> Outcome<SourcesHeldPathResult> {
    Ok(SourcesHeldPathResult {
        held: input
            .paths
            .into_iter()
            .filter(|path| may_hold(path))
            .collect(),
    })
}

pub fn tree_hash(input: SourcesTreeHashInput) -> Outcome<SourcesTreeHashResult> {
    let files: BTreeMap<String, String> = input
        .files
        .into_iter()
        .map(|file| (file.path, file.hash))
        .collect();
    Ok(SourcesTreeHashResult {
        hash: hash_tree(&files),
    })
}

pub fn hold(input: SourcesHoldInput, context: &CaseContext) -> Outcome<SourcesHoldResult> {
    let root = context.tmp()?;
    let store = store_of(root, input.store.as_deref())?;
    let mut files = Vec::new();
    for file in input.files {
        files.push(Incoming::File(SourceFile {
            path: file.path,
            bytes: bytes_of(file.text.as_deref(), file.base64.as_deref())?,
        }));
    }
    if let Some(ends) = input.ends {
        files.push(Incoming::Refused(ends));
    }
    let caps = input.caps.unwrap_or(STORE_CAPS);
    let held = match hold_files(store, TEMP, files, &caps) {
        Ok(held) => SourcesHoldResultHeld::Object(SourcesHoldResultHeldObject {
            hash: held.hash,
            files: held.files,
        }),
        Err(refused) => SourcesHoldResultHeld::FetchRefused(refused),
    };
    Ok(SourcesHoldResult {
        held,
        store: dumped(&root.join(STORE), "").map_err(failed)?,
    })
}

pub fn sweep(input: SourcesSweepInput, context: &CaseContext) -> Outcome<SourcesSweepResult> {
    let root = context.tmp()?;
    let store = store_of(root, Some(&input.store))?;
    let kept: BTreeSet<String> = input.kept.into_iter().collect();
    sweep_store(&*store, &kept, 1000);
    Ok(SourcesSweepResult {
        store: dumped(&root.join(STORE), "").map_err(failed)?,
    })
}

pub fn fetch(input: SourcesFetchInput, context: &CaseContext) -> Outcome<SourcesFetchResult> {
    let net = fetch_exchanges(input.net.as_deref().unwrap_or(&[]))?;
    let ports = ports_of(
        context,
        input.folder.as_deref(),
        net,
        input.token.as_deref(),
        input.store.as_deref(),
        input.caps.as_ref(),
        0,
    )?;
    let fetched = block_on(fetch_source(
        &ports.ports,
        &input.place,
        input.as_,
        &ports.caps,
    ))?;
    let fetched = match fetched {
        Ok(held) => SourcesFetchResultFetched::FetchedSource(held),
        Err(refused) => SourcesFetchResultFetched::FetchRefused(refused),
    };
    Ok(SourcesFetchResult {
        fetched,
        store: dumped(&ports.store, "").map_err(failed)?,
        asked: asked(&ports.played),
    })
}

pub fn update(input: SourcesUpdateInput, context: &CaseContext) -> Outcome<SourcesUpdateResult> {
    let net = update_exchanges(input.net.as_deref().unwrap_or(&[]))?;
    let ports = ports_of(
        context,
        input.folder.as_deref(),
        net,
        input.token.as_deref(),
        input.store.as_deref(),
        input.caps.as_ref(),
        input.now_ms,
    )?;
    let checked = block_on(check_update(
        &ports.ports,
        &input.lock,
        &input.id,
        &ports.caps,
    ))?;
    let checked = match checked {
        Ok(checked) => SourcesUpdateResultChecked::Object(SourcesUpdateResultCheckedObject {
            hash: checked.hash,
            took: checked.took,
            lock: checked.lock,
        }),
        Err(refused) => SourcesUpdateResultChecked::FetchRefused(refused),
    };
    Ok(SourcesUpdateResult {
        checked,
        store: dumped(&ports.store, "").map_err(failed)?,
        asked: asked_update(&ports.played),
    })
}

pub fn review(input: SourcesReviewInput, context: &CaseContext) -> Outcome<SourcesReviewResult> {
    let root = context.tmp()?;
    let store = store_of(root, None)?;
    let mut files = Vec::new();
    for file in input.files {
        files.push(Incoming::File(SourceFile {
            path: file.path,
            bytes: bytes_of(file.text.as_deref(), file.base64.as_deref())?,
        }));
    }
    let held = match hold_files(Arc::clone(&store), TEMP, files, &STORE_CAPS) {
        Ok(held) => held,
        Err(refused) => {
            return Err(format!(
                "the case's files are not held: {}",
                refused.why.as_str()
            ));
        }
    };
    if let Some(after) = input.after {
        plant(&root.join(STORE).join(&held.hash), &after).map_err(failed)?;
    }
    if input.gone.is_some() {
        let _ = store.remove_tree(&held.hash);
    }
    let reviewed = block_on(review_held(
        &*store,
        &held.hash,
        input.what,
        &input.at,
        &input.name,
        &STORE_CAPS,
    ))?;
    let reviewed = match reviewed {
        Ok(review) => {
            SourcesReviewResultReviewed::Object1(SourcesReviewResultReviewedObject1 { review })
        }
        Err(why) => {
            SourcesReviewResultReviewed::Object2(SourcesReviewResultReviewedObject2 { why })
        }
    };
    Ok(SourcesReviewResult { reviewed })
}

pub fn commands(input: SourcesCommandsInput) -> Outcome<SourcesCommandsResult> {
    Ok(SourcesCommandsResult {
        commands: skill_commands(&input.text),
    })
}
