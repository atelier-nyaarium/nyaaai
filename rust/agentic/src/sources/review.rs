//! What held content would do, read for the person who approves it.

use nyaaai_contract::json::{Object, parse_json};
use nyaaai_contract::order::sorted_texts;
use nyaaai_contract::shapes::sources::{
    Place, Review, ReviewRefusal, SkillReview, SourceKind, StoreCaps,
};
use nyaaai_contract::text::{strict_utf8, trim_text};
use nyaaai_process::folder::Folder;

use crate::kinds::readers::{field_of, fields_of};
use crate::sources::parse::{
    MARKETPLACE_FILE, PLUGIN_FILE, SKILL_FILE, moded, read_marketplace, read_plugin, read_skill,
    skill_folders,
};
use crate::sources::store::{held_now, size_of};

/// A review, or why there is none.
pub type Reviewed = Result<Review, ReviewRefusal>;

/// A plugin's parts nothing loads, by its manifest's key and the file or folder each sits in by default.
const NOT_LOADED: [(&str, Option<&str>); 10] = [
    ("agents", Some("agents/")),
    ("commands", Some("commands/")),
    ("hooks", Some("hooks/")),
    ("lspServers", Some(".lsp.json")),
    ("mcpServers", Some(".mcp.json")),
    ("monitors", Some("monitors/")),
    ("outputStyles", Some("output-styles/")),
    // Skills outside `skills/`, which the manifest alone names.
    ("skills", None),
    ("themes", Some("themes/")),
    ("workflows", None),
];

/// Manifest keys under `experimental`.
const EXPERIMENTAL: [&str; 2] = ["monitors", "themes"];

/// Opens a command a skill's text asks to be run.
const COMMAND_OPEN: &str = "!`";

const FENCE: &str = "```";

/// Opens a fence whose lines are run.
const COMMAND_FENCE: &str = "```!";

/// Each `` !`command` `` of a line. The `!` starts the line or follows a space.
fn inline_commands(line: &str, commands: &mut Vec<String>) {
    let mut from = 0;
    loop {
        let Some(open) = line[from..].find(COMMAND_OPEN).map(|at| at + from) else {
            return;
        };
        let start = open + COMMAND_OPEN.len();
        let Some(close) = line[start..].find('`').map(|at| at + start) else {
            return;
        };
        let led =
            open == 0 || line.as_bytes()[open - 1] == b' ' || line.as_bytes()[open - 1] == b'\t';
        if led && !trim_text(&line[start..close]).is_empty() {
            commands.push(line[start..close].to_owned());
        }
        from = if led { close + 1 } else { start };
    }
}

/// Each command of a skill's text, in order: inline, and a line of a fence opened with `!`.
pub fn skill_commands(text: &str) -> Vec<String> {
    let mut commands = Vec::new();
    let mut fenced = false;
    for raw in text.split('\n') {
        let line = trim_text(raw);
        if fenced {
            if line.starts_with(FENCE) {
                fenced = false;
            } else if !line.is_empty() {
                commands.push(line.to_owned());
            }
        } else if line.starts_with(COMMAND_FENCE) {
            fenced = true;
        } else {
            inline_commands(raw, &mut commands);
        }
    }
    commands
}

fn skill_of(folder: &str, name: &str, files: &[String], text: Option<String>) -> SkillReview {
    let read = text.and_then(|text| read_skill(&text));
    let under = if folder.is_empty() {
        String::new()
    } else {
        format!("skills/{folder}/")
    };
    let own: Vec<String> = files
        .iter()
        .filter(|file| file.starts_with(&under))
        .map(|file| file[under.len()..].to_owned())
        .collect();
    let Some(read) = read else {
        return SkillReview {
            folder: folder.to_owned(),
            name: name.to_owned(),
            description: None,
            modes: None,
            notice: None,
            files: own,
            commands: Vec::new(),
            unreadable: Some(()),
        };
    };
    SkillReview {
        folder: folder.to_owned(),
        name: read.0.name.unwrap_or_else(|| name.to_owned()),
        description: read.0.description,
        modes: moded(read.0.modes),
        notice: moded(read.0.notice),
        files: own,
        commands: skill_commands(&read.1),
        unreadable: None,
    }
}

/// A plugin's parts nothing loads: those its files hold, and those its manifest names.
fn not_loaded(files: &[String], manifest: Option<&str>) -> Vec<String> {
    let parsed = manifest.and_then(parse_json);
    let named: Option<&Object> = parsed.as_ref().and_then(fields_of);
    let trial = named
        .and_then(|fields| field_of(fields, "experimental"))
        .and_then(fields_of);
    let parts: Vec<String> = NOT_LOADED
        .iter()
        .filter(|(part, at)| {
            if named.is_some_and(|fields| field_of(fields, part).is_some()) {
                return true;
            }
            if EXPERIMENTAL.contains(part)
                && trial.is_some_and(|fields| field_of(fields, part).is_some())
            {
                return true;
            }
            let Some(at) = at else {
                return false;
            };
            files.iter().any(|file| {
                if at.ends_with('/') {
                    file.starts_with(at)
                } else {
                    file == at
                }
            })
        })
        .map(|(part, _)| (*part).to_owned())
        .collect();
    sorted_texts(&parts)
}

async fn held_text(
    store: &dyn Folder,
    hash: &str,
    files: &[String],
    file: &str,
    max_bytes: usize,
) -> Option<String> {
    if !files.iter().any(|held| held == file) {
        return None;
    }
    let bytes = store.read(&format!("{hash}/{file}"), max_bytes).ok()?;
    strict_utf8(&bytes).map(str::to_owned)
}

/// Reads held content. `at` places a marketplace's listed plugins.
/// `name` names a skill whose header has none.
pub async fn review(
    store: &dyn Folder,
    hash: &str,
    what: SourceKind,
    at: &Place,
    name: &str,
    caps: &StoreCaps,
) -> Reviewed {
    let Some(held) = held_now(store, hash, caps) else {
        return Err(ReviewRefusal::Missing);
    };
    if held.hash != hash {
        return Err(ReviewRefusal::Changed);
    }
    let base = || Review {
        what,
        hash: hash.to_owned(),
        marketplace: None,
        plugin: None,
        skills: Vec::new(),
        not_loaded: Vec::new(),
    };
    if what == SourceKind::Marketplace {
        let listing = held_text(
            store,
            hash,
            &held.files,
            MARKETPLACE_FILE,
            size_of(caps.file_bytes),
        )
        .await;
        let marketplace = listing.and_then(|text| read_marketplace(&text, at));
        return match marketplace {
            None => Err(ReviewRefusal::Unreadable),
            Some(marketplace) => {
                let mut review = base();
                review.marketplace = Some(marketplace);
                Ok(review)
            }
        };
    }
    if what == SourceKind::Skill {
        let text = held_text(
            store,
            hash,
            &held.files,
            SKILL_FILE,
            size_of(caps.file_bytes),
        )
        .await;
        let mut review = base();
        review.skills = vec![skill_of("", name, &held.files, text)];
        return Ok(review);
    }
    let manifest = held_text(
        store,
        hash,
        &held.files,
        PLUGIN_FILE,
        size_of(caps.file_bytes),
    )
    .await;
    let plugin = manifest.as_deref().and_then(read_plugin);
    if manifest.is_some() && plugin.is_none() {
        return Err(ReviewRefusal::Unreadable);
    }
    let mut skills = Vec::new();
    for folder in skill_folders(&held.files) {
        let file = format!("skills/{folder}/{SKILL_FILE}");
        let text = held_text(store, hash, &held.files, &file, size_of(caps.file_bytes)).await;
        skills.push(skill_of(&folder, &folder, &held.files, text));
    }
    let mut review = base();
    review.plugin = plugin;
    review.skills = skills;
    review.not_loaded = not_loaded(&held.files, manifest.as_deref());
    Ok(review)
}
