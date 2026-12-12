//! A steer that looked while its run worked, and was queued after the run settled, has no run.

use std::future::{pending, ready};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

use nyaaai_agentic::conversation::conversation::{
    ConversationDeps, ConversationEngine, ConversationError, ConversationHost, SendOptions, open,
};
use nyaaai_agentic::lifecycle::lifecycle::{LifecycleDeps, RequestLifecycle, RunRoute};
use nyaaai_agentic::provider::resolver::Planned;
use nyaaai_agentic::thread::entries::empty_thread;
use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::{CountedIds, Ids};
use nyaaai_contract::shapes::conversation::{
    ConversationOptions, ConversationRefusal, MessageInput, ToolAnswer, ToolCall,
};
use nyaaai_contract::shapes::history::VisibleFile;
use nyaaai_contract::shapes::model::ModelUse;
use nyaaai_contract::shapes::reminder::Reminder;
use nyaaai_contract::shapes::thread::{Thread, TurnOutcome};
use nyaaai_contract::shapes::thread_event::ThreadEvent;
use nyaaai_contract::shapes::usage::CallTag;
use nyaaai_contract::time::Scheduler;
use nyaaai_process::threads::{Answer, Answered};
use nyaaai_testkit::scheduler::{FakeScheduler, TimerWheel};

/// Set once, waited on by another thread.
type Gate = Arc<Answer<()>>;

struct Engine(RequestLifecycle);

impl ConversationEngine for Engine {
    fn routes<'a>(&'a self, _model: &'a str, _use: &'a ModelUse) -> BoxFuture<'a, Planned> {
        Box::pin(pending())
    }

    fn begin(&self) -> RunRoute {
        self.0.begin()
    }

    fn spawn(&self, _work: BoxFuture<'static, ()>) {}
}

/// Holds the store of `runLive` until `go`.
struct Host {
    reached: Gate,
    go: Gate,
}

impl ConversationHost for Host {
    fn store(
        &self,
        event: &ThreadEvent,
        _thread: &Thread,
    ) -> BoxFuture<'static, Result<(), ConversationError>> {
        if !matches!(event, ThreadEvent::RunLive(_)) {
            return Box::pin(ready(Ok(())));
        }
        self.reached.set(());
        let go = Answered(Arc::clone(&self.go));
        Box::pin(async move {
            go.await;
            Ok(())
        })
    }

    fn state(&self, _run_id: &str) -> BoxFuture<'static, Result<Vec<Reminder>, ConversationError>> {
        Box::pin(ready(Ok(Vec::new())))
    }

    fn call(
        &self,
        _call: &ToolCall,
        _cancel: &CancelToken,
    ) -> BoxFuture<'static, Result<ToolAnswer, ConversationError>> {
        Box::pin(pending())
    }

    fn seen(
        &self,
        _run_id: &str,
        _files: &[VisibleFile],
    ) -> BoxFuture<'static, Result<(), ConversationError>> {
        Box::pin(ready(Ok(())))
    }
}

/// Blocks the armed thread's id until `go`.
struct Held {
    counted: CountedIds,
    armed: Mutex<Option<ThreadId>>,
    reached: Gate,
    go: Gate,
}

impl Ids for Held {
    fn new_id(&self) -> String {
        let armed = *self.armed.lock().unwrap();
        if armed == Some(thread::current().id()) {
            self.reached.set(());
            self.go.wait();
        }
        self.counted.new_id()
    }
}

fn message(text: &str) -> MessageInput {
    MessageInput {
        id: None,
        text: text.to_owned(),
        files: None,
        reminders: None,
        slots: None,
    }
}

fn options() -> ConversationOptions {
    ConversationOptions {
        use_: ModelUse {
            name: "chat".to_owned(),
            requires: Vec::new(),
            hides: true,
        },
        tag: CallTag {
            feature: "chat".to_owned(),
            lane: None,
            folder: None,
        },
        sections: None,
        rules: Vec::new(),
        pinned: None,
        reminders: None,
        mode: None,
        tools: Vec::new(),
        step_cap: None,
        uncached: None,
    }
}

fn block_on<T>(work: impl Future<Output = T>) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(work)
}

#[test]
fn a_steer_queued_after_its_run_settled_has_no_run() {
    let scheduler: Arc<dyn Scheduler> = Arc::new(FakeScheduler::new(Arc::new(TimerWheel::new(0))));
    let lifecycle = RequestLifecycle::new(LifecycleDeps {
        gate: None,
        meter: None,
        retry: None,
        scheduler: Arc::clone(&scheduler),
        budgets: None,
    });
    let host = Arc::new(Host {
        reached: Answer::new(),
        go: Answer::new(),
    });
    let ids = Arc::new(Held {
        counted: CountedIds::new("x"),
        armed: Mutex::new(None),
        reached: Answer::new(),
        go: Answer::new(),
    });
    // No model: the run fails at once.
    let conversation = open(ConversationDeps {
        engine: Arc::new(Engine(lifecycle)),
        host: Arc::clone(&host) as Arc<dyn ConversationHost>,
        scheduler,
        ids: Arc::clone(&ids) as Arc<dyn Ids + Send + Sync>,
        thread: empty_thread("t1".to_owned(), 0.0, None, None),
        options: options(),
        ready: None,
    });

    let sending = {
        let conversation = conversation.clone();
        thread::spawn(move || {
            block_on(conversation.send(message("Hello."), SendOptions::default()))
        })
    };
    host.reached.wait();
    let steering = {
        let (conversation, ids) = (conversation.clone(), Arc::clone(&ids));
        thread::spawn(move || {
            *ids.armed.lock().unwrap() = Some(thread::current().id());
            block_on(conversation.steer(message("Late.")))
        })
    };
    ids.reached.wait();
    host.go.set(());
    let sent = sending.join().unwrap().unwrap().unwrap();
    assert_eq!(sent.outcome, TurnOutcome::Failed);

    ids.go.set(());
    let steered = steering.join().unwrap();
    assert!(matches!(steered, Ok(Err(ConversationRefusal::NoRun))));
}
