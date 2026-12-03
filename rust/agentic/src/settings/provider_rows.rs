//! What a provider's row and the add form say.

use nyaaai_contract::shapes::provider::{
    KeyState, KindLine, KindLineField, ProviderKindName, ProviderPlan, ProviderView,
};
use nyaaai_contract::text::trim_text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Bad,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StateText {
    pub tone: Option<Tone>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAction {
    Balance,
    ExtraUsage,
    EditUrl,
    EditKey,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderRow {
    pub kind_label: String,
    pub label: String,
    pub state: StateText,
    pub facts: Option<String>,
    /// Only where the kind offers it.
    pub extra_usage: Option<bool>,
    pub actions: Vec<RowAction>,
}

/// The add form as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddTyped {
    pub label: String,
    /// A key or a URL, as the line's `field` says.
    pub value: String,
    /// A URL kind's optional key.
    pub key: String,
    /// An add is being checked.
    pub checking: bool,
}

/// What an add gives.
#[derive(Clone, PartialEq, Eq)]
pub struct AddFields {
    pub kind: ProviderKindName,
    pub plan: Option<ProviderPlan>,
    pub label: String,
    pub url: Option<String>,
    pub secret: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct AddDraft {
    /// The form may be sent.
    pub ready: bool,
    pub fields: AddFields,
}

/// The line of its kind and plan, else of its kind.
fn line_of<'a>(view: &ProviderView, lines: &'a [KindLine]) -> Option<&'a KindLine> {
    lines
        .iter()
        .find(|line| line.kind == view.kind && line.plan == view.plan)
        .or_else(|| lines.iter().find(|line| line.kind == view.kind))
}

fn plain(text: &str) -> StateText {
    StateText {
        tone: None,
        text: Some(text.to_owned()),
    }
}

fn toned(tone: Tone, text: impl Into<String>) -> StateText {
    StateText {
        tone: Some(tone),
        text: Some(text.into()),
    }
}

fn insecure() -> StateText {
    toned(Tone::Warn, "Key not sent over http")
}

fn state_text(state: &KeyState, kind_label: &str, url: bool) -> StateText {
    match state {
        KeyState::None(_) if url => StateText::default(),
        KeyState::None(_) => plain("No key"),
        KeyState::Checking(_) => plain("Checking"),
        KeyState::Ok(_) => StateText {
            tone: Some(Tone::Ok),
            text: None,
        },
        KeyState::Rejected(_) | KeyState::Invalid(_) => toned(Tone::Bad, "Rejected"),
        KeyState::Unreachable(_) if url => toned(Tone::Bad, "Unreachable"),
        KeyState::Unreachable(_) => toned(Tone::Warn, format!("{kind_label} unreachable")),
        KeyState::Foreign(held) => toned(Tone::Warn, format!("Key is for {}", held.for_)),
        KeyState::Insecure(_) => insecure(),
    }
}

/// A kind with no line reads as its name.
pub fn provider_row(view: &ProviderView, lines: &[KindLine]) -> ProviderRow {
    let line = line_of(view, lines);
    let kind_label = line.map_or_else(|| view.kind.as_str(), |held| held.label.as_str());
    let url = line.is_some_and(|held| held.field == KindLineField::Url);
    let keyed =
        line.is_some_and(|held| held.field == KindLineField::Key || held.optional_key.is_some());
    let stored = !matches!(view.status, KeyState::None(_) | KeyState::Checking(_));
    let actions = [
        (view.balance.is_some() && stored, RowAction::Balance),
        (view.extra_usage.is_some(), RowAction::ExtraUsage),
        (url, RowAction::EditUrl),
        (keyed, RowAction::EditKey),
        (true, RowAction::Remove),
    ];
    ProviderRow {
        kind_label: kind_label.to_owned(),
        label: view.label.clone(),
        state: state_text(&view.status, kind_label, url),
        facts: view.facts.clone(),
        extra_usage: view.extra_usage,
        actions: actions
            .into_iter()
            .filter_map(|(offered, action)| offered.then_some(action))
            .collect(),
    }
}

/// The add line's check, then why it added nothing.
pub fn add_state(state: Option<&KeyState>) -> StateText {
    match state {
        Some(KeyState::Checking(_)) => plain("Checking"),
        Some(KeyState::Rejected(_)) => toned(Tone::Bad, "Rejected"),
        Some(KeyState::Unreachable(_)) => toned(Tone::Warn, "Unreachable"),
        Some(KeyState::Invalid(_)) => toned(Tone::Bad, "Not a URL"),
        Some(KeyState::Insecure(_)) => insecure(),
        _ => StateText::default(),
    }
}

fn filled(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

/// Blank fields are left out.
pub fn add_draft(line: &KindLine, typed: &AddTyped) -> AddDraft {
    let url = line.field == KindLineField::Url;
    let value = trim_text(&typed.value);
    let secret = match (url, line.optional_key) {
        (false, _) => value,
        (true, Some(())) => trim_text(&typed.key),
        (true, None) => "",
    };
    AddDraft {
        ready: !typed.checking && (!value.is_empty() || (url && line.url.is_some())),
        fields: AddFields {
            kind: line.kind,
            plan: line.plan,
            label: trim_text(&typed.label).to_owned(),
            url: filled(value).filter(|_| url),
            secret: filled(secret),
        },
    }
}
