//! Refusals and model states as a person reads them.

use nyaaai_contract::shapes::model::ModelViewStatus;
use nyaaai_contract::shapes::provider::KindLineField;

/// Every refusal of a settings edit or a model test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RefusalCode {
    Invalid,
    Rejected,
    Unreachable,
    Insecure,
    Changed,
    Missing,
    NoKey,
    KeyUnread,
    NotOffered,
    NoEffort,
    NotInTable,
    NotAdded,
    NotPassed,
    NotRecordable,
    BadRecord,
    TestRunning,
    NoLister,
    Untestable,
    NoTools,
    NoZdrHost,
}

impl RefusalCode {
    pub const ALL: [Self; 20] = [
        Self::Invalid,
        Self::Rejected,
        Self::Unreachable,
        Self::Insecure,
        Self::Changed,
        Self::Missing,
        Self::NoKey,
        Self::KeyUnread,
        Self::NotOffered,
        Self::NoEffort,
        Self::NotInTable,
        Self::NotAdded,
        Self::NotPassed,
        Self::NotRecordable,
        Self::BadRecord,
        Self::TestRunning,
        Self::NoLister,
        Self::Untestable,
        Self::NoTools,
        Self::NoZdrHost,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invalid => "invalid",
            Self::Rejected => "rejected",
            Self::Unreachable => "unreachable",
            Self::Insecure => "insecure",
            Self::Changed => "changed",
            Self::Missing => "missing",
            Self::NoKey => "noKey",
            Self::KeyUnread => "keyUnread",
            Self::NotOffered => "notOffered",
            Self::NoEffort => "noEffort",
            Self::NotInTable => "notInTable",
            Self::NotAdded => "notAdded",
            Self::NotPassed => "notPassed",
            Self::NotRecordable => "notRecordable",
            Self::BadRecord => "badRecord",
            Self::TestRunning => "testRunning",
            Self::NoLister => "noLister",
            Self::Untestable => "untestable",
            Self::NoTools => "noTools",
            Self::NoZdrHost => "noZdrHost",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

/// What a refusal is about.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefusalAbout {
    /// The provider's label.
    pub provider: Option<String>,
    /// The field a person typed.
    pub field: Option<KindLineField>,
    /// The list's label.
    pub list: Option<String>,
}

/// Fixed texts; the six below write their own.
fn fixed(code: RefusalCode) -> &'static str {
    match code {
        RefusalCode::Insecure => "Key not sent over http.",
        RefusalCode::Changed => "That provider was changed.",
        RefusalCode::Missing => "That provider was removed.",
        RefusalCode::NoEffort => "The model does not offer that effort.",
        RefusalCode::NotInTable => "That model is not in the table.",
        RefusalCode::NotAdded => "That model was not added manually.",
        RefusalCode::NotPassed => "Only a model that passed its test can be added.",
        RefusalCode::NotRecordable => "Not a model to record.",
        RefusalCode::BadRecord => "The test result does not parse.",
        RefusalCode::TestRunning => "A test is already running.",
        RefusalCode::NoLister => "No provider here lists models to test.",
        RefusalCode::Untestable => "That model cannot be tested here.",
        RefusalCode::NoTools => "This model has no tool support.",
        RefusalCode::NoZdrHost => "No zero-retention host takes tools for that model.",
        RefusalCode::Invalid
        | RefusalCode::Rejected
        | RefusalCode::Unreachable
        | RefusalCode::NoKey
        | RefusalCode::KeyUnread
        | RefusalCode::NotOffered => "",
    }
}

pub fn refusal_text(code: RefusalCode, about: &RefusalAbout) -> String {
    let provider = about.provider.as_deref().unwrap_or("The provider");
    let typed = if about.field == Some(KindLineField::Url) {
        "URL"
    } else {
        "key"
    };
    let key = about
        .provider
        .as_ref()
        .map_or_else(|| "key".to_owned(), |held| format!("{held} key"));
    match code {
        RefusalCode::Invalid => format!(
            "Not a {}.",
            if about.field.is_none() {
                "valid value"
            } else {
                typed
            }
        ),
        RefusalCode::Rejected => format!("{provider} rejected the {typed}."),
        RefusalCode::Unreachable => format!(
            "{provider} is unreachable.{}",
            if about.field.is_none() {
                String::new()
            } else {
                format!(" The {typed} was not saved.")
            }
        ),
        RefusalCode::NotOffered => format!(
            "That model is not on the {}list.",
            about
                .list
                .as_ref()
                .map_or_else(String::new, |held| format!("{held} "))
        ),
        RefusalCode::NoKey => format!("Set a working {key} first."),
        RefusalCode::KeyUnread => format!("The {key} could not be read."),
        _ => fixed(code).to_owned(),
    }
}

/// Blank when all is well.
pub fn status_text(status: ModelViewStatus, data_kept: bool) -> &'static str {
    if data_kept {
        return "No zero-retention host";
    }
    match status {
        ModelViewStatus::Ok => "",
        ModelViewStatus::Retired => "Retired",
        ModelViewStatus::NoZdrHost => "No zero-retention host",
        ModelViewStatus::NoTools => "No tool support",
        ModelViewStatus::Unknown => "Not in the catalog",
    }
}
