//! Adapter commands.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use nyaaai_agentic::fetch::ReqwestFetch;
use nyaaai_agentic::sources::fetch::{LocalPorts, OpenFolder, StorePorts};
use nyaaai_agentic::sources::github::GitHubPorts;
use nyaaai_agentic::sources::held::{
    HeldPorts, add_pasted, approve_held, auto_update_held, list_held, remove_held, review_held,
    roll_back_held, trust_held, update_held,
};
use nyaaai_agentic::sources::parse::parse_source;
use nyaaai_agentic::sources::update::SourcePorts;
use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::id::Ids;
use nyaaai_contract::json::Value;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::session_cut::{
    ApplyCommand, CutOutcome, PlanCommand, PlanOutcome, SummarizeRequest,
};
use nyaaai_contract::shapes::sessions::{MoveCommand, MoveOutcome};
use nyaaai_contract::shapes::sources::{
    AddCommand, AutoUpdateCommand, ChangedOutcome, HashCommand, HeldRefused, ListCommand,
    ListedOutcome, ParseCommand, ReviewCommand, ReviewedOutcome, SourceChanged, SourceCommand,
    SourceReviewed, SourcesListed, TrustCommand,
};
use nyaaai_contract::time::{Clock, SystemScheduler};
use nyaaai_operator::claude::session_cut::{
    CutError, CutPorts, Lines, Summarizer, Summary, cut_session, index_session, plan_cut,
};
use nyaaai_operator::claude::session_file::{FileCutPorts, session_lines};
use nyaaai_operator::sessions::{SessionOptions, move_session};
use nyaaai_process::folder::{Folder, disk_folder};

use nyaaai_adapter::runtime::{
    BlockingContext, Command, RunContext, RunError, blocking, typed, typed_async,
};

/// Host summary request.
pub const SUMMARIZE: &str = "sessionCut.summarize";

/// The tool's own name and version, as its requests say it.
pub const USER_AGENT: &str = concat!("nyaaai-cli/", env!("CARGO_PKG_VERSION"));

//////////////////////////////
//  Functions & Helpers

/// A sources command's ports, with the runtime that runs them.
pub(crate) fn held_ports(
    store: &str,
    clock: Arc<dyn Clock + Send + Sync>,
    ids: Arc<dyn Ids + Send + Sync>,
    cancel: CancelToken,
) -> Result<(tokio::runtime::Runtime, HeldPorts), String> {
    std::fs::create_dir_all(store).map_err(|error| error.to_string())?;
    let folder = Arc::new(disk_folder(Path::new(store)).map_err(|error| error.to_string())?)
        as Arc<dyn Folder>;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let scheduler = Arc::new(SystemScheduler::new(runtime.handle().clone()));
    let fetch = Arc::new(ReqwestFetch::new(scheduler).map_err(|error| match error {
        nyaaai_contract::fetch::FetchError::Failed(text) => text,
        other => format!("{other:?}"),
    })?);
    let temp_ids = Arc::clone(&ids);
    let now_clock = Arc::clone(&clock);
    let open: OpenFolder = Arc::new(move |path: &str| {
        let path = path.to_owned();
        Box::pin(async move {
            disk_folder(Path::new(&path))
                .ok()
                .map(|folder| Arc::new(folder) as Arc<dyn Folder>)
        })
    });
    let ports = HeldPorts {
        source: SourcePorts {
            local: LocalPorts {
                store: StorePorts {
                    store: Arc::clone(&folder),
                    temp: Arc::new(move || format!(".incoming-{}", temp_ids.new_id())),
                },
                open,
            },
            github: GitHubPorts {
                fetch,
                user_agent: USER_AGENT.to_owned(),
                token: None,
                cancel,
                budget: None,
            },
            now_ms: Arc::new(move || u64::try_from(now_clock.now_ms()).unwrap_or(u64::MAX)),
        },
        lock_file: Path::new(store).join("sources.lock.json"),
        ids,
        caps: None,
    };
    Ok((runtime, ports))
}

fn reviewed_outcome(made: Result<SourceReviewed, HeldRefused>) -> ReviewedOutcome {
    match made {
        Ok(answer) => ReviewedOutcome::SourceReviewed(answer),
        Err(refused) => ReviewedOutcome::HeldRefused(refused),
    }
}

fn changed_outcome(made: Result<SourceChanged, HeldRefused>) -> ChangedOutcome {
    match made {
        Ok(answer) => ChangedOutcome::SourceChanged(answer),
        Err(refused) => ChangedOutcome::HeldRefused(refused),
    }
}

fn listed_outcome(made: Result<SourcesListed, HeldRefused>) -> ListedOutcome {
    match made {
        Ok(answer) => ListedOutcome::SourcesListed(answer),
        Err(refused) => ListedOutcome::HeldRefused(refused),
    }
}

fn parse(input: &Value) -> Result<Value, RunError> {
    typed(input, |input: ParseCommand| Ok(parse_source(&input.text)))
}

fn add(input: &Value, context: &BlockingContext, cancel: CancelToken) -> Result<Value, RunError> {
    typed(input, |input: AddCommand| {
        let (runtime, ports) = held_ports(
            &input.store,
            Arc::clone(&context.clock),
            Arc::clone(&context.ids),
            cancel,
        )
        .map_err(RunError::Failed)?;
        Ok(reviewed_outcome(
            runtime.block_on(add_pasted(&ports, input.text, input.as_)),
        ))
    })
}

fn review(
    input: &Value,
    context: &BlockingContext,
    cancel: CancelToken,
) -> Result<Value, RunError> {
    typed(input, |input: ReviewCommand| {
        let (runtime, ports) = held_ports(
            &input.store,
            Arc::clone(&context.clock),
            Arc::clone(&context.ids),
            cancel,
        )
        .map_err(RunError::Failed)?;
        Ok(reviewed_outcome(
            runtime.block_on(review_held(&ports, input.id, input.hash)),
        ))
    })
}

fn approve(
    input: &Value,
    context: &BlockingContext,
    cancel: CancelToken,
) -> Result<Value, RunError> {
    typed(input, |input: HashCommand| {
        let (runtime, ports) = held_ports(
            &input.store,
            Arc::clone(&context.clock),
            Arc::clone(&context.ids),
            cancel,
        )
        .map_err(RunError::Failed)?;
        Ok(changed_outcome(
            runtime.block_on(approve_held(&ports, input.id, input.hash)),
        ))
    })
}

fn roll_back(
    input: &Value,
    context: &BlockingContext,
    cancel: CancelToken,
) -> Result<Value, RunError> {
    typed(input, |input: HashCommand| {
        let (runtime, ports) = held_ports(
            &input.store,
            Arc::clone(&context.clock),
            Arc::clone(&context.ids),
            cancel,
        )
        .map_err(RunError::Failed)?;
        Ok(changed_outcome(
            runtime.block_on(roll_back_held(&ports, input.id, input.hash)),
        ))
    })
}

fn auto_update(
    input: &Value,
    context: &BlockingContext,
    cancel: CancelToken,
) -> Result<Value, RunError> {
    typed(input, |input: AutoUpdateCommand| {
        let (runtime, ports) = held_ports(
            &input.store,
            Arc::clone(&context.clock),
            Arc::clone(&context.ids),
            cancel,
        )
        .map_err(RunError::Failed)?;
        Ok(changed_outcome(
            runtime.block_on(auto_update_held(&ports, input.id, input.on)),
        ))
    })
}

fn update(
    input: &Value,
    context: &BlockingContext,
    cancel: CancelToken,
) -> Result<Value, RunError> {
    typed(input, |input: SourceCommand| {
        let (runtime, ports) = held_ports(
            &input.store,
            Arc::clone(&context.clock),
            Arc::clone(&context.ids),
            cancel,
        )
        .map_err(RunError::Failed)?;
        Ok(changed_outcome(
            runtime.block_on(update_held(&ports, input.id)),
        ))
    })
}

fn trust(input: &Value, context: &BlockingContext, cancel: CancelToken) -> Result<Value, RunError> {
    typed(input, |input: TrustCommand| {
        let (runtime, ports) = held_ports(
            &input.store,
            Arc::clone(&context.clock),
            Arc::clone(&context.ids),
            cancel,
        )
        .map_err(RunError::Failed)?;
        Ok(listed_outcome(runtime.block_on(trust_held(
            &ports,
            input.author,
            input.on,
        ))))
    })
}

fn remove(
    input: &Value,
    context: &BlockingContext,
    cancel: CancelToken,
) -> Result<Value, RunError> {
    typed(input, |input: SourceCommand| {
        let (runtime, ports) = held_ports(
            &input.store,
            Arc::clone(&context.clock),
            Arc::clone(&context.ids),
            cancel,
        )
        .map_err(RunError::Failed)?;
        Ok(listed_outcome(
            runtime.block_on(remove_held(&ports, input.id)),
        ))
    })
}

fn list(input: &Value, context: &BlockingContext, cancel: CancelToken) -> Result<Value, RunError> {
    typed(input, |input: ListCommand| {
        let (runtime, ports) = held_ports(
            &input.store,
            Arc::clone(&context.clock),
            Arc::clone(&context.ids),
            cancel,
        )
        .map_err(RunError::Failed)?;
        Ok(listed_outcome(
            runtime.block_on(list_held(&ports.lock_file)),
        ))
    })
}

pub fn run(name: &str, input: Value, context: RunContext) -> Option<Command> {
    Some(match name {
        "sessionCut.plan" => blocking(&context, move |_| plan(&input)),
        "sessionCut.apply" => Box::pin(apply(input, context)),
        "sessions.move" => Box::pin(moved(input, context)),
        "sources.parse" => blocking(&context, move |_| parse(&input)),
        "sources.add" => {
            let cancel = context.token().clone();
            blocking(&context, move |held| add(&input, held, cancel))
        }
        "sources.review" => {
            let cancel = context.token().clone();
            blocking(&context, move |held| review(&input, held, cancel))
        }
        "sources.approve" => {
            let cancel = context.token().clone();
            blocking(&context, move |held| approve(&input, held, cancel))
        }
        "sources.rollBack" => {
            let cancel = context.token().clone();
            blocking(&context, move |held| roll_back(&input, held, cancel))
        }
        "sources.autoUpdate" => {
            let cancel = context.token().clone();
            blocking(&context, move |held| auto_update(&input, held, cancel))
        }
        "sources.update" => {
            let cancel = context.token().clone();
            blocking(&context, move |held| update(&input, held, cancel))
        }
        "sources.trust" => {
            let cancel = context.token().clone();
            blocking(&context, move |held| trust(&input, held, cancel))
        }
        "sources.remove" => {
            let cancel = context.token().clone();
            blocking(&context, move |held| remove(&input, held, cancel))
        }
        "sources.list" => {
            let cancel = context.token().clone();
            blocking(&context, move |held| list(&input, held, cancel))
        }
        _ => return None,
    })
}

fn plan(input: &Value) -> Result<Value, RunError> {
    typed(input, |input: PlanCommand| {
        let index = index_session(session_lines(Path::new(&input.source))?)?;
        Ok(match plan_cut(&index, &input.request, &input.cli_version) {
            Ok(plan) => PlanOutcome::CutPlan(plan),
            Err(refused) => PlanOutcome::CutRefused(refused),
        })
    })
}

struct ApplyPorts {
    file: FileCutPorts,
    context: RunContext,
    /// Preserves host request failures.
    refused: Mutex<Option<RunError>>,
}

impl CutPorts for ApplyPorts {
    fn read(&self) -> io::Result<Lines<'_>> {
        self.file.read()
    }

    fn source_path(&self) -> String {
        self.file.source_path()
    }

    fn create(&self, session_id: &str, lines: &[String]) -> io::Result<()> {
        self.file.create(session_id, lines)
    }

    fn read_built(&self, session_id: &str) -> io::Result<Lines<'_>> {
        self.file.read_built(session_id)
    }

    fn discard(&self, session_id: &str) -> io::Result<()> {
        self.file.discard(session_id)
    }

    fn ids(&self) -> &dyn Ids {
        self.context.ids.as_ref()
    }

    fn clock(&self) -> &dyn Clock {
        self.context.clock.as_ref()
    }

    fn cli_version(&self) -> io::Result<String> {
        self.file.cli_version()
    }

    fn summarizer(&self) -> Option<&dyn Summarizer> {
        Some(self)
    }
}

impl Summarizer for ApplyPorts {
    fn summarize<'a>(&'a self, standing: Option<&'a str>, rows: &'a [String]) -> Summary<'a> {
        let asked = SummarizeRequest {
            standing: standing.map(str::to_owned),
            rows: rows.to_vec(),
        };
        Box::pin(async move {
            let failure = match self.context.request(SUMMARIZE, asked.encode()).await {
                Ok(Value::String(summary)) => return Ok(summary),
                Ok(_) => RunError::HostRequest("the summary is not text".to_owned()),
                Err(error) => error,
            };
            *self.refused.lock().unwrap_or_else(|held| held.into_inner()) = Some(failure);
            Err(io::Error::other("the host gave no summary"))
        })
    }
}

async fn apply(input: Value, context: RunContext) -> Result<Value, RunError> {
    typed_async(&input, |input: ApplyCommand| async move {
        let ports = ApplyPorts {
            file: FileCutPorts {
                source: PathBuf::from(&input.source),
                out: PathBuf::from(&input.out),
                cli_version: input.cli_version,
                keep_out_of: input.keep_out_of.map(PathBuf::from),
            },
            context,
            refused: Mutex::new(None),
        };
        let outcome = cut_session(&ports, &input.request).await;
        let refused = ports
            .refused
            .lock()
            .unwrap_or_else(|held| held.into_inner())
            .take();
        if let Some(failure) = refused {
            return Err(failure);
        }
        match outcome {
            Ok(Ok(done)) => Ok(CutOutcome::CutDone(done)),
            Ok(Err(refused)) => Ok(CutOutcome::CutRefused(refused)),
            Err(CutError::Io(error)) => Err(error.into()),
            Err(error) => Err(RunError::Failed(error.to_string())),
        }
    })
    .await
}

async fn moved(input: Value, context: RunContext) -> Result<Value, RunError> {
    typed_async(&input, |input: MoveCommand| async move {
        let options = SessionOptions {
            cancel: Some(context.token().clone()),
            ..SessionOptions::default()
        };
        Ok(
            match move_session(input.cli, input.id, input.folder, options).await {
                Ok(written) => MoveOutcome::SessionWritten(written),
                Err(refused) => MoveOutcome::SessionRefused(*refused),
            },
        )
    })
    .await
}
