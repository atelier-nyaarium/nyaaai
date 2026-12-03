//! What an entry of each kind may carry.

use nyaaai_contract::shapes::provider::{ProviderKindName, ProviderPlan};

use super::entry::KindField;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlForm {
    /// Takes no path.
    Origin,
    /// Keeps its path.
    Base,
}

pub struct UrlRule {
    pub form: UrlForm,
    pub required: bool,
}

pub struct PlanRule {
    pub plan: ProviderPlan,
    pub extra_usage: bool,
}

pub struct EntryRule {
    /// None: an entry has no URL.
    pub url: Option<UrlRule>,
    /// An entry names one of these; none: it has no plan.
    pub plans: &'static [PlanRule],
}

const HOSTED: EntryRule = EntryRule {
    url: None,
    plans: &[],
};

const LOCAL: EntryRule = EntryRule {
    url: Some(UrlRule {
        form: UrlForm::Origin,
        required: false,
    }),
    plans: &[],
};

pub fn entry_rule(kind: ProviderKindName) -> EntryRule {
    match kind {
        ProviderKindName::Openrouter => HOSTED,
        ProviderKindName::Opencode => EntryRule {
            plans: &[
                PlanRule {
                    plan: ProviderPlan::Go,
                    extra_usage: true,
                },
                PlanRule {
                    plan: ProviderPlan::Payg,
                    extra_usage: false,
                },
            ],
            ..HOSTED
        },
        ProviderKindName::Ollama | ProviderKindName::Lmstudio | ProviderKindName::Llamacpp => LOCAL,
        ProviderKindName::Compatible => EntryRule {
            url: Some(UrlRule {
                form: UrlForm::Base,
                required: true,
            }),
            ..HOSTED
        },
    }
}

/// The third field of the add form.
pub fn form_field(kind: ProviderKindName) -> KindField {
    match entry_rule(kind).url {
        None => KindField::Key,
        Some(_) => KindField::Url,
    }
}
