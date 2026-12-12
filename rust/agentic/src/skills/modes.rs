//! Agent modes.

use nyaaai_contract::order::{compare_text, sorted_texts};
use nyaaai_contract::shapes::conversation::AgentMode;
use nyaaai_contract::shapes::reminder::PinnedItem;
use nyaaai_contract::shapes::sources::HeldSkill;

use super::loaded::skill_key;
use super::pack::{HeldTextPort, skill_text};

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

/// Builds the ordered mode.
/// Unreadable skills add nothing.
pub async fn mode_of(name: &str, skills: &[HeldSkill], text: &HeldTextPort) -> AgentMode {
    let mut mode = AgentMode {
        name: name.to_owned(),
        lines: Vec::new(),
        kept: Vec::new(),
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
        mode.kept.push(PinnedItem {
            key: skill_key(&skill.name),
            lines: vec![read],
            skill: None,
        });
        mode.lines.extend(skill.notice.iter().flatten().cloned());
    }
    mode
}
