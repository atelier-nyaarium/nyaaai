//! Model details, held while their entry stands.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::shapes::model::{BrowseDetail, BrowseModel, RowIdentity};
use tokio::runtime::Handle;
use tokio::sync::watch;

use crate::models::row_key::{parse_row_key_text, served_id_of};
use crate::provider::incarnation::Incarnation;
use crate::provider::kind::Browser;

/// A read's answer: none, or the detail.
type Answer = watch::Receiver<Option<Option<BrowseDetail>>>;

#[derive(Clone)]
enum Held {
    Running(Answer),
    Done(BrowseDetail),
}

struct Bucket {
    incarnation: Weak<Incarnation>,
    details: HashMap<String, Held>,
}

/// What a read found for its entry.
#[derive(Debug, Clone, PartialEq)]
pub enum DetailRead {
    /// The detail was read.
    Shown(BrowseDetail),
    /// It did not load; the next read retries.
    Failed,
    /// The entry changed or left.
    Changed,
}

enum Waiting {
    Done(BrowseDetail),
    Running(Answer),
    Started(watch::Sender<Option<Option<BrowseDetail>>>, Answer),
}

/// Waits for the request's one answer.
async fn wait_answer(answer: &mut Answer) -> Result<Option<BrowseDetail>, ()> {
    match answer.wait_for(Option::is_some).await {
        Ok(held) => Ok(held.clone().flatten()),
        Err(_) => Err(()),
    }
}

fn locked<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A changed or removed entry drops its details.
pub struct ModelDetails {
    runtime: Handle,
    held: Arc<Mutex<HashMap<u64, Bucket>>>,
}

impl ModelDetails {
    pub fn new(runtime: Handle) -> Self {
        Self {
            runtime,
            held: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Shares one request between readers of one incarnation and key.
    pub async fn read(
        &self,
        incarnation: &Arc<Incarnation>,
        browser: Arc<dyn Browser>,
        key: &str,
    ) -> DetailRead {
        let number = incarnation.number;
        let waiting = {
            let mut held = locked(&self.held);
            // Details of ended incarnations go.
            held.retain(|_, bucket| bucket.incarnation.upgrade().is_some_and(|each| each.live()));
            if !incarnation.live() {
                return DetailRead::Changed;
            }
            let fits = held.get(&number).is_some_and(|bucket| {
                bucket
                    .incarnation
                    .upgrade()
                    .is_some_and(|same| Arc::ptr_eq(&same, incarnation))
            });
            if !fits {
                held.remove(&number);
            }
            let existing = held
                .get(&number)
                .and_then(|bucket| bucket.details.get(key))
                .cloned();
            match existing {
                Some(Held::Done(detail)) => Waiting::Done(detail),
                Some(Held::Running(answer)) => Waiting::Running(answer),
                None => {
                    let (send, answer) = watch::channel(None);
                    let bucket = held.entry(number).or_insert_with(|| Bucket {
                        incarnation: Arc::downgrade(incarnation),
                        details: HashMap::new(),
                    });
                    bucket
                        .details
                        .insert(key.to_owned(), Held::Running(answer.clone()));
                    Waiting::Started(send, answer)
                }
            }
        };
        let (detail, closed) = match waiting {
            Waiting::Done(detail) => (Some(detail), false),
            Waiting::Running(mut answer) => match wait_answer(&mut answer).await {
                Ok(detail) => (detail, false),
                Err(()) => (None, true),
            },
            Waiting::Started(send, mut answer) => {
                let held = Arc::clone(&self.held);
                let key = key.to_owned();
                let page = Arc::downgrade(incarnation);
                self.runtime.spawn(async move {
                    let detail = read_detail(browser, &key, CancelToken::new()).await;
                    let _ = send.send(Some(detail.clone()));
                    let mut buckets = locked(&held);
                    if let Some(bucket) = buckets.get_mut(&number)
                        && Weak::ptr_eq(&bucket.incarnation, &page)
                    {
                        match detail {
                            Some(detail) => {
                                bucket.details.insert(key, Held::Done(detail));
                            }
                            None => {
                                bucket.details.remove(&key);
                            }
                        }
                    }
                });
                match wait_answer(&mut answer).await {
                    Ok(detail) => (detail, false),
                    Err(()) => (None, true),
                }
            }
        };
        if closed {
            self.forget(incarnation, key);
        }
        if !incarnation.live() {
            return DetailRead::Changed;
        }
        match detail {
            Some(detail) => DetailRead::Shown(detail),
            None => DetailRead::Failed,
        }
    }

    /// A request whose sender went is not kept.
    fn forget(&self, incarnation: &Arc<Incarnation>, key: &str) {
        let mut held = locked(&self.held);
        let page = Arc::downgrade(incarnation);
        if let Some(bucket) = held.get_mut(&incarnation.number)
            && Weak::ptr_eq(&bucket.incarnation, &page)
            && matches!(bucket.details.get(key), Some(Held::Running(_)))
        {
            bucket.details.remove(key);
        }
    }
}

/// Only a listed model is asked for.
async fn read_detail(
    browser: Arc<dyn Browser>,
    key: &str,
    cancel: CancelToken,
) -> Option<BrowseDetail> {
    let identity = parse_row_key_text(key)?;
    if matches!(identity, RowIdentity::Curated(_)) {
        return None;
    }
    let listed: Option<Vec<BrowseModel>> = browser.list(false).await.ok().flatten();
    if !listed?.iter().any(|model| model.id == key) {
        return None;
    }
    let id = served_id_of(&identity)?;
    browser.detail(id, &cancel).await.ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use std::future::{Future, poll_fn};
    use std::task::Poll;

    use nyaaai_contract::future::BoxFuture;
    use nyaaai_contract::provider_list::ProviderList;
    use nyaaai_contract::shapes::model::{BrowseModelPrice, BrowseModelTools};
    use nyaaai_contract::shapes::provider::{ProviderEntry, ProviderKindName};
    use nyaaai_testkit::scripted_ports::{ScriptedEntryKeys, ScriptedProviderList};

    use crate::provider::incarnation::EntryRegistry;
    use crate::provider::kind::KindError;

    const KEY: &str = "local:box1/acme:7b";

    /// Polls both readers together, as two callers would.
    async fn both(
        first: impl Future<Output = DetailRead>,
        second: impl Future<Output = DetailRead>,
    ) -> (DetailRead, DetailRead) {
        let mut first = std::pin::pin!(first);
        let mut second = std::pin::pin!(second);
        let mut one = None;
        let mut two = None;
        poll_fn(move |cx| {
            if one.is_none()
                && let Poll::Ready(held) = first.as_mut().poll(cx)
            {
                one = Some(held);
            }
            if two.is_none()
                && let Poll::Ready(held) = second.as_mut().poll(cx)
            {
                two = Some(held);
            }
            match (&one, &two) {
                (Some(one), Some(two)) => Poll::Ready((one.clone(), two.clone())),
                _ => Poll::Pending,
            }
        })
        .await
    }

    fn entry(url: &str) -> ProviderEntry {
        ProviderEntry {
            id: "box1".to_owned(),
            kind: ProviderKindName::Ollama,
            label: "Desk".to_owned(),
            plan: None,
            url: Some(url.to_owned()),
            extra_usage: None,
        }
    }

    fn listed() -> BrowseModel {
        BrowseModel {
            id: KEY.to_owned(),
            display: "box1/acme:7b".to_owned(),
            label: "Acme 7B".to_owned(),
            curated: false,
            description: String::new(),
            context: None,
            inputs: Vec::new(),
            outputs: Vec::new(),
            parameters: Vec::new(),
            price: BrowseModelPrice::Unknown,
            tools: BrowseModelTools::Ok,
            retestable: None,
            family: None,
        }
    }

    fn detail() -> BrowseDetail {
        BrowseDetail {
            hosts: None,
            max_output: Some(1.0),
            efforts: None,
            choice: None,
            cache: None,
            retention: None,
        }
    }

    #[derive(Default)]
    struct TestBrowser {
        details: AtomicUsize,
    }

    impl Browser for TestBrowser {
        fn list(&self, _fresh: bool) -> BoxFuture<'_, Result<Option<Vec<BrowseModel>>, KindError>> {
            Box::pin(async { Ok(Some(vec![listed()])) })
        }

        fn detail<'a>(
            &'a self,
            _id: &'a str,
            _cancel: &'a CancelToken,
        ) -> BoxFuture<'a, Result<Option<BrowseDetail>, KindError>> {
            Box::pin(async {
                self.details.fetch_add(1, Ordering::SeqCst);
                Ok(Some(detail()))
            })
        }
    }

    #[test]
    fn two_readers_share_a_request_and_a_changed_entry_answers_changed() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime");
        let scripted = Arc::new(ScriptedProviderList::new(vec![entry(
            "http://127.0.0.1:11434",
        )]));
        let list: Arc<dyn ProviderList> = scripted.clone();
        let keys = ScriptedEntryKeys::new();
        let registry = EntryRegistry::new(list, &keys);
        let incarnation = registry.incarnation("box1").expect("the entry");
        let details = ModelDetails::new(runtime.handle().clone());
        let browser = Arc::new(TestBrowser::default());
        let page: Arc<dyn Browser> = browser.clone();
        runtime.block_on(async {
            let (first, second) = both(
                details.read(&incarnation, Arc::clone(&page), KEY),
                details.read(&incarnation, Arc::clone(&page), KEY),
            )
            .await;
            assert_eq!(first, DetailRead::Shown(detail()));
            assert_eq!(second, DetailRead::Shown(detail()));
        });
        assert_eq!(browser.details.load(Ordering::SeqCst), 1);
        scripted.set(vec![entry("http://127.0.0.1:11435")]);
        runtime.block_on(async {
            assert_eq!(
                details.read(&incarnation, page, KEY).await,
                DetailRead::Changed
            );
        });
        assert_eq!(browser.details.load(Ordering::SeqCst), 1);
    }
}
