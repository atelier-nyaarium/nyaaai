//! Sources cases: pasted strings, source files and the lock.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use nyaaai_agentic::skills::loaded::loaded_skills as loaded_of;
use nyaaai_agentic::skills::loaded::skill_seen as seen_of;
use nyaaai_agentic::skills::modes::{agent_modes, mode_of, mode_top};
use nyaaai_agentic::skills::pack::{
    HeldTextPort, KeptPort, SkillsPorts, held_skills as skills_of, held_text as read_held,
    loaded_items, skills_pack, skills_section,
};
use nyaaai_agentic::sources::fetch::{LocalPorts, OpenFolder, StorePorts};
use nyaaai_agentic::sources::front_matter::front_matter as read_front_matter;
use nyaaai_agentic::sources::github::GitHubPorts;
use nyaaai_agentic::sources::held::{
    HeldPorts, add_pasted, approve_held, auto_update_held, list_held, remove_held,
    review_held as held_review, roll_back_held, trust_held, update_held,
};
use nyaaai_agentic::sources::lock::{
    Locked, NewSource, add_source, approve, empty_lock, is_trusted, pending_of, record_fetch,
    remove_source, roll_back, set_auto_update, set_trust, take_fetch, update_policy,
};
use nyaaai_agentic::sources::lock_file::lock_of as held_lock_of;
use nyaaai_agentic::sources::lock_file::lock_text;
use nyaaai_agentic::sources::parse::{
    holds_kind, kind_of, parse_source, read_marketplace, read_plugin, read_skill, skill_folders,
};
use nyaaai_agentic::sources::review::{review as review_held, skill_commands};
use nyaaai_agentic::sources::store::{
    Incoming, STORE_CAPS, SourceFile, held_path as may_hold, hold as hold_files, sweep_store,
    tree_hash as hash_tree,
};
use nyaaai_agentic::sources::update::{SourcePorts, check_update, fetch_source};
use nyaaai_agentic::thread::apply::apply_events;
use nyaaai_agentic::tools::tool::{Invocation, Ran};
use nyaaai_contract::base64::base64_decode;
use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::headers::header_of;
use nyaaai_contract::id::{CountedIds, Ids};
use nyaaai_contract::order::compare_text;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::sources::{
    HeldContent, HeldRefused, Lock, LockedSource, Place, PlaceLocal, SkillSeen, SourceKind,
    StoreCaps,
};
use nyaaai_contract::shapes::step::HeaderList;
use nyaaai_contract::text::utf8_bytes;
use nyaaai_contract::time::{Clock, SteppedClock};
use nyaaai_process::folder::{Folder, disk_folder};
use nyaaai_process::threads::lock as hold_lock;
use nyaaai_testkit::cases::{CaseContext, Outcome, block_on, failed};
use nyaaai_testkit::scheduler::{FakeScheduler, TimerWheel};
use nyaaai_testkit::scripted_fetch::{ScriptedChunk, ScriptedEnd, ScriptedExchange, ScriptedFetch};
use nyaaai_testkit::tree::{dumped, plant};
use nyaaai_testkit::tree_shapes::TreeEntry;

use super::shapes::*;
use super::tool_host::pack_descriptors;

const STORE: &str = "store";

const SOURCE: &str = "source";

const TEMP: &str = ".incoming";

const HELD_START_MS: i64 = 1_794_535_200_000;

/// The window a skill pinned in a case is seen at the end of.
const PINNED_WINDOW: u64 = 100_000;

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
                    skills: held.source.skills,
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
        input.skills.as_deref(),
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

pub fn skills_listing(input: SourcesSkillsListingInput) -> Outcome<SourcesSkillsListingResult> {
    let section = skills_section(&input.skills);
    let skills = Arc::new(input.skills);
    let pack = skills_pack::<String>(SkillsPorts {
        skills: {
            let skills = Arc::clone(&skills);
            Arc::new(move |_: &String| (*skills).clone())
        },
        text: Arc::new(|_, _| Box::pin(async { None })),
        loaded: Arc::new(|_, _| None),
        pin: Arc::new(|_, _| {}),
        kept: None,
    });
    Ok(SourcesSkillsListingResult {
        section,
        descriptors: pack_descriptors("skills", pack)?,
    })
}

pub fn held_skills(
    input: SourcesHeldSkillsInput,
    context: &CaseContext,
) -> Outcome<SourcesHeldSkillsResult> {
    let store = store_of(context.tmp()?, None)?;
    let mut sources = Vec::new();
    for (at, source) in input.sources.into_iter().enumerate() {
        let files: Vec<SourcesHeldSkillsInputSourcesItemFilesItem> = source.files;
        let mut incoming = Vec::new();
        for file in files {
            incoming.push(Incoming::File(SourceFile {
                path: file.path,
                bytes: bytes_of(file.text.as_deref(), file.base64.as_deref())?,
            }));
        }
        let held = match hold_files(Arc::clone(&store), TEMP, incoming, &STORE_CAPS) {
            Ok(held) => held,
            Err(refused) => {
                return Err(format!(
                    "the case's files are not held: {}",
                    refused.why.as_str()
                ));
            }
        };
        sources.push(LockedSource {
            id: format!("s{at}"),
            what: source.what,
            name: source.name.clone(),
            place: Place::Local(PlaceLocal {
                path: format!("/sources/{}", source.name),
            }),
            from: None,
            skills: None,
            auto_update: None,
            held: vec![HeldContent {
                hash: held.hash.clone(),
                sha: None,
                fetched_ms: u64::try_from(at).unwrap_or(u64::MAX),
                approved: None,
            }],
            current: if source.unapproved.is_some() {
                None
            } else {
                Some(held.hash)
            },
        });
    }
    let lock = Lock {
        sources,
        trusted: Vec::new(),
    };
    let skills = block_on(skills_of(&*store, &lock, &STORE_CAPS))?;
    Ok(SourcesHeldSkillsResult { skills })
}

pub fn held_text(
    input: SourcesHeldTextInput,
    context: &CaseContext,
) -> Outcome<SourcesHeldTextResult> {
    let root = context.tmp()?;
    let store = store_of(root, None)?;
    let mut incoming = Vec::new();
    for file in input.files {
        incoming.push(Incoming::File(SourceFile {
            path: file.path,
            bytes: bytes_of(file.text.as_deref(), file.base64.as_deref())?,
        }));
    }
    let held = match hold_files(Arc::clone(&store), TEMP, incoming, &STORE_CAPS) {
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
    Ok(SourcesHeldTextResult {
        text: read_held(&*store, &held.hash, &input.file, &STORE_CAPS),
    })
}

/// A held file's text among those a case gives, each by `<hash>/<file>`.
fn text_port(texts: Vec<(String, String)>) -> HeldTextPort {
    let texts = Arc::new(texts);
    Arc::new(move |hash, file| -> BoxFuture<'static, Option<String>> {
        let texts = Arc::clone(&texts);
        Box::pin(async move {
            let at = format!("{hash}/{file}");
            texts
                .iter()
                .find(|held| held.0 == at)
                .map(|held| held.1.clone())
        })
    })
}

pub fn load_skill(input: SourcesLoadSkillInput) -> Outcome<SourcesLoadSkillResult> {
    let skills = Arc::new(input.skills);
    let texts = input.texts.into_iter().map(|held| (held.at, held.text));
    let kept = input.kept;
    let loaded: Arc<Mutex<Vec<SourcesLoadSkillInputLoadedItem>>> =
        Arc::new(Mutex::new(input.loaded.unwrap_or_default()));
    let pinned: Arc<Mutex<Vec<nyaaai_contract::shapes::reminder::PinnedItem>>> =
        Arc::new(Mutex::new(Vec::new()));
    let pack = skills_pack::<String>(SkillsPorts {
        skills: {
            let skills = Arc::clone(&skills);
            Arc::new(move |_: &String| (*skills).clone())
        },
        text: text_port(texts.collect()),
        kept: kept.map(|kept| Arc::new(move |_: &String| kept.clone()) as KeptPort<String>),
        loaded: {
            let loaded = Arc::clone(&loaded);
            Arc::new(move |name: &str, _: &String| {
                hold_lock(&loaded)
                    .iter()
                    .rev()
                    .find(|held| held.name == name)
                    .map(|held| held.seen.clone())
            })
        },
        pin: {
            let loaded = Arc::clone(&loaded);
            let pinned = Arc::clone(&pinned);
            Arc::new(
                move |item: nyaaai_contract::shapes::reminder::PinnedItem, _: &String| {
                    if let Some(name) = item.skill.clone() {
                        hold_lock(&loaded).push(SourcesLoadSkillInputLoadedItem {
                            name,
                            seen: SkillSeen {
                                after: 0,
                                window: PINNED_WINDOW,
                            },
                        });
                    }
                    hold_lock(&pinned).push(item);
                },
            )
        },
    });
    let Some(tool) = pack.into_iter().next() else {
        return Err("the pack holds no tool".to_owned());
    };
    let mut answers = Vec::new();
    for (at, call) in input.calls.into_iter().enumerate() {
        let ran = block_on(tool.run(
            call.encode(),
            Invocation {
                id: format!("call-{at}"),
                cancel: CancelToken::new(),
                context: "case".to_owned(),
                room: None,
                restores: false,
            },
        ))?
        .map_err(|error| error.to_string())?;
        let answer = match ran {
            Ran::Value { value, effect, .. } => SourcesLoadSkillResultAnswersItem {
                value: value.as_str().map(str::to_owned),
                effect,
                error: None,
            },
            Ran::Failure { error, effect, .. } => SourcesLoadSkillResultAnswersItem {
                value: None,
                effect,
                error: Some(error),
            },
        };
        answers.push(answer);
    }
    let pinned = std::mem::take(&mut *hold_lock(&pinned));
    Ok(SourcesLoadSkillResult { answers, pinned })
}

pub fn loaded_skills(input: SourcesLoadedSkillsInput) -> Outcome<SourcesLoadedSkillsResult> {
    let mut thread = super::thread::empty();
    apply_events(&mut thread, input.events)
        .map_err(|refusal| format!("the case's events are refused: {}", refusal.as_str()))?;
    let skills = input.skills.unwrap_or_default();
    let texts = input.texts.unwrap_or_default().into_iter();
    let text = text_port(texts.map(|held| (held.at, held.text)).collect());
    let loaded = loaded_of(&thread);
    let items = block_on(loaded_items(&thread, &skills, &text))?;
    Ok(SourcesLoadedSkillsResult { loaded, items })
}

pub fn agent_mode(input: SourcesAgentModeInput) -> Outcome<SourcesAgentModeResult> {
    let texts = input.texts.unwrap_or_default().into_iter();
    let text = text_port(texts.map(|held| (held.at, held.text)).collect());
    let parts = block_on(mode_of(&input.name, &input.skills, &text))?;
    Ok(SourcesAgentModeResult {
        modes: agent_modes(&input.skills),
        top: mode_top(&parts.kept, &input.loaded.unwrap_or_default()),
        mode: parts.mode,
        kept: parts.kept,
        skills: parts.skills,
    })
}

pub fn skill_seen(input: SourcesSkillSeenInput) -> Outcome<SourcesSkillSeenResult> {
    let mut thread = super::thread::empty();
    apply_events(&mut thread, input.events)
        .map_err(|refusal| format!("the case's events are refused: {}", refusal.as_str()))?;
    Ok(SourcesSkillSeenResult {
        seen: seen_of(&thread, &input.name, input.window),
    })
}

pub fn lock_of(input: SourcesLockOfInput) -> Outcome<SourcesLockOfResult> {
    Ok(match held_lock_of(&input.text) {
        None => SourcesLockOfResult {
            lock: None,
            text: None,
        },
        Some(lock) => SourcesLockOfResult {
            text: Some(lock_text(&lock)),
            lock: Some(lock),
        },
    })
}

fn held_exchanges(input: &[SourcesHeldInputNetItem]) -> Outcome<Vec<ScriptedExchange>> {
    input
        .iter()
        .map(|held| {
            exchange(
                held.status,
                held.headers.as_ref(),
                held.text.as_deref(),
                held.base64.as_deref(),
                held.end.map(SourcesHeldInputNetItemEnd::as_str),
            )
        })
        .collect()
}

type Answer = SourcesHeldResultAnswersItem;

fn held_answer<T>(made: Result<T, HeldRefused>, of: fn(T) -> Answer) -> Answer {
    made.map_or_else(Answer::HeldRefused, of)
}

fn plant_held(
    root: &Path,
    folders: &Arc<Mutex<BTreeMap<String, PathBuf>>>,
    path: &str,
    tree: &[TreeEntry],
) -> Outcome<()> {
    let mut held = hold_lock(folders);
    let folder = match held.get(path) {
        Some(folder) => folder.clone(),
        None => {
            let folder = root.join(format!("{SOURCE}{}", held.len()));
            held.insert(path.to_owned(), folder.clone());
            folder
        }
    };
    drop(held);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).map_err(failed)?;
    plant(&folder, tree).map_err(failed)
}

/// A hash a call names by where it stands, since a case cannot know one.
fn held_hash(lock_file: &Path, id: &str, at: Option<u64>) -> String {
    let lock = fs::read_to_string(lock_file)
        .ok()
        .and_then(|text| held_lock_of(&text));
    let held = lock.and_then(|lock| {
        let source = lock.sources.into_iter().find(|held| held.id == id)?;
        match at {
            None => pending_of(&source).map(|held| held.hash.clone()),
            Some(index) => source
                .held
                .get(usize::try_from(index).unwrap_or(usize::MAX))
                .map(|held| held.hash.clone()),
        }
    });
    held.unwrap_or_else(|| "none".to_owned())
}

pub fn held(input: SourcesHeldInput, context: &CaseContext) -> Outcome<SourcesHeldResult> {
    let root = context.tmp()?;
    let store_folder = store_of(root, None)?;
    let lock_file = root.join("lock.json");
    if let Some(text) = &input.lock {
        fs::write(&lock_file, text).map_err(failed)?;
    }
    let folders: Arc<Mutex<BTreeMap<String, PathBuf>>> = Arc::default();
    for item in input.folders.unwrap_or_default() {
        plant_held(root, &folders, &item.path, &item.tree)?;
    }
    let net = held_exchanges(input.net.as_deref().unwrap_or(&[]))?;
    let scheduler = Arc::new(FakeScheduler::new(Arc::new(TimerWheel::new(0))));
    let played = Arc::new(ScriptedFetch::new(net, scheduler));
    let clock = Arc::new(SteppedClock::new(HELD_START_MS, 1000));
    let ids: Arc<dyn Ids + Send + Sync> = Arc::new(CountedIds::new("s"));
    let opening = Arc::clone(&folders);
    let open: OpenFolder = Arc::new(move |path: &str| {
        let opening = Arc::clone(&opening);
        let at = path.to_owned();
        Box::pin(async move {
            let path = hold_lock(&opening).get(&at).cloned()?;
            disk_folder(&path)
                .ok()
                .map(|folder| Arc::new(folder) as Arc<dyn Folder>)
        })
    });
    let now = Arc::clone(&clock);
    let ports = HeldPorts {
        source: SourcePorts {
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
                token: None,
                cancel: CancelToken::new(),
                budget: None,
            },
            now_ms: Arc::new(move || u64::try_from(now.now_ms()).unwrap_or(u64::MAX)),
        },
        lock_file: lock_file.clone(),
        ids,
        caps: input.caps,
    };
    let mut answers: Vec<Answer> = Vec::new();
    for call in input.calls {
        match call {
            SourcesHeldInputCallsItem::Add(held) => {
                let made = block_on(add_pasted(&ports, held.text, held.as_))?;
                answers.push(held_answer(made, Answer::SourceReviewed));
            }
            SourcesHeldInputCallsItem::Review(held) => {
                let made = block_on(held_review(&ports, held.id, None))?;
                answers.push(held_answer(made, Answer::SourceReviewed));
            }
            SourcesHeldInputCallsItem::Approve(held) => {
                let hash = held_hash(&lock_file, &held.id, held.at);
                let made = block_on(approve_held(&ports, held.id, hash))?;
                answers.push(held_answer(made, Answer::SourceChanged));
            }
            SourcesHeldInputCallsItem::RollBack(held) => {
                let hash = held_hash(&lock_file, &held.id, Some(held.at));
                let made = block_on(roll_back_held(&ports, held.id, hash))?;
                answers.push(held_answer(made, Answer::SourceChanged));
            }
            SourcesHeldInputCallsItem::AutoUpdate(held) => {
                let made = block_on(auto_update_held(&ports, held.id, held.on))?;
                answers.push(held_answer(made, Answer::SourceChanged));
            }
            SourcesHeldInputCallsItem::Update(held) => {
                let made = block_on(update_held(&ports, held.id))?;
                answers.push(held_answer(made, Answer::SourceChanged));
            }
            SourcesHeldInputCallsItem::Remove(held) => {
                let made = block_on(remove_held(&ports, held.id))?;
                answers.push(held_answer(made, Answer::SourcesListed));
            }
            SourcesHeldInputCallsItem::Trust(held) => {
                let made = block_on(trust_held(&ports, held.author, held.on))?;
                answers.push(held_answer(made, Answer::SourcesListed));
            }
            SourcesHeldInputCallsItem::List(_) => {
                let made = block_on(list_held(&ports.lock_file))?;
                answers.push(held_answer(made, Answer::SourcesListed));
            }
            SourcesHeldInputCallsItem::Plant(held) => {
                plant_held(root, &folders, &held.path, &held.tree)?;
            }
        }
    }
    let lock = fs::read_to_string(&lock_file).unwrap_or_default();
    let mut store: Vec<String> = fs::read_dir(root.join(STORE))
        .map_err(failed)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    store.sort_by(|left, right| compare_text(left, right));
    let asked = played
        .requests()
        .iter()
        .map(|request| SourcesHeldResultAskedItem {
            url: request.url.clone(),
            accept: header_of(&request.headers, "accept")
                .unwrap_or("")
                .to_owned(),
            token: header_of(&request.headers, "authorization").is_some(),
        })
        .collect();
    Ok(SourcesHeldResult {
        answers,
        lock,
        store,
        asked,
    })
}
