//! A GitHub repository's files, read at one commit with no clone.

use std::sync::Arc;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::fetch::{
    Budget, BudgetBound, BudgetName, Budgets, Chunks, Fetch, FetchError, FetchRequest,
    FetchResponse, Method,
};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::headers::header_of;
use nyaaai_contract::json::{Object, parse_json};
use nyaaai_contract::shapes::sources::{
    FetchRefusal, FetchRefused, PlaceGithub, SourceKind, StoreCaps,
};
use nyaaai_contract::shapes::step::HeaderList;
use nyaaai_contract::text::{encode_path_segment, strict_utf8, trim_text};
use nyaaai_contract::url::parse_url;

use crate::kinds::readers::{field_of, fields_of, text_field};
use crate::sources::fetch::{Fetched, Reader, StorePorts, fetch_from};
use crate::sources::parse::is_sha;
use crate::sources::store::{left_out, refusal};

/// A GitHub repository's place.
pub type GitHubPlace = PlaceGithub;

pub struct GitHubPorts {
    pub fetch: Arc<dyn Fetch>,
    /// The consumer's `name/version`.
    pub user_agent: String,
    /// A token for GitHub, when the host holds one.
    pub token: Option<Arc<dyn Fn() -> BoxFuture<'static, Option<String>> + Send + Sync>>,
    pub cancel: CancelToken,
    /// Each request's; default the `source` preset.
    pub budget: Option<Budget>,
}

impl Clone for GitHubPorts {
    fn clone(&self) -> Self {
        Self {
            fetch: Arc::clone(&self.fetch),
            user_agent: self.user_agent.clone(),
            token: self.token.clone(),
            cancel: self.cancel.clone(),
            budget: self.budget.clone(),
        }
    }
}

/// A tree's files under it, or its child trees by name.
struct Tree {
    files: Vec<String>,
    trees: Vec<(String, String)>,
    truncated: bool,
}

const API: &str = "https://api.github.com";

const RAW: &str = "https://raw.githubusercontent.com";

/// Hosts a request, or a redirect of one, may go to.
const HOSTS: [&str; 2] = ["api.github.com", "raw.githubusercontent.com"];

const REDIRECTS: [u16; 4] = [301, 302, 307, 308];

const MAX_REDIRECTS: usize = 3;

const MIB: usize = 1024 * 1024;

/// The most an answer of the API is read.
const API_BYTES: usize = 16 * MIB;

const SHA_BYTES: usize = 64;

const JSON_KIND: &str = "application/vnd.github+json";

/// Answers a commit's hash alone.
const SHA_KIND: &str = "application/vnd.github.sha";

const API_VERSION: &str = "2022-11-28";

/// A link, by its mode in a tree.
const LINK_MODE: &str = "120000";

fn encoded(path: &str) -> String {
    path.split('/')
        .map(encode_path_segment)
        .collect::<Vec<_>>()
        .join("/")
}

/// A URL keeps it as written: no part is empty, `.` or `..`.
fn is_plain(path: &str) -> bool {
    path.split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// A refused request by its status. A spent rate limit answers 403 or 429.
fn refused_by(status: u16, headers: &HeaderList) -> FetchRefused {
    if status == 404 {
        return refusal(FetchRefusal::Missing, None);
    }
    let spent = header_of(headers, "x-ratelimit-remaining") == Some("0")
        || header_of(headers, "retry-after").is_some();
    if status == 429 || (status == 403 && spent) {
        return refusal(FetchRefusal::RateLimited, None);
    }
    let why = if status == 401 || status == 403 {
        FetchRefusal::Unauthorized
    } else {
        FetchRefusal::Unreachable
    };
    refusal(why, None)
}

/// Where a redirect leads, if to a host of `HOSTS` over https.
fn redirected(headers: &HeaderList) -> Option<String> {
    let to = header_of(headers, "location")?;
    let parts = parse_url(to)?;
    if parts.scheme == "https" && HOSTS.contains(&parts.host.as_str()) && parts.port.is_empty() {
        Some(to.to_owned())
    } else {
        None
    }
}

async fn body_of(chunks: &mut dyn Chunks, max_bytes: usize) -> Result<Option<Vec<u8>>, FetchError> {
    let mut parts = Vec::new();
    let mut size = 0usize;
    while let Some(chunk) = chunks.next().await? {
        size += chunk.len();
        if size > max_bytes {
            return Ok(None);
        }
        parts.push(chunk);
    }
    Ok(Some(parts.concat()))
}

fn error_refused(error: &FetchError, cancel: &CancelToken) -> FetchRefused {
    if cancel.is_cancelled() {
        return refusal(FetchRefusal::Unreachable, None);
    }
    match error {
        FetchError::Budget(held) if held.bound == BudgetBound::Bytes => {
            refusal(FetchRefusal::TooLarge, None)
        }
        _ => refusal(FetchRefusal::Unreachable, None),
    }
}

/// One file or answer. The token goes only to a host of `HOSTS`.
async fn get(
    ports: &GitHubPorts,
    url: &str,
    accept: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, FetchRefused> {
    let token = match &ports.token {
        Some(read) => read().await,
        None => None,
    };
    let mut headers: HeaderList = vec![
        ("Accept".to_owned(), accept.to_owned()),
        ("User-Agent".to_owned(), ports.user_agent.clone()),
        ("X-GitHub-Api-Version".to_owned(), API_VERSION.to_owned()),
    ];
    if let Some(token) = token {
        headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
    }
    let mut at = url.to_owned();
    for _hop in 0..=MAX_REDIRECTS {
        let budget = ports
            .budget
            .clone()
            .unwrap_or_else(|| Budgets::default().get(BudgetName::Source).clone());
        let request = FetchRequest {
            method: Method::Get,
            url: at.clone(),
            headers: headers.clone(),
            body: None,
            budget,
        };
        let mut response: FetchResponse =
            match ports.fetch.fetch(request, ports.cancel.clone()).await {
                Ok(response) => response,
                Err(error) => return Err(error_refused(&error, &ports.cancel)),
            };
        if REDIRECTS.contains(&response.status) {
            let to = redirected(&response.headers);
            drop(response);
            let Some(to) = to else {
                return Err(refusal(FetchRefusal::Unreachable, None));
            };
            at = to;
            continue;
        }
        if response.status != 200 {
            let refused = refused_by(response.status, &response.headers);
            drop(response);
            return Err(refused);
        }
        match body_of(&mut *response.chunks, max_bytes).await {
            Ok(Some(bytes)) => return Ok(bytes),
            Ok(None) => return Err(refusal(FetchRefusal::TooLarge, None)),
            Err(error) => return Err(error_refused(&error, &ports.cancel)),
        }
    }
    Err(refusal(FetchRefusal::Unreachable, None))
}

/// The commit a place names: its `sha`, or what its `ref` or the default branch is at now.
async fn commit_of(
    ports: &GitHubPorts,
    place: &GitHubPlace,
    repo: &str,
) -> Result<String, FetchRefused> {
    if let Some(sha) = &place.sha {
        return if is_sha(sha) {
            Ok(sha.clone())
        } else {
            Err(refusal(FetchRefusal::Missing, None))
        };
    }
    let got = get(
        ports,
        &format!(
            "{API}/repos/{repo}/commits/{}",
            encoded(place.ref_.as_deref().unwrap_or("HEAD"))
        ),
        SHA_KIND,
        SHA_BYTES,
    )
    .await?;
    let sha = trim_text(strict_utf8(&got).unwrap_or(""));
    if is_sha(sha) {
        Ok(sha.to_owned())
    } else {
        Err(refusal(FetchRefusal::Unreachable, None))
    }
}

fn tree_of(file: &Object) -> Option<Tree> {
    let listed = field_of(file, "tree")?.as_array()?;
    let truncated = matches!(
        field_of(file, "truncated"),
        Some(nyaaai_contract::json::Value::Bool(true))
    );
    let mut tree = Tree {
        files: Vec::new(),
        trees: Vec::new(),
        truncated,
    };
    for item in listed {
        let entry = fields_of(item)?;
        let path = text_field(entry, "path")?;
        let kind = text_field(entry, "type");
        let sha = text_field(entry, "sha");
        if kind == Some("tree") {
            if let Some(sha) = sha {
                tree.trees.push((path.to_owned(), sha.to_owned()));
            }
        } else if kind == Some("blob") && text_field(entry, "mode") != Some(LINK_MODE) {
            tree.files.push(path.to_owned());
        }
    }
    Some(tree)
}

async fn read_tree(
    ports: &GitHubPorts,
    repo: &str,
    sha: &str,
    deep: bool,
) -> Result<Tree, FetchRefused> {
    let got = get(
        ports,
        &format!(
            "{API}/repos/{repo}/git/trees/{sha}{}",
            if deep { "?recursive=1" } else { "" }
        ),
        JSON_KIND,
        API_BYTES,
    )
    .await?;
    let Some(parsed) = parse_json(strict_utf8(&got).unwrap_or("")) else {
        return Err(refusal(FetchRefusal::Unreachable, None));
    };
    let Some(file) = fields_of(&parsed) else {
        return Err(refusal(FetchRefusal::Unreachable, None));
    };
    match tree_of(file) {
        Some(tree) => Ok(tree),
        None => Err(refusal(FetchRefusal::Unreachable, None)),
    }
}

/// Every file under a place's folder. One request, where the whole repository's tree comes untruncated.
/// Where it does not, the folder's own tree is found a level at a time and read alone.
async fn files_of(
    ports: &GitHubPorts,
    repo: &str,
    sha: &str,
    folder: &str,
    max: usize,
) -> Result<Vec<String>, FetchRefused> {
    let whole = read_tree(ports, repo, sha, true).await?;
    let mut tree = whole;
    let mut under = if folder.is_empty() {
        String::new()
    } else {
        format!("{folder}/")
    };
    if tree.truncated && !folder.is_empty() {
        let mut at = sha.to_owned();
        for part in folder.split('/') {
            let level = read_tree(ports, repo, &at, false).await?;
            let Some(next) = level
                .trees
                .iter()
                .rev()
                .find(|(name, _)| name == part)
                .map(|(_, sha)| sha.clone())
            else {
                return Err(refusal(FetchRefusal::Missing, None));
            };
            at = next;
        }
        let own = read_tree(ports, repo, &at, true).await?;
        tree = own;
        under = String::new();
    }
    if tree.truncated {
        return Err(refusal(FetchRefusal::TooManyFiles, None));
    }
    let files: Vec<String> = tree
        .files
        .iter()
        .filter(|path| path.starts_with(&under))
        .map(|path| path[under.len()..].to_owned())
        .filter(|path| !left_out(path))
        .collect();
    if !under.is_empty() && files.is_empty() {
        return Err(refusal(FetchRefusal::Missing, None));
    }
    if files.len() > max {
        Err(refusal(FetchRefusal::TooManyFiles, None))
    } else {
        Ok(files)
    }
}

pub struct GitHubReader {
    ports: GitHubPorts,
    repo: String,
    sha: String,
    folder: String,
    root: String,
}

impl Reader for GitHubReader {
    fn sha(&self) -> Option<&str> {
        Some(&self.sha)
    }

    fn read(&self, path: &str, max_bytes: usize) -> BoxFuture<'_, Result<Vec<u8>, FetchRefused>> {
        let ports = self.ports.clone();
        let url = format!("{}{}", self.root, encoded(path));
        let path = path.to_owned();
        Box::pin(async move {
            if !is_plain(&path) {
                return Err(refusal(FetchRefusal::BadPath, Some(&path)));
            }
            match get(&ports, &url, "*/*", max_bytes).await {
                Ok(bytes) => Ok(bytes),
                Err(refused) => Err(refusal(refused.why, Some(&path))),
            }
        })
    }

    fn list(&self, max: usize) -> BoxFuture<'_, Result<Vec<String>, FetchRefused>> {
        let ports = self.ports.clone();
        let repo = self.repo.clone();
        let sha = self.sha.clone();
        let folder = self.folder.clone();
        Box::pin(async move { files_of(&ports, &repo, &sha, &folder, max).await })
    }
}

/// Resolves the place's commit, then reads at it.
pub async fn git_hub_reader(
    ports: &GitHubPorts,
    place: &GitHubPlace,
) -> Result<GitHubReader, FetchRefused> {
    // A part a URL would fold names another repository.
    let mut named = vec![place.owner.as_str(), place.repo.as_str()];
    if let Some(ref_) = &place.ref_ {
        named.push(ref_);
    }
    if let Some(path) = &place.path {
        named.push(path);
    }
    if !named.iter().all(|part| is_plain(part)) {
        return Err(refusal(FetchRefusal::Missing, None));
    }
    let repo = format!(
        "{}/{}",
        encode_path_segment(&place.owner),
        encode_path_segment(&place.repo)
    );
    let sha = commit_of(ports, place, &repo).await?;
    let folder = place.path.clone().unwrap_or_default();
    let root = format!(
        "{RAW}/{repo}/{sha}/{}",
        if folder.is_empty() {
            String::new()
        } else {
            format!("{}/", encoded(&folder))
        }
    );
    Ok(GitHubReader {
        ports: ports.clone(),
        repo,
        sha,
        folder,
        root,
    })
}

pub async fn fetch_github(
    ports: &GitHubPorts,
    store: &StorePorts,
    place: &GitHubPlace,
    as_: Option<SourceKind>,
    caps: &StoreCaps,
    skills: Option<&[String]>,
) -> Fetched {
    let reader = git_hub_reader(ports, place).await?;
    fetch_from(&reader, store, as_, caps, skills).await
}
