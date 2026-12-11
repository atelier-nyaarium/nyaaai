//! Adapter commands.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use nyaaai_contract::id::Ids;
use nyaaai_contract::json::Value;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::session_cut::{
    ApplyCommand, CutOutcome, PlanCommand, PlanOutcome, SummarizeRequest,
};
use nyaaai_contract::shapes::sessions::{MoveCommand, MoveOutcome};
use nyaaai_contract::time::Clock;
use nyaaai_operator::claude::session_cut::{
    CutError, CutPorts, Lines, Summarizer, Summary, cut_session, index_session, plan_cut,
};
use nyaaai_operator::claude::session_file::{FileCutPorts, session_lines};
use nyaaai_operator::sessions::{SessionOptions, move_session};

use nyaaai_adapter::runtime::{Command, RunContext, RunError, blocking, typed, typed_async};

/// Host summary request.
pub const SUMMARIZE: &str = "sessionCut.summarize";

pub fn run(name: &str, input: Value, context: RunContext) -> Option<Command> {
    Some(match name {
        "sessionCut.plan" => blocking(&context, move |_| plan(&input)),
        "sessionCut.apply" => Box::pin(apply(input, context)),
        "sessions.move" => Box::pin(moved(input, context)),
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
