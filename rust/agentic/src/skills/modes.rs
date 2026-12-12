//! Agent modes.

use nyaaai_contract::order::{compare_text, sorted_texts};
use nyaaai_contract::shapes::conversation::AgentMode;
use nyaaai_contract::shapes::reminder::PinnedItem;
use nyaaai_contract::shapes::sources::HeldSkill;

use super::loaded::skill_key;
use super::pack::{HeldTextPort, skill_text};

////////////////////////////////
//  Interfaces & Types

/// Mode conversation options.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeParts {
    pub mode: AgentMode,
    /// Mode skills stay pinned.
    pub kept: Vec<PinnedItem>,
    pub skills: Vec<String>,
}

////////////////////////////////
//  Functions

/// Sorted mode names.
pub fn agent_modes(skills: &[HeldSkill]) -> Vec<String> {
    let mut named: Vec<String> = Vec::new();
    for mode in skills.iter().flat_map(|skill| skill.modes.iter().flatten()) {
        if !named.contains(mode) {
            named.push(mode.clone());
        }
    }
    sorted_texts(&named)
}

/// Builds ordered mode parts.
/// Unreadable skills add nothing.
pub async fn mode_of(name: &str, skills: &[HeldSkill], text: &HeldTextPort) -> ModeParts {
    let mut parts = ModeParts {
        mode: AgentMode {
            name: name.to_owned(),
            lines: Vec::new(),
        },
        kept: Vec::new(),
        skills: Vec::new(),
    };
    let mut joined: Vec<&HeldSkill> = skills
        .iter()
        .filter(|skill| skill.modes.iter().flatten().any(|mode| mode == name))
        .collect();
    joined.sort_by(|left, right| compare_text(&left.name, &right.name));
    for skill in joined {
        let Some(read) = skill_text(text, skill).await else {
            continue;
        };
        parts.kept.push(PinnedItem {
            key: skill_key(&skill.name),
            lines: vec![read],
            skill: None,
        });
        parts.skills.push(skill.name.clone());
        parts
            .mode
            .lines
            .extend(skill.notice.iter().flatten().cloned());
    }
    parts
}

/// Mode skills come first.
pub fn mode_top(kept: &[PinnedItem], loaded: &[PinnedItem]) -> Vec<PinnedItem> {
    let free = loaded
        .iter()
        .filter(|item| !kept.iter().any(|held| held.key == item.key));
    kept.iter().chain(free).cloned().collect()
}
