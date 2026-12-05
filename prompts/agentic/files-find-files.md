Find files by name. Names only, never contents.

A plain name matches part of a file name; `*` and `**` make a glob. With a slash, either matches the whole path.
Letter case is ignored for A to Z.
Skips `node_modules`. Enters `.git` only when the pattern names it.
