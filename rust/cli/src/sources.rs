//! Sources on the command line: the lock's file and the store.

use std::process::ExitCode;
use std::sync::Arc;

use nyaaai_agentic::sources::held::{
    add_pasted, approve_held, auto_update_held, list_held, remove_held, review_held,
    roll_back_held, trust_held, update_held,
};
use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::id::{Ids, RandomIds};
use nyaaai_contract::json::stringify_json;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::sources::{
    Author, AuthorMarketplace, AuthorOwner, HeldRefused, SourceKind,
};
use nyaaai_contract::time::{Clock, SystemClock};

use crate::commands::held_ports;

pub const USAGE: &str = "nyaaai sources <add|review|approve|roll-back|auto-update|update|trust|remove|list> \
--store <folder> [<text>] [--as <kind>] [--hash <hash>] [on|off]";

const REFUSED: u8 = 1;

const ACTIONS: [&str; 9] = [
    "add",
    "review",
    "approve",
    "roll-back",
    "auto-update",
    "update",
    "trust",
    "remove",
    "list",
];

fn on_off(text: &str) -> Result<bool, String> {
    match text {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("not on or off: {text}")),
    }
}

fn author(text: &str) -> Result<Author, String> {
    let Some((kind, name)) = text.split_once(':') else {
        return Err(format!("not an author: {text}"));
    };
    match kind {
        "owner" => Ok(Author::Owner(AuthorOwner {
            owner: name.to_owned(),
        })),
        "marketplace" => Ok(Author::Marketplace(AuthorMarketplace {
            id: name.to_owned(),
        })),
        _ => Err(format!("not an author: {text}")),
    }
}

fn outcome<T: Shape>(made: Result<T, HeldRefused>) -> ExitCode {
    match made {
        Ok(answer) => {
            println!("{}", stringify_json(&answer.encode()));
            ExitCode::SUCCESS
        }
        Err(refused) => {
            println!("{}", stringify_json(&refused.encode()));
            ExitCode::from(REFUSED)
        }
    }
}

pub fn run(args: &[String]) -> Result<ExitCode, String> {
    let mut rest = args.iter();
    let action = rest.next().ok_or(USAGE)?.as_str();
    if !ACTIONS.contains(&action) {
        return Err(USAGE.to_owned());
    }
    let mut positionals: Vec<&str> = Vec::new();
    let mut store: Option<&str> = None;
    let mut as_kind: Option<&str> = None;
    let mut hash: Option<&str> = None;
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--store" => store = Some(rest.next().ok_or("--store needs a value")?.as_str()),
            "--as" => as_kind = Some(rest.next().ok_or("--as needs a value")?.as_str()),
            "--hash" => hash = Some(rest.next().ok_or("--hash needs a value")?.as_str()),
            other if other.starts_with("--") => return Err(format!("unknown flag {other}")),
            other => positionals.push(other),
        }
    }
    let store = store.ok_or("--store is needed")?;
    let clock: Arc<dyn Clock + Send + Sync> = Arc::new(SystemClock);
    let ids: Arc<dyn Ids + Send + Sync> = Arc::new(RandomIds);
    let (runtime, ports) = held_ports(store, clock, ids, CancelToken::new())?;
    match action {
        "add" => {
            let text = positionals.first().copied().ok_or("add needs a text")?;
            let as_ = match as_kind {
                None => None,
                Some(kind) => {
                    Some(SourceKind::parse(kind).ok_or_else(|| format!("unknown kind {kind}"))?)
                }
            };
            Ok(outcome(runtime.block_on(add_pasted(
                &ports,
                text.to_owned(),
                as_,
            ))))
        }
        "review" => {
            let id = positionals.first().copied().ok_or("review needs an id")?;
            Ok(outcome(runtime.block_on(review_held(
                &ports,
                id.to_owned(),
                hash.map(str::to_owned),
            ))))
        }
        "approve" => {
            let id = positionals.first().copied().ok_or("approve needs an id")?;
            let hash = positionals.get(1).copied().ok_or("approve needs a hash")?;
            Ok(outcome(runtime.block_on(approve_held(
                &ports,
                id.to_owned(),
                hash.to_owned(),
            ))))
        }
        "roll-back" => {
            let id = positionals
                .first()
                .copied()
                .ok_or("roll-back needs an id")?;
            let hash = positionals
                .get(1)
                .copied()
                .ok_or("roll-back needs a hash")?;
            Ok(outcome(runtime.block_on(roll_back_held(
                &ports,
                id.to_owned(),
                hash.to_owned(),
            ))))
        }
        "auto-update" => {
            let id = positionals
                .first()
                .copied()
                .ok_or("auto-update needs an id")?;
            let on = positionals
                .get(1)
                .copied()
                .ok_or("auto-update needs on or off")?;
            Ok(outcome(runtime.block_on(auto_update_held(
                &ports,
                id.to_owned(),
                on_off(on)?,
            ))))
        }
        "update" => {
            let id = positionals.first().copied().ok_or("update needs an id")?;
            Ok(outcome(
                runtime.block_on(update_held(&ports, id.to_owned())),
            ))
        }
        "trust" => {
            let who = positionals
                .first()
                .copied()
                .ok_or("trust needs an author")?;
            let on = positionals.get(1).copied().ok_or("trust needs on or off")?;
            Ok(outcome(runtime.block_on(trust_held(
                &ports,
                author(who)?,
                on_off(on)?,
            ))))
        }
        "remove" => {
            let id = positionals.first().copied().ok_or("remove needs an id")?;
            Ok(outcome(
                runtime.block_on(remove_held(&ports, id.to_owned())),
            ))
        }
        "list" => Ok(outcome(runtime.block_on(list_held(&ports.lock_file)))),
        _ => Err(USAGE.to_owned()),
    }
}
