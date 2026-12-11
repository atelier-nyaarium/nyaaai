//! A pasted string to a place, and the files that say what a source holds.

use nyaaai_contract::json::{Object, Value, parse_json};
use nyaaai_contract::order::sorted_texts;
use nyaaai_contract::reminder::{collapsed_line, is_mode_name};
use nyaaai_contract::shapes::sources::{
    ListedPlugin, MarketPlugin, Marketplace, MatterValue, Pasted, PastedListed, PastedPlace,
    PastedRefused, Place, PlaceGithub, PlaceLocal, PlaceRefusal, PluginManifest, SkillHeader,
    SourceKind,
};
use nyaaai_contract::text::ascii_lower;

use crate::kinds::readers::{field_of, fields_of, text_field};
use crate::sources::front_matter::front_matter;

/// A place, or why there is none.
pub type Placed = Result<Place, PlaceRefusal>;

/// The front matter key that names a skill's agent modes: `a, b` or a list.
const MODE_KEY: &str = "agent-mode";

/// The front matter key that holds a skill's notice lines: a block or a list.
const NOTICE_KEY: &str = "sticky-notice";

pub const MARKETPLACE_FILE: &str = ".claude-plugin/marketplace.json";

pub const PLUGIN_FILE: &str = ".claude-plugin/plugin.json";

pub const SKILL_FILE: &str = "SKILL.md";

pub const SKILLS_FOLDER: &str = "skills";

const GITHUB: &str = "github.com";

const GITHUB_RAW: &str = "raw.githubusercontent.com";

const SHA_LENGTH: usize = 40;

/// The first a source's files make it is what it is.
const SOURCE_KINDS: [SourceKind; 3] = [
    SourceKind::Marketplace,
    SourceKind::Plugin,
    SourceKind::Skill,
];

/// URL schemes a repository is cloned over.
const CLONED_OVER: [&str; 4] = ["https", "http", "ssh", "git"];

fn is_name_char(char: char) -> bool {
    char.is_ascii_alphanumeric() || char == '-' || char == '_' || char == '.'
}

/// Letters, digits, `-`, `_` and `.`, and no name of dots alone.
fn is_name(text: &str) -> bool {
    if text.is_empty() || text == "." || text == ".." {
        return false;
    }
    text.chars().all(is_name_char)
}

/// A whole commit hash, in lowercase.
pub fn is_sha(text: &str) -> bool {
    if text.len() != SHA_LENGTH {
        return false;
    }
    text.chars()
        .all(|char| char.is_ascii_digit() || ('a'..='f').contains(&char))
}

/// `/` between parts, none empty. Undefined: it leaves its root.
pub fn inner_path(parts: &[&str]) -> Option<String> {
    let mut kept = Vec::new();
    for part in parts {
        if part.is_empty() || *part == "." {
            continue;
        }
        if *part == ".." {
            return None;
        }
        kept.push(*part);
    }
    Some(kept.join("/"))
}

fn without_git(repo: &str) -> &str {
    match repo.strip_suffix(".git") {
        Some(held) => held,
        None => repo,
    }
}

/// A ref that is a whole commit hash pins the commit.
fn pinned(owner: &str, repo: &str, ref_: Option<&str>, path: Option<&str>) -> Placed {
    if !is_name(owner) || !is_name(repo) {
        return Err(PlaceRefusal::NoRepository);
    }
    let mut held = PlaceGithub {
        owner: owner.to_owned(),
        repo: repo.to_owned(),
        ref_: None,
        sha: None,
        path: None,
    };
    if let Some(text) = ref_
        && !text.is_empty()
    {
        if is_sha(text) {
            held.sha = Some(text.to_owned());
        } else {
            held.ref_ = Some(text.to_owned());
        }
    }
    if let Some(text) = path
        && !text.is_empty()
    {
        held.path = Some(text.to_owned());
    }
    Ok(Place::Github(held))
}

/// The parts of a GitHub page or raw file path, after the host.
fn from_github_path(parts: &[&str], raw: bool) -> Placed {
    let owner = parts.first().copied();
    let name = parts.get(1).copied();
    let rest: &[&str] = if parts.len() > 2 { &parts[2..] } else { &[] };
    let (Some(owner), Some(name)) = (owner, name) else {
        return Err(PlaceRefusal::NoRepository);
    };
    let repo = without_git(name);
    if !raw && rest.is_empty() {
        return pinned(owner, repo, None, None);
    }
    // A page names `tree` or `blob` before its ref; a raw file does not.
    let (view, after): (&str, &[&str]) = if raw {
        ("blob", rest)
    } else {
        match rest.split_first() {
            Some((view, after)) => (*view, after),
            None => return Err(PlaceRefusal::Malformed),
        }
    };
    if view != "tree" && view != "blob" {
        return Err(PlaceRefusal::Malformed);
    }
    let (ref_, inner) = match after.split_first() {
        Some((ref_, inner)) => (*ref_, inner),
        None => return Err(PlaceRefusal::Malformed),
    };
    let folder = if view == "blob" {
        &inner[..inner.len().saturating_sub(1)]
    } else {
        inner
    };
    // A manifest's folder is not the source's.
    let root = if folder.last() == Some(&".claude-plugin") {
        &folder[..folder.len() - 1]
    } else {
        folder
    };
    match inner_path(root) {
        Some(path) => pinned(owner, repo, Some(ref_), Some(&path)),
        None => Err(PlaceRefusal::Outside),
    }
}

fn from_url(text: &str) -> Placed {
    let Some(start) = text.find("://") else {
        return Err(PlaceRefusal::Malformed);
    };
    let after = &text[start + "://".len()..];
    let mut end = after.len();
    for stop in ["?", "#"] {
        if let Some(at) = after.find(stop) {
            end = usize::min(end, at);
        }
    }
    let head = &after[..end];
    let mut split = head.split('/');
    let host = split.next().unwrap_or("");
    let parts: Vec<&str> = split.collect();
    let named = ascii_lower(match host.rsplit_once('@') {
        Some((_, after)) => after,
        None => host,
    });
    let kept: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    if named == GITHUB || named == format!("www.{GITHUB}") {
        return from_github_path(&kept, false);
    }
    if named == GITHUB_RAW {
        return from_github_path(&kept, true);
    }
    Err(PlaceRefusal::OtherHost)
}

/// `git@host:owner/repo.git`.
fn from_remote(text: &str) -> Placed {
    let Some(colon) = text.find(':') else {
        return Err(PlaceRefusal::OtherHost);
    };
    let at = text.find('@').map_or(0, |at| at + 1);
    if at > colon {
        return Err(PlaceRefusal::OtherHost);
    }
    let host = ascii_lower(&text[at..colon]);
    if host != GITHUB {
        return Err(PlaceRefusal::OtherHost);
    }
    let rest = &text[colon + 1..];
    let parts: Vec<&str> = rest.split('/').collect();
    let owner = parts.first().copied();
    let name = parts.get(1).copied();
    if owner.is_none() || name.is_none() || parts.len() > 2 {
        return Err(PlaceRefusal::NoRepository);
    }
    let (Some(owner), Some(name)) = (owner, name) else {
        return Err(PlaceRefusal::NoRepository);
    };
    pinned(owner, without_git(name), None, None)
}

fn is_local(text: &str) -> bool {
    if text.starts_with('/') || text.starts_with('~') || text.starts_with('\\') {
        return true;
    }
    if text.starts_with("./") || text.starts_with("../") || text == "." || text == ".." {
        return true;
    }
    if text.starts_with(".\\") || text.starts_with("..\\") {
        return true;
    }
    // A drive.
    let bytes = text.as_bytes();
    bytes.len() >= 3
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
        && text.chars().next().is_some_and(is_name_char)
}

/// `owner/repo`, with `@ref` or `#ref`.
fn from_short(text: &str) -> Placed {
    let mut cut = text.len();
    for mark in ["@", "#"] {
        if let Some(at) = text.find(mark) {
            cut = usize::min(cut, at);
        }
    }
    let head = &text[..cut];
    let parts: Vec<&str> = head.split('/').collect();
    let (owner, repo) = (parts.first().copied(), parts.get(1).copied());
    if parts.len() != 2 || owner.is_none() || repo.is_none() {
        return Err(PlaceRefusal::Malformed);
    }
    let (Some(owner), Some(repo)) = (owner, repo) else {
        return Err(PlaceRefusal::Malformed);
    };
    if !is_name(owner) || !is_name(repo) {
        return Err(PlaceRefusal::Malformed);
    }
    let ref_ = if cut < text.len() {
        &text[cut + 1..]
    } else {
        ""
    };
    if cut < text.len() && ref_.is_empty() {
        return Err(PlaceRefusal::Malformed);
    }
    pinned(owner, repo, Some(ref_), None)
}

fn is_blank(char: char) -> bool {
    char == ' ' || char == '\t' || char == '\n' || char == '\r'
}

fn has_space(text: &str) -> bool {
    text.chars().any(is_blank)
}

fn unpadded(text: &str) -> &str {
    let start = text
        .char_indices()
        .find(|(_, char)| !is_blank(*char))
        .map_or(text.len(), |(at, _)| at);
    let end = text
        .char_indices()
        .rev()
        .find(|(_, char)| !is_blank(*char))
        .map_or(start, |(at, char)| at + char.len_utf8());
    &text[start..end]
}

/// What a pasted string names. A local path is taken as written.
pub fn parse_source(pasted: &str) -> Pasted {
    let text = unpadded(pasted);
    let refused = |reason: PlaceRefusal| Pasted::Refused(PastedRefused { reason });
    let placed = |found: Placed| match found {
        Ok(place) => Pasted::Place(PastedPlace { place }),
        Err(reason) => refused(reason),
    };
    if text.is_empty() {
        return refused(PlaceRefusal::Empty);
    }
    if is_local(text) {
        return Pasted::Place(PastedPlace {
            place: Place::Local(PlaceLocal {
                path: text.to_owned(),
            }),
        });
    }
    if has_space(text) {
        return refused(PlaceRefusal::Malformed);
    }
    if let Some(start) = text.find("://") {
        let scheme = ascii_lower(&text[..start]);
        return if CLONED_OVER.contains(&scheme.as_str()) {
            placed(from_url(text))
        } else {
            refused(PlaceRefusal::OtherHost)
        };
    }
    if text.starts_with("git@") && text.contains(':') {
        return placed(from_remote(text));
    }
    let head = text.split('/').next().unwrap_or("");
    let named = ascii_lower(head);
    if named == GITHUB || named == format!("www.{GITHUB}") {
        return placed(from_url(&format!("https://{text}")));
    }
    if !text.contains('/')
        && let Some(at) = text.find('@')
        && at > 0
    {
        let plugin = &text[..at];
        let marketplace = &text[at + 1..];
        return if is_name(plugin) && is_name(marketplace) {
            Pasted::Listed(PastedListed {
                listed: ListedPlugin {
                    plugin: plugin.to_owned(),
                    marketplace: marketplace.to_owned(),
                },
            })
        } else {
            refused(PlaceRefusal::Malformed)
        };
    }
    placed(from_short(text))
}

/// A folder under a place. Undefined: it leaves the place.
fn within(at: &Place, relative: &str) -> Option<Place> {
    let replaced = relative.replace('\\', "/");
    let parts: Vec<&str> = replaced.split('/').collect();
    let inner = inner_path(&parts)?;
    if inner.is_empty() {
        return Some(at.clone());
    }
    match at {
        Place::Local(held) => {
            let base = held
                .path
                .strip_suffix('/')
                .or_else(|| held.path.strip_suffix('\\'))
                .unwrap_or(&held.path);
            Some(Place::Local(PlaceLocal {
                path: format!("{base}/{inner}"),
            }))
        }
        Place::Github(held) => {
            let path = match &held.path {
                Some(path) => format!("{path}/{inner}"),
                None => inner,
            };
            Some(Place::Github(PlaceGithub {
                owner: held.owner.clone(),
                repo: held.repo.clone(),
                ref_: held.ref_.clone(),
                sha: held.sha.clone(),
                path: Some(path),
            }))
        }
    }
}

/// A git URL of GitHub's, with the entry's own `ref`, `sha` and `path`.
fn from_git(entry: &Object) -> Placed {
    let Some(url) = text_field(entry, "url") else {
        return Err(PlaceRefusal::Malformed);
    };
    let base = if url.starts_with("git@") {
        from_remote(url)
    } else if url.contains("://") {
        from_url(url)
    } else {
        return Err(PlaceRefusal::Malformed);
    };
    let (owner, repo, base_ref) = match &base {
        Ok(Place::Github(held)) => (held.owner.clone(), held.repo.clone(), held.ref_.clone()),
        _ => return base,
    };
    let path = text_field(entry, "path");
    let inner = match path {
        None => Some(String::new()),
        Some(path) => inner_path(&path.split('/').collect::<Vec<_>>()),
    };
    let Some(inner) = inner else {
        return Err(PlaceRefusal::Outside);
    };
    pinned(
        &owner,
        &repo,
        text_field(entry, "sha")
            .or_else(|| text_field(entry, "ref"))
            .or(base_ref.as_deref()),
        Some(&inner),
    )
}

/// One listed plugin's `source`.
fn source_place(source: Option<&Value>, at: &Place, root: &str) -> Placed {
    if let Some(text) = source.and_then(Value::as_str) {
        return within(at, &format!("{root}/{text}")).ok_or(PlaceRefusal::Outside);
    }
    let Some(entry) = source.and_then(fields_of) else {
        return Err(PlaceRefusal::Malformed);
    };
    match text_field(entry, "source") {
        Some("github") => {
            let repo = text_field(entry, "repo").unwrap_or("");
            let parts: Vec<&str> = repo.split('/').collect();
            let owner = parts.first().copied();
            let name = parts.get(1).copied();
            let rest: &[&str] = if parts.len() > 2 { &parts[2..] } else { &[] };
            let (Some(owner), Some(name)) = (owner, name) else {
                return Err(PlaceRefusal::NoRepository);
            };
            if !rest.is_empty() {
                return Err(PlaceRefusal::NoRepository);
            }
            pinned(
                owner,
                name,
                text_field(entry, "sha").or_else(|| text_field(entry, "ref")),
                None,
            )
        }
        Some("url" | "git-subdir") => from_git(entry),
        None => Err(PlaceRefusal::Malformed),
        _ => Err(PlaceRefusal::Unsupported),
    }
}

/// An author as text: a name, or an object's `name`.
fn name_of(value: Option<&Value>) -> Option<String> {
    if let Some(text) = value.and_then(Value::as_str) {
        return Some(text.to_owned());
    }
    let fields = value.and_then(fields_of)?;
    text_field(fields, "name").map(str::to_owned)
}

/// The skills a listed plugin names, by folder under `skills`.
/// `None`: it names none. `Some(Err)` means a list this does not read, or a skill kept elsewhere.
fn listed_skills(value: Option<&Value>) -> Option<Result<Vec<String>, ()>> {
    let value = value?;
    if value.is_null() {
        return None;
    }
    let Some(items) = value.as_array() else {
        return Some(Err(()));
    };
    let mut names: Vec<String> = Vec::new();
    for item in items {
        let inner = item
            .as_str()
            .map(|text| inner_path(&text.split('/').collect::<Vec<_>>()));
        let joined = inner.flatten().unwrap_or_default();
        let parts: Vec<&str> = joined.split('/').collect();
        let folder = parts.first().copied();
        let name = parts.get(1).copied();
        if folder != Some(SKILLS_FOLDER) || name.is_none() || parts.len() > 2 {
            return Some(Err(()));
        }
        if let Some(name) = name
            && !names.iter().any(|held| held.as_str() == name)
        {
            names.push(name.to_owned());
        }
    }
    Some(Ok(names))
}

/// A marketplace file read at `at`. Undefined: not one.
pub fn read_marketplace(text: &str, at: &Place) -> Option<Marketplace> {
    let parsed = parse_json(text)?;
    let file = fields_of(&parsed)?;
    let name = text_field(file, "name")?;
    let listed = field_of(file, "plugins")?.as_array()?;
    if name.is_empty() {
        return None;
    }
    let root = field_of(file, "metadata")
        .and_then(fields_of)
        .and_then(|metadata| text_field(metadata, "pluginRoot"))
        .unwrap_or("");
    let mut plugins = Vec::new();
    for item in listed {
        let entry = fields_of(item);
        let plugin = entry.and_then(|entry| text_field(entry, "name"));
        let (Some(entry), Some(plugin)) = (entry, plugin) else {
            return None;
        };
        if plugin.is_empty() {
            return None;
        }
        let placed = source_place(field_of(entry, "source"), at, root);
        let skills = listed_skills(field_of(entry, "skills"));
        let (place, refused) = match &skills {
            Some(Err(())) => (None, Some(PlaceRefusal::Unsupported)),
            _ => match &placed {
                Ok(place) => (Some(place.clone()), None),
                Err(refused) => (None, Some(*refused)),
            },
        };
        let skills = match (&skills, &place) {
            (Some(Ok(names)), Some(_)) => Some(names.clone()),
            _ => None,
        };
        plugins.push(MarketPlugin {
            name: plugin.to_owned(),
            description: text_field(entry, "description").map(str::to_owned),
            place,
            skills,
            refused,
        });
    }
    Some(Marketplace {
        name: name.to_owned(),
        owner: name_of(field_of(file, "owner")).unwrap_or_default(),
        description: text_field(file, "description").map(str::to_owned),
        plugins,
    })
}

/// Undefined: not a plugin file.
pub fn read_plugin(text: &str) -> Option<PluginManifest> {
    let parsed = parse_json(text)?;
    let file = fields_of(&parsed)?;
    let name = text_field(file, "name")?;
    if name.is_empty() {
        return None;
    }
    Some(PluginManifest {
        name: name.to_owned(),
        version: text_field(file, "version").map(str::to_owned),
        description: text_field(file, "description").map(str::to_owned),
        author: name_of(field_of(file, "author")),
    })
}

/// A skill file's header and the text under it. Undefined: front matter that cannot be read.
pub fn read_skill(text: &str) -> Option<(SkillHeader, String)> {
    let matter = front_matter(text)?;
    let field = |key: &str| match matter.fields.get(key) {
        Some(MatterValue::Text(value)) if !value.is_empty() => Some(value.clone()),
        _ => None,
    };
    let listed = |key: &str, split: char| -> Vec<String> {
        let items: Vec<&str> = match matter.fields.get(key) {
            Some(MatterValue::Text(value)) => value.split(split).collect(),
            Some(MatterValue::List(items)) => items.iter().map(String::as_str).collect(),
            None => Vec::new(),
        };
        items
            .into_iter()
            .map(collapsed_line)
            .filter(|item| !item.is_empty())
            .collect()
    };
    let mut modes: Vec<String> = Vec::new();
    for mode in listed(MODE_KEY, ',') {
        if is_mode_name(&mode) && !modes.contains(&mode) {
            modes.push(mode);
        }
    }
    let header = SkillHeader {
        name: field("name"),
        description: field("description"),
        modes: moded(Some(modes)),
        notice: moded(Some(listed(NOTICE_KEY, '\n'))),
    };
    Some((header, matter.body))
}

/// A skill's modes or its notice, left out when empty.
pub fn moded(items: Option<Vec<String>>) -> Option<Vec<String>> {
    items.filter(|held| !held.is_empty())
}

/// Whether the files at a source's root make it that kind.
pub fn holds_kind(files: &[String], what: SourceKind) -> bool {
    match what {
        SourceKind::Marketplace => files.iter().any(|file| file.as_str() == MARKETPLACE_FILE),
        SourceKind::Plugin => {
            files.iter().any(|file| file.as_str() == PLUGIN_FILE)
                || !skill_folders(files).is_empty()
        }
        SourceKind::Skill => files.iter().any(|file| file.as_str() == SKILL_FILE),
    }
}

/// What a source is, by the files at its root.
pub fn kind_of(files: &[String]) -> Option<SourceKind> {
    SOURCE_KINDS
        .into_iter()
        .find(|what| holds_kind(files, *what))
}

/// A plugin's skills by folder name, sorted.
pub fn skill_folders(files: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    for file in files {
        let parts: Vec<&str> = file.split('/').collect();
        if parts.len() == 3
            && parts[0] == SKILLS_FOLDER
            && parts[2] == SKILL_FILE
            && let Some(name) = parts.get(1)
        {
            names.push((*name).to_owned());
        }
    }
    sorted_texts(&names)
}
