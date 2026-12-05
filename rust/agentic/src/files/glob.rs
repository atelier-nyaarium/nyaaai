//! Plain names and globs.

use nyaaai_contract::text::ascii_lower;

////////////////////////////////
//  Interfaces & Types

#[derive(Debug, Clone, PartialEq, Eq)]
enum GlobStep {
    Text(Vec<u8>),
    /// A run without `/`.
    Star,
    /// Any run.
    Any,
    /// Empty or slash-terminated run.
    Dirs,
    /// Empty or slash-prefixed run.
    Tail,
}

/// Whole-path, ASCII-case-insensitive match.
#[derive(Debug, Clone)]
pub struct GlobMatcher {
    steps: Vec<GlobStep>,
}

/// Substring names; whole-name/path globs.
#[derive(Debug, Clone)]
pub struct NameMatcher {
    whole: bool,
    kind: NameKind,
}

#[derive(Debug, Clone)]
enum NameKind {
    Glob(GlobMatcher),
    Part(String),
}

////////////////////////////////
//  Constants

const SLASH: u8 = b'/';
const STAR: u8 = b'*';

////////////////////////////////
//  Functions & Helpers

// `*` stays within parts; `**` crosses and may be empty beside `/`.
// Nonstars are literal bytes.
fn glob_steps(glob: &[u8]) -> Vec<GlobStep> {
    let mut steps = Vec::new();
    let mut text = Vec::new();
    let push = |steps: &mut Vec<GlobStep>, text: &mut Vec<u8>, step: GlobStep| {
        if !text.is_empty() {
            steps.push(GlobStep::Text(std::mem::take(text)));
        }
        steps.push(step);
    };
    let at_is = |at: usize, byte: u8| glob.get(at) == Some(&byte);
    let stars = |from: usize| at_is(from, STAR) && at_is(from + 1, STAR);
    let mut at = 0;
    while at < glob.len() {
        let byte = glob[at];
        if byte == SLASH && stars(at + 1) {
            if at_is(at + 3, SLASH) {
                text.push(SLASH);
                push(&mut steps, &mut text, GlobStep::Dirs);
                at += 3;
            } else {
                push(&mut steps, &mut text, GlobStep::Tail);
                at += 2;
            }
        } else if byte != STAR {
            text.push(byte);
        } else if !stars(at) {
            push(&mut steps, &mut text, GlobStep::Star);
        } else if at_is(at + 2, SLASH) {
            push(&mut steps, &mut text, GlobStep::Dirs);
            at += 2;
        } else {
            push(&mut steps, &mut text, GlobStep::Any);
            at += 1;
        }
        at += 1;
    }
    if !text.is_empty() {
        steps.push(GlobStep::Text(text));
    }
    steps
}

/// Tracks each endpoint once.
fn takes(steps: &[GlobStep], path: &[u8]) -> bool {
    let end = path.len();
    let mut reach = vec![false; end + 1];
    reach[0] = true;
    for step in steps {
        let mut next = vec![false; end + 1];
        // Carries an earlier reach.
        let mut open = false;
        for (at, &reached) in reach.iter().enumerate() {
            let slash = path.get(at) == Some(&SLASH);
            match step {
                GlobStep::Text(text) => {
                    if reached && path[at..].starts_with(text) {
                        next[at + text.len()] = true;
                    }
                }
                GlobStep::Star => {
                    open |= reached;
                    next[at] = open;
                    if slash {
                        open = false;
                    }
                }
                GlobStep::Any => {
                    open |= reached;
                    next[at] = open;
                }
                GlobStep::Dirs => {
                    open |= reached;
                    next[at] |= reached;
                    if open && slash {
                        next[at + 1] = true;
                    }
                }
                GlobStep::Tail => {
                    next[at] = open || reached;
                    open |= reached && slash;
                }
            }
        }
        reach = next;
    }
    reach[end]
}

impl GlobMatcher {
    pub fn matches(&self, path: &str) -> bool {
        takes(&self.steps, ascii_lower(path).as_bytes())
    }
}

impl NameMatcher {
    pub fn matches(&self, file: &str) -> bool {
        let target = if self.whole {
            file
        } else {
            file.rsplit('/').next().unwrap_or(file)
        };
        match &self.kind {
            NameKind::Glob(glob) => glob.matches(target),
            NameKind::Part(needle) => ascii_lower(target).contains(needle.as_str()),
        }
    }
}

/// Whole-path, ASCII-case-insensitive glob.
pub fn glob_matcher(glob: &str) -> GlobMatcher {
    GlobMatcher {
        steps: glob_steps(ascii_lower(glob).as_bytes()),
    }
}

/// Plain names substring-match; globs match whole names; `/` selects paths. ASCII-insensitive.
pub fn name_matcher(pattern: &str) -> NameMatcher {
    let kind = if pattern.contains('*') {
        NameKind::Glob(glob_matcher(pattern))
    } else {
        NameKind::Part(ascii_lower(pattern))
    };
    NameMatcher {
        whole: pattern.contains('/'),
        kind,
    }
}
