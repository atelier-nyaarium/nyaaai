//! Which skills a thread's record holds loaded.

use nyaaai_contract::number::round_half_up;
use nyaaai_contract::shapes::sources::SkillSeen;
use nyaaai_contract::shapes::thread::{CallEffect, KnownEntry, StepPart, Thread};

use crate::thread::entries::{known_entries, rewound_runs};

//////////////////////////////
//  Constants

const SKILL_KEY: &str = "skill:";

//////////////////////////////
//  Functions

/// The `resource` key of a skill's load, and of its item at the top.
pub fn skill_key(name: &str) -> String {
    format!("{SKILL_KEY}{name}")
}

fn forget(loaded: &mut Vec<String>, skill: &str) {
    loaded.retain(|held| held != skill);
}

fn loaded_effect(part: &StepPart) -> Option<&str> {
    let StepPart::Call(call) = part else {
        return None;
    };
    let result = call.result.as_ref()?;
    if result.is_error {
        return None;
    }
    let Some(CallEffect::Resource(effect)) = &call.effect else {
        return None;
    };
    effect.key.strip_prefix(SKILL_KEY)
}

/// Skills loaded and not dropped since, in the order of each one's last load.
/// A load in a rewound run counts for nothing, and so does a summary a rewind voids.
pub fn loaded_skills(thread: &Thread) -> Vec<String> {
    let rewound = rewound_runs(thread);
    let mut loaded: Vec<String> = Vec::new();
    for entry in known_entries(thread) {
        match entry {
            KnownEntry::Summary(summary) => {
                if summary
                    .covers
                    .affected_runs
                    .iter()
                    .any(|run| rewound.contains(run.as_str()))
                {
                    continue;
                }
                for skill in summary.dropped.iter().flatten() {
                    forget(&mut loaded, skill);
                }
            }
            KnownEntry::Step(step) => {
                if rewound.contains(step.run_id.as_str()) {
                    continue;
                }
                for part in &step.parts {
                    let Some(skill) = loaded_effect(part) else {
                        continue;
                    };
                    forget(&mut loaded, skill);
                    loaded.push(skill.to_owned());
                }
            }
            _ => {}
        }
    }
    loaded
}

/// The tokens since the skill's text last appeared, and the window; none when it is not loaded.
/// A load marks the request's size at that step, and a summary that keeps the skill puts it back
/// at the top. A load in a rewound run counts for nothing, and so does a summary a rewind voids.
pub fn skill_seen(thread: &Thread, name: &str, window: u64) -> Option<SkillSeen> {
    let rewound = rewound_runs(thread);
    let mut now = 0.0;
    let mut mark: Option<f64> = None;
    for entry in known_entries(thread) {
        match entry {
            KnownEntry::Summary(summary) => {
                if summary
                    .covers
                    .affected_runs
                    .iter()
                    .any(|run| rewound.contains(run.as_str()))
                {
                    continue;
                }
                if mark.is_none() {
                    continue;
                }
                mark = if summary
                    .dropped
                    .iter()
                    .flatten()
                    .any(|dropped| dropped == name)
                {
                    None
                } else {
                    Some(0.0)
                };
            }
            KnownEntry::Step(step) => {
                if rewound.contains(step.run_id.as_str()) {
                    continue;
                }
                if let Some(tokens) = &step.tokens {
                    now = tokens.input + tokens.output;
                }
                if step
                    .parts
                    .iter()
                    .any(|part| loaded_effect(part) == Some(name))
                {
                    mark = Some(now);
                }
            }
            _ => {}
        }
    }
    let mark = mark?;
    let after = round_half_up((now - mark).max(0.0));
    Some(SkillSeen {
        after: after as u64,
        window,
    })
}
