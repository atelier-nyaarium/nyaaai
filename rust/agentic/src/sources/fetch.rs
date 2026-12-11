//! A source's files read from where they are, and held under their hash.

use std::sync::Arc;

use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::shapes::sources::{
    FetchRefusal, FetchRefused, FetchedSource, PlaceLocal, SourceKind, StoreCaps,
};
use nyaaai_process::folder::{Folder, FolderFault};

use crate::sources::parse::{MARKETPLACE_FILE, PLUGIN_FILE, SKILLS_FOLDER, holds_kind, kind_of};
use crate::sources::store::{Holding, list_tree, refusal, size_of};

/// A source's files, wherever they are. Paths are under the source's root.
pub trait Reader: Send + Sync {
    /// The commit read, where there is one.
    fn sha(&self) -> Option<&str> {
        None
    }

    /// `missing` for no file there.
    fn read(&self, path: &str, max_bytes: usize) -> BoxFuture<'_, Result<Vec<u8>, FetchRefused>>;

    /// Every file. `tooManyFiles` past `max`.
    fn list(&self, max: usize) -> BoxFuture<'_, Result<Vec<String>, FetchRefused>>;
}

#[derive(Clone)]
pub struct StorePorts {
    /// Where content is held.
    pub store: Arc<dyn Folder>,
    /// A folder name no other fetch into the store uses.
    pub temp: Arc<dyn Fn() -> String + Send + Sync>,
}

/// Opens a local place's folder, when there is one.
pub type OpenFolder =
    Arc<dyn Fn(&str) -> BoxFuture<'static, Option<Arc<dyn Folder>>> + Send + Sync>;

#[derive(Clone)]
pub struct LocalPorts {
    pub store: StorePorts,
    /// The folder at a local place's path. Undefined: none there.
    pub open: OpenFolder,
}

/// A fetched source, or why there is none.
pub type Fetched = Result<FetchedSource, FetchRefused>;

enum Wanted {
    One {
        what: SourceKind,
        path: String,
        bytes: Vec<u8>,
    },
    Many {
        what: SourceKind,
        paths: Vec<String>,
    },
}

pub struct LocalReader {
    folder: Arc<dyn Folder>,
}

/// The most files listed of a source that is held in part.
const LISTED_WHOLE: usize = 50_000;

pub fn local_reader(folder: Arc<dyn Folder>) -> LocalReader {
    LocalReader { folder }
}

impl Reader for LocalReader {
    fn read(&self, path: &str, max_bytes: usize) -> BoxFuture<'_, Result<Vec<u8>, FetchRefused>> {
        let folder = Arc::clone(&self.folder);
        let path = path.to_owned();
        Box::pin(async move {
            match folder.read(&path, max_bytes) {
                Ok(bytes) => Ok(bytes),
                Err(fault) => {
                    let why = match fault {
                        FolderFault::Missing => FetchRefusal::Missing,
                        FolderFault::TooLarge { .. } => FetchRefusal::TooLarge,
                        _ => FetchRefusal::Unreadable,
                    };
                    Err(refusal(why, Some(&path)))
                }
            }
        })
    }

    fn list(&self, max: usize) -> BoxFuture<'_, Result<Vec<String>, FetchRefused>> {
        let folder = Arc::clone(&self.folder);
        Box::pin(async move {
            let Some(listed) = list_tree(&*folder, ".", max) else {
                return Err(refusal(FetchRefusal::Unreadable, None));
            };
            if listed.more {
                Err(refusal(FetchRefusal::TooManyFiles, None))
            } else {
                Ok(listed.files)
            }
        })
    }
}

async fn wanted(
    reader: &dyn Reader,
    as_: Option<SourceKind>,
    caps: &StoreCaps,
) -> Result<Wanted, FetchRefused> {
    if as_.is_none() || as_ == Some(SourceKind::Marketplace) {
        match reader
            .read(MARKETPLACE_FILE, size_of(caps.file_bytes))
            .await
        {
            Ok(bytes) => {
                return Ok(Wanted::One {
                    what: SourceKind::Marketplace,
                    path: MARKETPLACE_FILE.to_owned(),
                    bytes,
                });
            }
            Err(refused) if refused.why == FetchRefusal::Missing => {
                if as_ == Some(SourceKind::Marketplace) {
                    return Err(refusal(FetchRefusal::NotSource, None));
                }
            }
            Err(refused) => return Err(refused),
        }
    }
    let listed = reader.list(size_of(caps.files)).await?;
    let what = as_.or_else(|| kind_of(&listed));
    let Some(what) = what else {
        return Err(refusal(FetchRefusal::NotSource, None));
    };
    if !holds_kind(&listed, what) {
        return Err(refusal(FetchRefusal::NotSource, None));
    }
    Ok(Wanted::Many {
        what,
        paths: listed,
    })
}

/// A plugin read in part: its manifest, and the named folders under `skills`.
struct Narrowed<'a> {
    reader: &'a dyn Reader,
    kept: Vec<String>,
}

impl<'a> Narrowed<'a> {
    fn new(reader: &'a dyn Reader, skills: &[String]) -> Self {
        Self {
            reader,
            kept: skills
                .iter()
                .map(|name| format!("{SKILLS_FOLDER}/{name}/"))
                .collect(),
        }
    }
}

impl Reader for Narrowed<'_> {
    fn sha(&self) -> Option<&str> {
        self.reader.sha()
    }

    fn read(&self, path: &str, max_bytes: usize) -> BoxFuture<'_, Result<Vec<u8>, FetchRefused>> {
        let reader = self.reader;
        let path = path.to_owned();
        Box::pin(async move { reader.read(&path, max_bytes).await })
    }

    fn list(&self, max: usize) -> BoxFuture<'_, Result<Vec<String>, FetchRefused>> {
        Box::pin(async move {
            let listed = self.reader.list(LISTED_WHOLE).await?;
            let files: Vec<String> = listed
                .into_iter()
                .filter(|file| {
                    file == PLUGIN_FILE || self.kept.iter().any(|under| file.starts_with(under))
                })
                .collect();
            if files.len() > max {
                Err(refusal(FetchRefusal::TooManyFiles, None))
            } else {
                Ok(files)
            }
        })
    }
}

/// `as`: the kind the source must be. With none, it is the first kind its files make it.
/// `skills`: the folders under `skills` to hold, of a plugin its marketplace lists in part.
pub async fn fetch_from(
    reader: &dyn Reader,
    ports: &StorePorts,
    as_: Option<SourceKind>,
    caps: &StoreCaps,
    skills: Option<&[String]>,
) -> Fetched {
    let narrowed;
    let reader: &dyn Reader = match skills {
        None => reader,
        Some(names) => {
            narrowed = Narrowed::new(reader, names);
            &narrowed
        }
    };
    let wanted = wanted(reader, as_, caps).await?;
    let mut holding = Holding::begin(Arc::clone(&ports.store), &(ports.temp)(), caps)?;
    let what = match wanted {
        Wanted::One { what, path, bytes } => {
            holding.take(&path, &bytes)?;
            what
        }
        Wanted::Many { what, paths } => {
            for path in paths {
                match reader.read(&path, size_of(caps.file_bytes)).await {
                    Ok(bytes) => holding.take(&path, &bytes)?,
                    Err(refused) => {
                        let why = if refused.why == FetchRefusal::Missing {
                            FetchRefusal::Unreadable
                        } else {
                            refused.why
                        };
                        return Err(holding.refuse(refusal(why, Some(&path))));
                    }
                }
            }
            what
        }
    };
    let held = holding.finish()?;
    Ok(FetchedSource {
        what,
        hash: held.hash,
        files: held.files,
        sha: reader.sha().map(str::to_owned),
    })
}

pub async fn fetch_local(
    ports: &LocalPorts,
    place: &PlaceLocal,
    as_: Option<SourceKind>,
    caps: &StoreCaps,
    skills: Option<&[String]>,
) -> Fetched {
    let folder = (ports.open)(&place.path).await;
    let Some(folder) = folder else {
        return Err(refusal(FetchRefusal::Missing, None));
    };
    fetch_from(&local_reader(folder), &ports.store, as_, caps, skills).await
}
