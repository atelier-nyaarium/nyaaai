//! Generated from schema/sources.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Record, Value};
use crate::shape::{self, Path, Refused, Shape};

#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Local(PlaceLocal),
    Github(PlaceGithub),
}

impl Place {
    pub const TAGS: &[&str] = &["local", "github"];
}

impl Shape for Place {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "local" => PlaceLocal::decode_at(value, at).map(Self::Local),
            "github" => PlaceGithub::decode_at(value, at).map(Self::Github),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Local(held) => held.encode(),
            Self::Github(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaceLocal {
    pub path: String,
}

impl Shape for PlaceLocal {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "local")
        })?;
        let path = shape::required(object, "path", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { path })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("local"));
        object.insert("path", Value::from(self.path.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaceGithub {
    pub owner: String,
    pub repo: String,
    pub ref_: Option<String>,
    pub sha: Option<String>,
    pub path: Option<String>,
}

impl Shape for PlaceGithub {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "github")
        })?;
        let owner = shape::required(object, "owner", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let repo = shape::required(object, "repo", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let ref_ = shape::optional(object, "ref", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let sha = shape::optional(object, "sha", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let path = shape::optional(object, "path", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self {
            owner,
            repo,
            ref_,
            sha,
            path,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("github"));
        object.insert("owner", Value::from(self.owner.as_str()));
        object.insert("repo", Value::from(self.repo.as_str()));
        if let Some(held) = &self.ref_ {
            object.insert("ref", Value::from(held.as_str()));
        }
        if let Some(held) = &self.sha {
            object.insert("sha", Value::from(held.as_str()));
        }
        if let Some(held) = &self.path {
            object.insert("path", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaceRefusal {
    Empty,
    OtherHost,
    NoRepository,
    Outside,
    Unsupported,
    Malformed,
}

impl PlaceRefusal {
    pub const ALL: [Self; 6] = [
        Self::Empty,
        Self::OtherHost,
        Self::NoRepository,
        Self::Outside,
        Self::Unsupported,
        Self::Malformed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::OtherHost => "otherHost",
            Self::NoRepository => "noRepository",
            Self::Outside => "outside",
            Self::Unsupported => "unsupported",
            Self::Malformed => "malformed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for PlaceRefusal {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        value
            .as_str()
            .and_then(Self::parse)
            .ok_or_else(|| shape::refused(at, "not one of the values"))
    }

    fn encode(&self) -> Value {
        Value::from(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListedPlugin {
    pub plugin: String,
    pub marketplace: String,
}

impl Shape for ListedPlugin {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let plugin = shape::required(object, "plugin", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let marketplace = shape::required(object, "marketplace", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self {
            plugin,
            marketplace,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("plugin", Value::from(self.plugin.as_str()));
        object.insert("marketplace", Value::from(self.marketplace.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pasted {
    Place(PastedPlace),
    Listed(PastedListed),
    Refused(PastedRefused),
}

impl Pasted {
    pub const TAGS: &[&str] = &["place", "listed", "refused"];
}

impl Shape for Pasted {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "place" => PastedPlace::decode_at(value, at).map(Self::Place),
            "listed" => PastedListed::decode_at(value, at).map(Self::Listed),
            "refused" => PastedRefused::decode_at(value, at).map(Self::Refused),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Place(held) => held.encode(),
            Self::Listed(held) => held.encode(),
            Self::Refused(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PastedPlace {
    pub place: Place,
}

impl Shape for PastedPlace {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "place")
        })?;
        let place = shape::required(object, "place", at, Place::decode_at)?;
        Ok(Self { place })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("place"));
        object.insert("place", self.place.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PastedListed {
    pub listed: ListedPlugin,
}

impl Shape for PastedListed {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "listed")
        })?;
        let listed = shape::required(object, "listed", at, ListedPlugin::decode_at)?;
        Ok(Self { listed })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("listed"));
        object.insert("listed", self.listed.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PastedRefused {
    pub reason: PlaceRefusal,
}

impl Shape for PastedRefused {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "refused")
        })?;
        let reason = shape::required(object, "reason", at, PlaceRefusal::decode_at)?;
        Ok(Self { reason })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("refused"));
        object.insert("reason", self.reason.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Marketplace,
    Plugin,
    Skill,
}

impl SourceKind {
    pub const ALL: [Self; 3] = [Self::Marketplace, Self::Plugin, Self::Skill];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Marketplace => "marketplace",
            Self::Plugin => "plugin",
            Self::Skill => "skill",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for SourceKind {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        value
            .as_str()
            .and_then(Self::parse)
            .ok_or_else(|| shape::refused(at, "not one of the values"))
    }

    fn encode(&self) -> Value {
        Value::from(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MarketPlugin {
    pub name: String,
    pub description: Option<String>,
    pub place: Option<Place>,
    pub skills: Option<Vec<String>>,
    pub refused: Option<PlaceRefusal>,
}

impl Shape for MarketPlugin {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let name = shape::required(object, "name", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let description = shape::optional(object, "description", at, shape::text)?;
        let place = shape::optional(object, "place", at, Place::decode_at)?;
        let skills = shape::optional(object, "skills", at, |value, at| {
            shape::list(value, at, |value, at| {
                shape::text_within(value, at, Some(1), None)
            })
        })?;
        let refused = shape::optional(object, "refused", at, PlaceRefusal::decode_at)?;
        Ok(Self {
            name,
            description,
            place,
            skills,
            refused,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("name", Value::from(self.name.as_str()));
        if let Some(held) = &self.description {
            object.insert("description", Value::from(held.as_str()));
        }
        if let Some(held) = &self.place {
            object.insert("place", held.encode());
        }
        if let Some(held) = &self.skills {
            object.insert(
                "skills",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        if let Some(held) = &self.refused {
            object.insert("refused", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Marketplace {
    pub name: String,
    pub owner: String,
    pub description: Option<String>,
    pub plugins: Vec<MarketPlugin>,
}

impl Shape for Marketplace {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let name = shape::required(object, "name", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let owner = shape::required(object, "owner", at, shape::text)?;
        let description = shape::optional(object, "description", at, shape::text)?;
        let plugins = shape::required(object, "plugins", at, |value, at| {
            shape::list(value, at, MarketPlugin::decode_at)
        })?;
        Ok(Self {
            name,
            owner,
            description,
            plugins,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("name", Value::from(self.name.as_str()));
        object.insert("owner", Value::from(self.owner.as_str()));
        if let Some(held) = &self.description {
            object.insert("description", Value::from(held.as_str()));
        }
        object.insert(
            "plugins",
            Value::Array(self.plugins.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PluginManifest {
    pub name: String,
    pub version: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
}

impl Shape for PluginManifest {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let name = shape::required(object, "name", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let version = shape::optional(object, "version", at, shape::text)?;
        let description = shape::optional(object, "description", at, shape::text)?;
        let author = shape::optional(object, "author", at, shape::text)?;
        Ok(Self {
            name,
            version,
            description,
            author,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("name", Value::from(self.name.as_str()));
        if let Some(held) = &self.version {
            object.insert("version", Value::from(held.as_str()));
        }
        if let Some(held) = &self.description {
            object.insert("description", Value::from(held.as_str()));
        }
        if let Some(held) = &self.author {
            object.insert("author", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkillHeader {
    pub name: Option<String>,
    pub description: Option<String>,
    pub modes: Option<Vec<String>>,
    pub notice: Option<Vec<String>>,
}

impl Shape for SkillHeader {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let name = shape::optional(object, "name", at, shape::text)?;
        let description = shape::optional(object, "description", at, shape::text)?;
        let modes = shape::optional(object, "modes", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let notice = shape::optional(object, "notice", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        Ok(Self {
            name,
            description,
            modes,
            notice,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        if let Some(held) = &self.name {
            object.insert("name", Value::from(held.as_str()));
        }
        if let Some(held) = &self.description {
            object.insert("description", Value::from(held.as_str()));
        }
        if let Some(held) = &self.modes {
            object.insert(
                "modes",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        if let Some(held) = &self.notice {
            object.insert(
                "notice",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MatterValue {
    Text(String),
    List(Vec<String>),
}

impl Shape for MatterValue {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        if let Ok(held) = shape::text(value, at) {
            return Ok(Self::Text(held));
        }
        if let Ok(held) = shape::list(value, at, shape::text) {
            return Ok(Self::List(held));
        }
        Err(shape::refused(at, "no branch matches"))
    }

    fn encode(&self) -> Value {
        match self {
            Self::Text(held) => Value::from(held.as_str()),
            Self::List(held) => {
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrontMatter {
    pub fields: Record<MatterValue>,
    pub body: String,
}

impl Shape for FrontMatter {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let fields = shape::required(object, "fields", at, |value, at| {
            shape::record(value, at, MatterValue::decode_at)
        })?;
        let body = shape::required(object, "body", at, shape::text)?;
        Ok(Self { fields, body })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert(
            "fields",
            shape::record_value(&self.fields, |held| held.encode()),
        );
        object.insert("body", Value::from(self.body.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Author {
    Marketplace(AuthorMarketplace),
    Owner(AuthorOwner),
}

impl Author {
    pub const TAGS: &[&str] = &["marketplace", "owner"];
}

impl Shape for Author {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "marketplace" => AuthorMarketplace::decode_at(value, at).map(Self::Marketplace),
            "owner" => AuthorOwner::decode_at(value, at).map(Self::Owner),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Marketplace(held) => held.encode(),
            Self::Owner(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuthorMarketplace {
    pub id: String,
}

impl Shape for AuthorMarketplace {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "marketplace")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("marketplace"));
        object.insert("id", Value::from(self.id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuthorOwner {
    pub owner: String,
}

impl Shape for AuthorOwner {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "owner")
        })?;
        let owner = shape::required(object, "owner", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { owner })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("owner"));
        object.insert("owner", Value::from(self.owner.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeldContent {
    pub hash: String,
    pub sha: Option<String>,
    pub fetched_ms: u64,
    pub approved: Option<()>,
}

impl Shape for HeldContent {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let hash = shape::required(object, "hash", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let sha = shape::optional(object, "sha", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let fetched_ms = shape::required(object, "fetchedMs", at, shape::natural)?;
        let approved = shape::optional(object, "approved", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            hash,
            sha,
            fetched_ms,
            approved,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("hash", Value::from(self.hash.as_str()));
        if let Some(held) = &self.sha {
            object.insert("sha", Value::from(held.as_str()));
        }
        object.insert("fetchedMs", Value::Number(self.fetched_ms as f64));
        if self.approved.is_some() {
            object.insert("approved", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LockedSource {
    pub id: String,
    pub what: SourceKind,
    pub name: String,
    pub place: Place,
    pub from: Option<String>,
    pub skills: Option<Vec<String>>,
    pub auto_update: Option<()>,
    pub held: Vec<HeldContent>,
    pub current: Option<String>,
}

impl Shape for LockedSource {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let what = shape::required(object, "what", at, SourceKind::decode_at)?;
        let name = shape::required(object, "name", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let place = shape::required(object, "place", at, Place::decode_at)?;
        let from = shape::optional(object, "from", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let skills = shape::optional(object, "skills", at, |value, at| {
            shape::list(value, at, |value, at| {
                shape::text_within(value, at, Some(1), None)
            })
        })?;
        let auto_update = shape::optional(object, "autoUpdate", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let held_field = shape::required(object, "held", at, |value, at| {
            shape::list(value, at, HeldContent::decode_at)
        })?;
        let current = shape::optional(object, "current", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self {
            id,
            what,
            name,
            place,
            from,
            skills,
            auto_update,
            held: held_field,
            current,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("what", self.what.encode());
        object.insert("name", Value::from(self.name.as_str()));
        object.insert("place", self.place.encode());
        if let Some(held) = &self.from {
            object.insert("from", Value::from(held.as_str()));
        }
        if let Some(held) = &self.skills {
            object.insert(
                "skills",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        if self.auto_update.is_some() {
            object.insert("autoUpdate", Value::Bool(true));
        }
        object.insert(
            "held",
            Value::Array(self.held.iter().map(|held| held.encode()).collect()),
        );
        if let Some(held) = &self.current {
            object.insert("current", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lock {
    pub sources: Vec<LockedSource>,
    pub trusted: Vec<Author>,
}

impl Shape for Lock {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "version", at, |value, at| {
            shape::is_number(value, at, 1.0)
        })?;
        let sources = shape::required(object, "sources", at, |value, at| {
            shape::list(value, at, LockedSource::decode_at)
        })?;
        let trusted = shape::required(object, "trusted", at, |value, at| {
            shape::list(value, at, Author::decode_at)
        })?;
        Ok(Self { sources, trusted })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("version", Value::Number(1.0));
        object.insert(
            "sources",
            Value::Array(self.sources.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "trusted",
            Value::Array(self.trusted.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LockRefusal {
    Exists,
    Missing,
    UnknownHash,
    Unapproved,
    NoAuthor,
    Invalid,
}

impl LockRefusal {
    pub const ALL: [Self; 6] = [
        Self::Exists,
        Self::Missing,
        Self::UnknownHash,
        Self::Unapproved,
        Self::NoAuthor,
        Self::Invalid,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exists => "exists",
            Self::Missing => "missing",
            Self::UnknownHash => "unknownHash",
            Self::Unapproved => "unapproved",
            Self::NoAuthor => "noAuthor",
            Self::Invalid => "invalid",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for LockRefusal {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        value
            .as_str()
            .and_then(Self::parse)
            .ok_or_else(|| shape::refused(at, "not one of the values"))
    }

    fn encode(&self) -> Value {
        Value::from(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpdatePolicy {
    Apply,
    Offer,
}

impl UpdatePolicy {
    pub const ALL: [Self; 2] = [Self::Apply, Self::Offer];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Apply => "apply",
            Self::Offer => "offer",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for UpdatePolicy {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        value
            .as_str()
            .and_then(Self::parse)
            .ok_or_else(|| shape::refused(at, "not one of the values"))
    }

    fn encode(&self) -> Value {
        Value::from(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Took {
    Current,
    Applied,
    Offered,
}

impl Took {
    pub const ALL: [Self; 3] = [Self::Current, Self::Applied, Self::Offered];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Applied => "applied",
            Self::Offered => "offered",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for Took {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        value
            .as_str()
            .and_then(Self::parse)
            .ok_or_else(|| shape::refused(at, "not one of the values"))
    }

    fn encode(&self) -> Value {
        Value::from(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoreCaps {
    pub files: u64,
    pub file_bytes: u64,
    pub total_bytes: u64,
}

impl Shape for StoreCaps {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let files = shape::required(object, "files", at, shape::natural)?;
        let file_bytes = shape::required(object, "fileBytes", at, shape::natural)?;
        let total_bytes = shape::required(object, "totalBytes", at, shape::natural)?;
        Ok(Self {
            files,
            file_bytes,
            total_bytes,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("files", Value::Number(self.files as f64));
        object.insert("fileBytes", Value::Number(self.file_bytes as f64));
        object.insert("totalBytes", Value::Number(self.total_bytes as f64));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FetchRefusal {
    Missing,
    NotSource,
    Empty,
    TooManyFiles,
    TooLarge,
    BadPath,
    Unreadable,
    RateLimited,
    Unauthorized,
    Unreachable,
    Failed,
}

impl FetchRefusal {
    pub const ALL: [Self; 11] = [
        Self::Missing,
        Self::NotSource,
        Self::Empty,
        Self::TooManyFiles,
        Self::TooLarge,
        Self::BadPath,
        Self::Unreadable,
        Self::RateLimited,
        Self::Unauthorized,
        Self::Unreachable,
        Self::Failed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::NotSource => "notSource",
            Self::Empty => "empty",
            Self::TooManyFiles => "tooManyFiles",
            Self::TooLarge => "tooLarge",
            Self::BadPath => "badPath",
            Self::Unreadable => "unreadable",
            Self::RateLimited => "rateLimited",
            Self::Unauthorized => "unauthorized",
            Self::Unreachable => "unreachable",
            Self::Failed => "failed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for FetchRefusal {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        value
            .as_str()
            .and_then(Self::parse)
            .ok_or_else(|| shape::refused(at, "not one of the values"))
    }

    fn encode(&self) -> Value {
        Value::from(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FetchRefused {
    pub why: FetchRefusal,
    pub file: Option<String>,
}

impl Shape for FetchRefused {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, false)
        })?;
        let why = shape::required(object, "why", at, FetchRefusal::decode_at)?;
        let file = shape::optional(object, "file", at, shape::text)?;
        Ok(Self { why, file })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(false));
        object.insert("why", self.why.encode());
        if let Some(held) = &self.file {
            object.insert("file", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FetchedSource {
    pub what: SourceKind,
    pub hash: String,
    pub files: Vec<String>,
    pub sha: Option<String>,
}

impl Shape for FetchedSource {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let what = shape::required(object, "what", at, SourceKind::decode_at)?;
        let hash = shape::required(object, "hash", at, shape::text)?;
        let files = shape::required(object, "files", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let sha = shape::optional(object, "sha", at, shape::text)?;
        Ok(Self {
            what,
            hash,
            files,
            sha,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(true));
        object.insert("what", self.what.encode());
        object.insert("hash", Value::from(self.hash.as_str()));
        object.insert(
            "files",
            Value::Array(
                self.files
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        if let Some(held) = &self.sha {
            object.insert("sha", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkillReview {
    pub folder: String,
    pub name: String,
    pub description: Option<String>,
    pub modes: Option<Vec<String>>,
    pub notice: Option<Vec<String>>,
    pub files: Vec<String>,
    pub commands: Vec<String>,
    pub unreadable: Option<()>,
}

impl Shape for SkillReview {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let folder = shape::required(object, "folder", at, shape::text)?;
        let name = shape::required(object, "name", at, shape::text)?;
        let description = shape::optional(object, "description", at, shape::text)?;
        let modes = shape::optional(object, "modes", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let notice = shape::optional(object, "notice", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let files = shape::required(object, "files", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let commands = shape::required(object, "commands", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let unreadable = shape::optional(object, "unreadable", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            folder,
            name,
            description,
            modes,
            notice,
            files,
            commands,
            unreadable,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("folder", Value::from(self.folder.as_str()));
        object.insert("name", Value::from(self.name.as_str()));
        if let Some(held) = &self.description {
            object.insert("description", Value::from(held.as_str()));
        }
        if let Some(held) = &self.modes {
            object.insert(
                "modes",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        if let Some(held) = &self.notice {
            object.insert(
                "notice",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        object.insert(
            "files",
            Value::Array(
                self.files
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        object.insert(
            "commands",
            Value::Array(
                self.commands
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        if self.unreadable.is_some() {
            object.insert("unreadable", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Review {
    pub what: SourceKind,
    pub hash: String,
    pub marketplace: Option<Marketplace>,
    pub plugin: Option<PluginManifest>,
    pub skills: Vec<SkillReview>,
    pub not_loaded: Vec<String>,
}

impl Shape for Review {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let what = shape::required(object, "what", at, SourceKind::decode_at)?;
        let hash = shape::required(object, "hash", at, shape::text)?;
        let marketplace = shape::optional(object, "marketplace", at, Marketplace::decode_at)?;
        let plugin = shape::optional(object, "plugin", at, PluginManifest::decode_at)?;
        let skills = shape::required(object, "skills", at, |value, at| {
            shape::list(value, at, SkillReview::decode_at)
        })?;
        let not_loaded = shape::required(object, "notLoaded", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        Ok(Self {
            what,
            hash,
            marketplace,
            plugin,
            skills,
            not_loaded,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("what", self.what.encode());
        object.insert("hash", Value::from(self.hash.as_str()));
        if let Some(held) = &self.marketplace {
            object.insert("marketplace", held.encode());
        }
        if let Some(held) = &self.plugin {
            object.insert("plugin", held.encode());
        }
        object.insert(
            "skills",
            Value::Array(self.skills.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "notLoaded",
            Value::Array(
                self.not_loaded
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReviewRefusal {
    Missing,
    Changed,
    Unreadable,
}

impl ReviewRefusal {
    pub const ALL: [Self; 3] = [Self::Missing, Self::Changed, Self::Unreadable];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Changed => "changed",
            Self::Unreadable => "unreadable",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for ReviewRefusal {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        value
            .as_str()
            .and_then(Self::parse)
            .ok_or_else(|| shape::refused(at, "not one of the values"))
    }

    fn encode(&self) -> Value {
        Value::from(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeldSkill {
    pub name: String,
    pub description: Option<String>,
    pub modes: Option<Vec<String>>,
    pub notice: Option<Vec<String>>,
    pub hash: String,
    pub under: String,
    pub files: Vec<String>,
}

impl Shape for HeldSkill {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let name = shape::required(object, "name", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let description = shape::optional(object, "description", at, shape::text)?;
        let modes = shape::optional(object, "modes", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let notice = shape::optional(object, "notice", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let hash = shape::required(object, "hash", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let under = shape::required(object, "under", at, shape::text)?;
        let files = shape::required(object, "files", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        Ok(Self {
            name,
            description,
            modes,
            notice,
            hash,
            under,
            files,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("name", Value::from(self.name.as_str()));
        if let Some(held) = &self.description {
            object.insert("description", Value::from(held.as_str()));
        }
        if let Some(held) = &self.modes {
            object.insert(
                "modes",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        if let Some(held) = &self.notice {
            object.insert(
                "notice",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        object.insert("hash", Value::from(self.hash.as_str()));
        object.insert("under", Value::from(self.under.as_str()));
        object.insert(
            "files",
            Value::Array(
                self.files
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceRow {
    pub id: String,
    pub what: SourceKind,
    pub name: String,
    pub place: Place,
    pub from: Option<String>,
    pub current: Option<String>,
    pub pending: Option<String>,
    pub trusted: bool,
    pub policy: UpdatePolicy,
}

impl Shape for SourceRow {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let what = shape::required(object, "what", at, SourceKind::decode_at)?;
        let name = shape::required(object, "name", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let place = shape::required(object, "place", at, Place::decode_at)?;
        let from = shape::optional(object, "from", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let current = shape::optional(object, "current", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let pending = shape::optional(object, "pending", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let trusted = shape::required(object, "trusted", at, shape::flag)?;
        let policy = shape::required(object, "policy", at, UpdatePolicy::decode_at)?;
        Ok(Self {
            id,
            what,
            name,
            place,
            from,
            current,
            pending,
            trusted,
            policy,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("what", self.what.encode());
        object.insert("name", Value::from(self.name.as_str()));
        object.insert("place", self.place.encode());
        if let Some(held) = &self.from {
            object.insert("from", Value::from(held.as_str()));
        }
        if let Some(held) = &self.current {
            object.insert("current", Value::from(held.as_str()));
        }
        if let Some(held) = &self.pending {
            object.insert("pending", Value::from(held.as_str()));
        }
        object.insert("trusted", Value::Bool(self.trusted));
        object.insert("policy", self.policy.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListedRefusal {
    NoMarketplace,
    NotApproved,
    NotListed,
    NoPlace,
}

impl ListedRefusal {
    pub const ALL: [Self; 4] = [
        Self::NoMarketplace,
        Self::NotApproved,
        Self::NotListed,
        Self::NoPlace,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoMarketplace => "noMarketplace",
            Self::NotApproved => "notApproved",
            Self::NotListed => "notListed",
            Self::NoPlace => "noPlace",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for ListedRefusal {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        value
            .as_str()
            .and_then(Self::parse)
            .ok_or_else(|| shape::refused(at, "not one of the values"))
    }

    fn encode(&self) -> Value {
        Value::from(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HeldRefused {
    Paste(HeldRefusedPaste),
    Listed(HeldRefusedListed),
    Fetch(HeldRefusedFetch),
    Review(HeldRefusedReview),
    Lock(HeldRefusedLock),
}

impl HeldRefused {
    pub const TAGS: &[&str] = &["paste", "listed", "fetch", "review", "lock"];
}

impl Shape for HeldRefused {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "step", at)? {
            "paste" => HeldRefusedPaste::decode_at(value, at).map(Self::Paste),
            "listed" => HeldRefusedListed::decode_at(value, at).map(Self::Listed),
            "fetch" => HeldRefusedFetch::decode_at(value, at).map(Self::Fetch),
            "review" => HeldRefusedReview::decode_at(value, at).map(Self::Review),
            "lock" => HeldRefusedLock::decode_at(value, at).map(Self::Lock),
            _ => Err(shape::no_branch(at, "step")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Paste(held) => held.encode(),
            Self::Listed(held) => held.encode(),
            Self::Fetch(held) => held.encode(),
            Self::Review(held) => held.encode(),
            Self::Lock(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeldRefusedPaste {
    pub why: PlaceRefusal,
}

impl Shape for HeldRefusedPaste {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, false)
        })?;
        shape::required(object, "step", at, |value, at| {
            shape::is_text(value, at, "paste")
        })?;
        let why = shape::required(object, "why", at, PlaceRefusal::decode_at)?;
        Ok(Self { why })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(false));
        object.insert("step", Value::from("paste"));
        object.insert("why", self.why.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeldRefusedListed {
    pub why: ListedRefusal,
}

impl Shape for HeldRefusedListed {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, false)
        })?;
        shape::required(object, "step", at, |value, at| {
            shape::is_text(value, at, "listed")
        })?;
        let why = shape::required(object, "why", at, ListedRefusal::decode_at)?;
        Ok(Self { why })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(false));
        object.insert("step", Value::from("listed"));
        object.insert("why", self.why.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeldRefusedFetch {
    pub why: FetchRefusal,
    pub file: Option<String>,
}

impl Shape for HeldRefusedFetch {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, false)
        })?;
        shape::required(object, "step", at, |value, at| {
            shape::is_text(value, at, "fetch")
        })?;
        let why = shape::required(object, "why", at, FetchRefusal::decode_at)?;
        let file = shape::optional(object, "file", at, shape::text)?;
        Ok(Self { why, file })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(false));
        object.insert("step", Value::from("fetch"));
        object.insert("why", self.why.encode());
        if let Some(held) = &self.file {
            object.insert("file", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeldRefusedReview {
    pub why: ReviewRefusal,
}

impl Shape for HeldRefusedReview {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, false)
        })?;
        shape::required(object, "step", at, |value, at| {
            shape::is_text(value, at, "review")
        })?;
        let why = shape::required(object, "why", at, ReviewRefusal::decode_at)?;
        Ok(Self { why })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(false));
        object.insert("step", Value::from("review"));
        object.insert("why", self.why.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeldRefusedLock {
    pub why: LockRefusal,
}

impl Shape for HeldRefusedLock {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, false)
        })?;
        shape::required(object, "step", at, |value, at| {
            shape::is_text(value, at, "lock")
        })?;
        let why = shape::required(object, "why", at, LockRefusal::decode_at)?;
        Ok(Self { why })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(false));
        object.insert("step", Value::from("lock"));
        object.insert("why", self.why.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceReviewed {
    pub source: SourceRow,
    pub review: Review,
    pub took: Option<Took>,
}

impl Shape for SourceReviewed {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let source = shape::required(object, "source", at, SourceRow::decode_at)?;
        let review = shape::required(object, "review", at, Review::decode_at)?;
        let took = shape::optional(object, "took", at, Took::decode_at)?;
        Ok(Self {
            source,
            review,
            took,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(true));
        object.insert("source", self.source.encode());
        object.insert("review", self.review.encode());
        if let Some(held) = &self.took {
            object.insert("took", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceChanged {
    pub source: SourceRow,
    pub took: Option<Took>,
}

impl Shape for SourceChanged {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let source = shape::required(object, "source", at, SourceRow::decode_at)?;
        let took = shape::optional(object, "took", at, Took::decode_at)?;
        Ok(Self { source, took })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(true));
        object.insert("source", self.source.encode());
        if let Some(held) = &self.took {
            object.insert("took", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourcesListed {
    pub sources: Vec<SourceRow>,
    pub trusted: Vec<Author>,
}

impl Shape for SourcesListed {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let sources = shape::required(object, "sources", at, |value, at| {
            shape::list(value, at, SourceRow::decode_at)
        })?;
        let trusted = shape::required(object, "trusted", at, |value, at| {
            shape::list(value, at, Author::decode_at)
        })?;
        Ok(Self { sources, trusted })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(true));
        object.insert(
            "sources",
            Value::Array(self.sources.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "trusted",
            Value::Array(self.trusted.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReviewedOutcome {
    SourceReviewed(SourceReviewed),
    HeldRefused(HeldRefused),
}

impl Shape for ReviewedOutcome {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        if let Ok(held) = SourceReviewed::decode_at(value, at) {
            return Ok(Self::SourceReviewed(held));
        }
        if let Ok(held) = HeldRefused::decode_at(value, at) {
            return Ok(Self::HeldRefused(held));
        }
        Err(shape::refused(at, "no branch matches"))
    }

    fn encode(&self) -> Value {
        match self {
            Self::SourceReviewed(held) => held.encode(),
            Self::HeldRefused(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChangedOutcome {
    SourceChanged(SourceChanged),
    HeldRefused(HeldRefused),
}

impl Shape for ChangedOutcome {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        if let Ok(held) = SourceChanged::decode_at(value, at) {
            return Ok(Self::SourceChanged(held));
        }
        if let Ok(held) = HeldRefused::decode_at(value, at) {
            return Ok(Self::HeldRefused(held));
        }
        Err(shape::refused(at, "no branch matches"))
    }

    fn encode(&self) -> Value {
        match self {
            Self::SourceChanged(held) => held.encode(),
            Self::HeldRefused(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ListedOutcome {
    SourcesListed(SourcesListed),
    HeldRefused(HeldRefused),
}

impl Shape for ListedOutcome {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        if let Ok(held) = SourcesListed::decode_at(value, at) {
            return Ok(Self::SourcesListed(held));
        }
        if let Ok(held) = HeldRefused::decode_at(value, at) {
            return Ok(Self::HeldRefused(held));
        }
        Err(shape::refused(at, "no branch matches"))
    }

    fn encode(&self) -> Value {
        match self {
            Self::SourcesListed(held) => held.encode(),
            Self::HeldRefused(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseCommand {
    pub text: String,
}

impl Shape for ParseCommand {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let text = shape::required(object, "text", at, shape::text)?;
        Ok(Self { text })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("text", Value::from(self.text.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AddCommand {
    pub store: String,
    pub text: String,
    pub as_: Option<SourceKind>,
}

impl Shape for AddCommand {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let store = shape::required(object, "store", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let text = shape::required(object, "text", at, shape::text)?;
        let as_ = shape::optional(object, "as", at, SourceKind::decode_at)?;
        Ok(Self { store, text, as_ })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("store", Value::from(self.store.as_str()));
        object.insert("text", Value::from(self.text.as_str()));
        if let Some(held) = &self.as_ {
            object.insert("as", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReviewCommand {
    pub store: String,
    pub id: String,
    pub hash: Option<String>,
}

impl Shape for ReviewCommand {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let store = shape::required(object, "store", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let hash = shape::optional(object, "hash", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { store, id, hash })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("store", Value::from(self.store.as_str()));
        object.insert("id", Value::from(self.id.as_str()));
        if let Some(held) = &self.hash {
            object.insert("hash", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HashCommand {
    pub store: String,
    pub id: String,
    pub hash: String,
}

impl Shape for HashCommand {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let store = shape::required(object, "store", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let hash = shape::required(object, "hash", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { store, id, hash })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("store", Value::from(self.store.as_str()));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("hash", Value::from(self.hash.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AutoUpdateCommand {
    pub store: String,
    pub id: String,
    pub on: bool,
}

impl Shape for AutoUpdateCommand {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let store = shape::required(object, "store", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let on = shape::required(object, "on", at, shape::flag)?;
        Ok(Self { store, id, on })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("store", Value::from(self.store.as_str()));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("on", Value::Bool(self.on));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceCommand {
    pub store: String,
    pub id: String,
}

impl Shape for SourceCommand {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let store = shape::required(object, "store", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { store, id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("store", Value::from(self.store.as_str()));
        object.insert("id", Value::from(self.id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrustCommand {
    pub store: String,
    pub author: Author,
    pub on: bool,
}

impl Shape for TrustCommand {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let store = shape::required(object, "store", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let author = shape::required(object, "author", at, Author::decode_at)?;
        let on = shape::required(object, "on", at, shape::flag)?;
        Ok(Self { store, author, on })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("store", Value::from(self.store.as_str()));
        object.insert("author", self.author.encode());
        object.insert("on", Value::Bool(self.on));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListCommand {
    pub store: String,
}

impl Shape for ListCommand {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let store = shape::required(object, "store", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { store })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("store", Value::from(self.store.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadSkillInput {
    pub name: String,
    pub file: Option<String>,
}

impl Shape for LoadSkillInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let name = shape::required(object, "name", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let file = shape::optional(object, "file", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { name, file })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("name", Value::from(self.name.as_str()));
        if let Some(held) = &self.file {
            object.insert("file", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

pub type LoadSkillOutput = String;

pub fn decode_load_skill_output(value: &Value, at: &mut Path) -> Result<LoadSkillOutput, Refused> {
    shape::text(value, at)
}

pub fn encode_load_skill_output(held: &LoadSkillOutput) -> Value {
    Value::from(held.as_str())
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkillSeen {
    pub after: u64,
    pub window: u64,
}

impl Shape for SkillSeen {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let after = shape::required(object, "after", at, shape::natural)?;
        let window = shape::required(object, "window", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        Ok(Self { after, window })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("after", Value::Number(self.after as f64));
        object.insert("window", Value::Number(self.window as f64));
        Value::Object(object)
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "Place" => Place::decode_at(value, at).map(|held| held.encode()),
        "PlaceRefusal" => PlaceRefusal::decode_at(value, at).map(|held| held.encode()),
        "ListedPlugin" => ListedPlugin::decode_at(value, at).map(|held| held.encode()),
        "Pasted" => Pasted::decode_at(value, at).map(|held| held.encode()),
        "SourceKind" => SourceKind::decode_at(value, at).map(|held| held.encode()),
        "MarketPlugin" => MarketPlugin::decode_at(value, at).map(|held| held.encode()),
        "Marketplace" => Marketplace::decode_at(value, at).map(|held| held.encode()),
        "PluginManifest" => PluginManifest::decode_at(value, at).map(|held| held.encode()),
        "SkillHeader" => SkillHeader::decode_at(value, at).map(|held| held.encode()),
        "MatterValue" => MatterValue::decode_at(value, at).map(|held| held.encode()),
        "FrontMatter" => FrontMatter::decode_at(value, at).map(|held| held.encode()),
        "Author" => Author::decode_at(value, at).map(|held| held.encode()),
        "HeldContent" => HeldContent::decode_at(value, at).map(|held| held.encode()),
        "LockedSource" => LockedSource::decode_at(value, at).map(|held| held.encode()),
        "Lock" => Lock::decode_at(value, at).map(|held| held.encode()),
        "LockRefusal" => LockRefusal::decode_at(value, at).map(|held| held.encode()),
        "UpdatePolicy" => UpdatePolicy::decode_at(value, at).map(|held| held.encode()),
        "Took" => Took::decode_at(value, at).map(|held| held.encode()),
        "StoreCaps" => StoreCaps::decode_at(value, at).map(|held| held.encode()),
        "FetchRefusal" => FetchRefusal::decode_at(value, at).map(|held| held.encode()),
        "FetchRefused" => FetchRefused::decode_at(value, at).map(|held| held.encode()),
        "FetchedSource" => FetchedSource::decode_at(value, at).map(|held| held.encode()),
        "SkillReview" => SkillReview::decode_at(value, at).map(|held| held.encode()),
        "Review" => Review::decode_at(value, at).map(|held| held.encode()),
        "ReviewRefusal" => ReviewRefusal::decode_at(value, at).map(|held| held.encode()),
        "HeldSkill" => HeldSkill::decode_at(value, at).map(|held| held.encode()),
        "SourceRow" => SourceRow::decode_at(value, at).map(|held| held.encode()),
        "ListedRefusal" => ListedRefusal::decode_at(value, at).map(|held| held.encode()),
        "HeldRefused" => HeldRefused::decode_at(value, at).map(|held| held.encode()),
        "SourceReviewed" => SourceReviewed::decode_at(value, at).map(|held| held.encode()),
        "SourceChanged" => SourceChanged::decode_at(value, at).map(|held| held.encode()),
        "SourcesListed" => SourcesListed::decode_at(value, at).map(|held| held.encode()),
        "ReviewedOutcome" => ReviewedOutcome::decode_at(value, at).map(|held| held.encode()),
        "ChangedOutcome" => ChangedOutcome::decode_at(value, at).map(|held| held.encode()),
        "ListedOutcome" => ListedOutcome::decode_at(value, at).map(|held| held.encode()),
        "ParseCommand" => ParseCommand::decode_at(value, at).map(|held| held.encode()),
        "AddCommand" => AddCommand::decode_at(value, at).map(|held| held.encode()),
        "ReviewCommand" => ReviewCommand::decode_at(value, at).map(|held| held.encode()),
        "HashCommand" => HashCommand::decode_at(value, at).map(|held| held.encode()),
        "AutoUpdateCommand" => AutoUpdateCommand::decode_at(value, at).map(|held| held.encode()),
        "SourceCommand" => SourceCommand::decode_at(value, at).map(|held| held.encode()),
        "TrustCommand" => TrustCommand::decode_at(value, at).map(|held| held.encode()),
        "ListCommand" => ListCommand::decode_at(value, at).map(|held| held.encode()),
        "LoadSkillInput" => LoadSkillInput::decode_at(value, at).map(|held| held.encode()),
        "LoadSkillOutput" => {
            decode_load_skill_output(value, at).map(|held| encode_load_skill_output(&held))
        }
        "SkillSeen" => SkillSeen::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
