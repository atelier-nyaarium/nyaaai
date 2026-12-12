//! The skills a conversation may load, and the tool that loads one.

use std::sync::{Arc, LazyLock};

use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::Value;
use nyaaai_contract::reminder::{neutralize_markup, reminder_block};
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::conversation::{AgentMode, PromptSection};
use nyaaai_contract::shapes::reminder::{PinnedItem, Reminder};
use nyaaai_contract::shapes::sources::{
    HeldSkill, LoadSkillInput, Lock, SkillSeen, SourceKind, StoreCaps,
};
use nyaaai_contract::shapes::thread::{CallEffect, CallEffectResource, Thread};
use nyaaai_contract::shapes::tool::ToolFailure;
use nyaaai_contract::text::{collapse_space, head_of, strict_utf8, trim_text};
use nyaaai_process::folder::Folder;

use super::listings;
use super::loaded::{loaded_skills, skill_key};
use crate::prompts::{
    SKILLS_ALREADY_LOADED_FIX, SKILLS_LOAD_SKILL, SKILLS_LOADED, SKILLS_NO_FILES_FIX,
    SKILLS_UNKNOWN_FIX, SKILLS_UNREADABLE_FIX, skills_already_loaded, skills_listing,
    skills_other_files, skills_unknown, skills_unknown_file, skills_unknown_file_fix,
    skills_unreadable,
};
use crate::sources::parse::{SKILL_FILE, moded, read_skill};
use crate::sources::review::review;
use crate::sources::store::{held_now, size_of};
use crate::tools::declare::{Traits, declared};
use crate::tools::tool::{Declared, Invocation, Ran, Thrown, Tool};

//////////////////////////////
//  Interfaces & Types

/// A held file's text. Undefined: gone, changed since its approval, or no text.
pub type HeldTextPort =
    Arc<dyn Fn(String, String) -> BoxFuture<'static, Option<String>> + Send + Sync>;

/// The skills the caller's listing names.
pub type SkillsPort<C> = Arc<dyn Fn(&C) -> Vec<HeldSkill> + Send + Sync>;

/// Where the caller's context last held the skill's text. None: not loaded.
pub type LoadedPort<C> = Arc<dyn Fn(&str, &C) -> Option<SkillSeen> + Send + Sync>;

/// Takes a loaded skill's item for the caller's top.
pub type PinPort<C> = Arc<dyn Fn(PinnedItem, &C) + Send + Sync>;

/// The caller's agent mode.
pub type ModePort<C> = Arc<dyn Fn(&C) -> Option<AgentMode> + Send + Sync>;

/// `C` is host context.
#[derive(Clone)]
pub struct SkillsPorts<C> {
    pub skills: SkillsPort<C>,
    pub text: HeldTextPort,
    pub loaded: LoadedPort<C>,
    pub pin: PinPort<C>,
    pub mode: Option<ModePort<C>>,
}

/// Tool listings.
pub struct SkillsDescriptors {
    pub load_skill: Declared,
}

struct SkillsTool<C> {
    ports: SkillsPorts<C>,
}

//////////////////////////////
//  Constants

/// Characters of a description the listing shows.
pub const DESCRIPTION_CHARS: usize = 1024;

/// A loaded skill within this part of the window from its end is refused; one further back loads again.
pub const RECENT_PARTS: u64 = 5;

pub static SKILL_DESCRIPTORS: LazyLock<SkillsDescriptors> = LazyLock::new(|| SkillsDescriptors {
    load_skill: declared(
        "load_skill",
        SKILLS_LOAD_SKILL,
        listings::load_skill::INPUT,
        listings::load_skill::OUTPUT,
        Traits {
            read_only: true,
            ..Traits::default()
        },
    ),
});

//////////////////////////////
//  Functions & Helpers

fn failure(code: &str, message: String, fix: &str) -> ToolFailure {
    ToolFailure {
        code: code.to_owned(),
        message,
        fix: fix.to_owned(),
    }
}

fn quoted(names: &[String]) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<String>>()
        .join(", ")
}

pub fn unknown_skill(name: &str) -> ToolFailure {
    failure("unknownSkill", skills_unknown(name), SKILLS_UNKNOWN_FIX)
}

pub fn already_loaded(name: &str) -> ToolFailure {
    failure(
        "alreadyLoaded",
        skills_already_loaded(name),
        SKILLS_ALREADY_LOADED_FIX,
    )
}

pub fn unreadable(name: &str) -> ToolFailure {
    failure("unreadable", skills_unreadable(name), SKILLS_UNREADABLE_FIX)
}

pub fn unknown_file(name: &str, file: &str, files: &[String]) -> ToolFailure {
    let fix = if files.is_empty() {
        SKILLS_NO_FILES_FIX.to_owned()
    } else {
        skills_unknown_file_fix(&quoted(files))
    };
    failure("unknownFile", skills_unknown_file(name, file), &fix)
}

/// The section that lists the skills. Undefined with none to list.
pub fn skills_section(skills: &[HeldSkill]) -> Option<PromptSection> {
    if skills.is_empty() {
        return None;
    }
    let rows: Vec<String> = skills
        .iter()
        .map(|skill| {
            let flat = collapse_space(skill.description.as_deref().unwrap_or(""));
            let told = head_of(&flat, DESCRIPTION_CHARS);
            if told.is_empty() {
                format!("- `{}`", skill.name)
            } else {
                format!("- `{}`: {told}", skill.name)
            }
        })
        .collect();
    Some(PromptSection {
        title: "Skills".to_owned(),
        body: skills_listing(&rows.join("\n")),
    })
}

/// A loaded skill as the top holds it: its text, whole.
pub fn skill_item(name: &str, text: &str) -> PinnedItem {
    PinnedItem {
        key: skill_key(name),
        lines: vec![text.to_owned()],
        skill: Some(name.to_owned()),
    }
}

/// A held file's text, once its folder still hashes to its name.
pub fn held_text(store: &dyn Folder, hash: &str, file: &str, caps: &StoreCaps) -> Option<String> {
    let held = held_now(store, hash, caps)?;
    if held.hash != hash || !held.files.iter().any(|held| held == file) {
        return None;
    }
    let bytes = store
        .read(&format!("{hash}/{file}"), size_of(caps.file_bytes))
        .ok()?;
    strict_utf8(&bytes).map(str::to_owned)
}

/// The skills of every source's approved content, in the lock's order.
/// One whose header does not read is left out. A name listed already goes under `<source>:<name>`, else it is left out.
pub async fn held_skills(store: &dyn Folder, lock: &Lock, caps: &StoreCaps) -> Vec<HeldSkill> {
    let mut skills: Vec<HeldSkill> = Vec::new();
    for source in &lock.sources {
        let Some(current) = source.current.as_deref() else {
            continue;
        };
        if source.what == SourceKind::Marketplace {
            continue;
        }
        let Ok(read) = review(
            store,
            current,
            source.what,
            &source.place,
            &source.name,
            caps,
        )
        .await
        else {
            continue;
        };
        for skill in read.skills {
            if skill.unreadable.is_some() {
                continue;
            }
            let name = if skills.iter().any(|held| held.name == skill.name) {
                format!("{}:{}", source.name, skill.name)
            } else {
                skill.name.clone()
            };
            if skills.iter().any(|held| held.name == name) {
                continue;
            }
            let under = if skill.folder.is_empty() {
                String::new()
            } else {
                format!("skills/{}/", skill.folder)
            };
            skills.push(HeldSkill {
                name,
                description: skill.description,
                modes: moded(skill.modes),
                notice: moded(skill.notice),
                hash: current.to_owned(),
                under,
                files: skill
                    .files
                    .into_iter()
                    .filter(|file| file != SKILL_FILE)
                    .collect(),
            });
        }
    }
    skills
}

/// A held skill's text as a model reads it: below its header, trimmed, a forged block tag rewritten.
/// Undefined: gone, or its header does not read.
pub async fn skill_text(text: &HeldTextPort, skill: &HeldSkill) -> Option<String> {
    let whole = text(skill.hash.clone(), format!("{}{}", skill.under, SKILL_FILE)).await;
    let read = whole.as_deref().and_then(read_skill);
    read.map(|(_, body)| neutralize_markup(trim_text(&body)))
}

/// The items of the skills a record holds loaded, in their order, for a host that opens a thread.
/// One no longer listed, or whose text no longer reads, is left out.
pub async fn loaded_items(
    thread: &Thread,
    skills: &[HeldSkill],
    text: &HeldTextPort,
) -> Vec<PinnedItem> {
    let mut items = Vec::new();
    for name in loaded_skills(thread) {
        let Some(skill) = skills.iter().find(|held| held.name == name) else {
            continue;
        };
        if let Some(read) = skill_text(text, skill).await {
            items.push(skill_item(&name, &read));
        }
    }
    items
}

impl<C: Clone + Send + Sync + 'static> SkillsTool<C> {
    async fn load(&self, input: LoadSkillInput, call: &Invocation<C>) -> Ran {
        let held = (self.ports.skills)(&call.context);
        let Some(skill) = held.into_iter().find(|held| held.name == input.name) else {
            return Ran::Failure {
                error: unknown_skill(&input.name),
                effect: None,
                slots: None,
            };
        };
        if let Some(file) = &input.file {
            if !skill.files.iter().any(|held| held == file) {
                return Ran::Failure {
                    error: unknown_file(&input.name, file, &skill.files),
                    effect: None,
                    slots: None,
                };
            }
            let text =
                (self.ports.text)(skill.hash.clone(), format!("{}{}", skill.under, file)).await;
            return match text {
                None => Ran::Failure {
                    error: unreadable(&input.name),
                    effect: None,
                    slots: None,
                },
                Some(text) => Ran::Value {
                    value: Value::from(text),
                    effect: None,
                    note: None,
                    slots: None,
                },
            };
        }
        let mode = self
            .ports
            .mode
            .as_ref()
            .and_then(|mode| mode(&call.context));
        let key = skill_key(&input.name);
        // A model weighs a skill's text less the further back it sits.
        let recent = |seen: SkillSeen| seen.after.saturating_mul(RECENT_PARTS) < seen.window;
        if mode.is_some_and(|mode| mode.kept.iter().any(|item| item.key == key))
            || (self.ports.loaded)(&input.name, &call.context).is_some_and(recent)
        {
            return Ran::Failure {
                error: already_loaded(&input.name),
                effect: None,
                slots: None,
            };
        }
        let Some(text) = skill_text(&self.ports.text, &skill).await else {
            return Ran::Failure {
                error: unreadable(&input.name),
                effect: None,
                slots: None,
            };
        };
        let mut lines = vec![SKILLS_LOADED.to_owned()];
        if !skill.files.is_empty() {
            lines.push(skills_other_files(&quoted(&skill.files)));
        }
        (self.ports.pin)(skill_item(&input.name, &text), &call.context);
        let block = reminder_block(&Reminder {
            key: None,
            act: None,
            next: None,
            lines,
            verbatim: None,
        });
        Ran::Value {
            value: Value::from(format!("{}\n{}", block.as_str(), text)),
            effect: Some(CallEffect::Resource(CallEffectResource {
                key: skill_key(&input.name),
            })),
            note: None,
            slots: None,
        }
    }
}

impl<C: Clone + Send + Sync + 'static> Tool<C> for SkillsTool<C> {
    fn descriptor(&self) -> &Declared {
        &SKILL_DESCRIPTORS.load_skill
    }

    fn run(&self, input: Value, call: Invocation<C>) -> BoxFuture<'static, Result<Ran, Thrown>> {
        let ports = self.ports.clone();
        Box::pin(async move {
            let input = LoadSkillInput::decode(&input)
                .map_err(|refusal| Thrown::from(refusal.to_string()))?;
            Ok(SkillsTool { ports }.load(input, &call).await)
        })
    }
}

pub fn skills_pack<C: Clone + Send + Sync + 'static>(
    ports: SkillsPorts<C>,
) -> Vec<Arc<dyn Tool<C>>> {
    vec![Arc::new(SkillsTool { ports }) as Arc<dyn Tool<C>>]
}
