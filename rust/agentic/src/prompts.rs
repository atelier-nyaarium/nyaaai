//! Generated from prompts/agentic by scripts/contract.ts. Do not edit.

/// prompts/agentic/answer-correction.md
pub fn answer_correction(issues: &str) -> String {
    [
        "The answer does not match its schema:\u{a}",
        issues,
        "\u{a}\u{a}Send the whole corrected answer.",
    ]
    .concat()
}

/// prompts/agentic/answer-not-json.md
pub const ANSWER_NOT_JSON: &str = "The answer is not valid JSON.";

/// prompts/agentic/cancelled-fix.md
pub const CANCELLED_FIX: &str = "End your turn.";

/// prompts/agentic/cancelled.md
pub fn cancelled(name: &str) -> String {
    ["", name, " was cancelled."].concat()
}

/// prompts/agentic/crashed-fix.md
pub const CRASHED_FIX: &str = "Check the current state, then retry.";

/// prompts/agentic/crashed.md
pub fn crashed(name: &str, message: &str) -> String {
    ["", name, " failed: ", message, ""].concat()
}

/// prompts/agentic/drift-changed.md
pub fn drift_changed(count: &str) -> String {
    ["", count, " changed"].concat()
}

/// prompts/agentic/drift-new.md
pub fn drift_new(count: &str) -> String {
    ["", count, " new"].concat()
}

/// prompts/agentic/drift-removed.md
pub fn drift_removed(count: &str) -> String {
    ["", count, " removed"].concat()
}

/// prompts/agentic/file-bad-pattern-fix.md
pub const FILE_BAD_PATTERN_FIX: &str = "Correct the regex.";

/// prompts/agentic/file-bad-pattern.md
pub fn file_bad_pattern(reason: &str) -> String {
    ["Invalid pattern: ", reason, "."].concat()
}

/// prompts/agentic/file-binary-fix.md
pub const FILE_BINARY_FIX: &str = "Use text files only.";

/// prompts/agentic/file-binary.md
pub fn file_binary(path: &str) -> String {
    ["", path, " is binary."].concat()
}

/// prompts/agentic/file-changed-since-read-fix.md
pub const FILE_CHANGED_SINCE_READ_FIX: &str = "Read it again with read_file.";

/// prompts/agentic/file-changed-since-read.md
pub fn file_changed_since_read(path: &str) -> String {
    ["", path, " changed since its last read."].concat()
}

/// prompts/agentic/file-edit-no-change-fix.md
pub const FILE_EDIT_NO_CHANGE_FIX: &str = "Send the text that should change.";

/// prompts/agentic/file-edit-no-change.md
pub fn file_edit_no_change(path: &str) -> String {
    ["The new text for ", path, " equals the old text."].concat()
}

/// prompts/agentic/file-edit-not-found-fix.md
pub const FILE_EDIT_NOT_FOUND_FIX: &str =
    "Copy it exactly from read_file, without the line numbers.";

/// prompts/agentic/file-edit-not-found.md
pub fn file_edit_not_found(path: &str) -> String {
    ["The old text is not in ", path, "."].concat()
}

/// prompts/agentic/file-edit-not-unique-fix.md
pub const FILE_EDIT_NOT_UNIQUE_FIX: &str =
    "Include nearby lines to make it unique, or set replaceAll.";

/// prompts/agentic/file-edit-not-unique.md
pub fn file_edit_not_unique(path: &str, count: &str) -> String {
    ["The old text is in ", path, " ", count, " times."].concat()
}

/// prompts/agentic/file-exists-fix.md
pub const FILE_EXISTS_FIX: &str = "Use write_file to change it.";

/// prompts/agentic/file-exists.md
pub fn file_exists(path: &str) -> String {
    ["", path, " already exists."].concat()
}

/// prompts/agentic/file-io-failed-fix.md
pub const FILE_IO_FAILED_FIX: &str = "Check the path and its permissions, then retry.";

/// prompts/agentic/file-io-failed.md
pub fn file_io_failed(path: &str, code: &str) -> String {
    ["The file system refused ", path, ": ", code, "."].concat()
}

/// prompts/agentic/file-missing-fix.md
pub const FILE_MISSING_FIX: &str = "Use create_file, or check the path with list_folder.";

/// prompts/agentic/file-missing.md
pub fn file_missing(path: &str) -> String {
    ["", path, " does not exist."].concat()
}

/// prompts/agentic/file-mixed-endings-fix.md
pub const FILE_MIXED_ENDINGS_FIX: &str = "Ask the owner to normalize its line endings, then retry.";

/// prompts/agentic/file-mixed-endings.md
pub fn file_mixed_endings(path: &str) -> String {
    ["", path, " has mixed line endings."].concat()
}

/// prompts/agentic/file-not-file-fix.md
pub const FILE_NOT_FILE_FIX: &str = "List it with list_folder.";

/// prompts/agentic/file-not-file.md
pub fn file_not_file(path: &str) -> String {
    ["", path, " is not a file."].concat()
}

/// prompts/agentic/file-not-folder-fix.md
pub const FILE_NOT_FOLDER_FIX: &str = "List its parent folder to find the right path.";

/// prompts/agentic/file-not-folder.md
pub fn file_not_folder(path: &str) -> String {
    ["", path, " is not a folder."].concat()
}

/// prompts/agentic/file-not-read-fix.md
pub const FILE_NOT_READ_FIX: &str = "Read it with read_file, then retry.";

/// prompts/agentic/file-not-read.md
pub fn file_not_read(path: &str) -> String {
    ["No current read of ", path, "."].concat()
}

/// prompts/agentic/file-not-utf8-fix.md
pub const FILE_NOT_UTF8_FIX: &str = "Use UTF-8 text files only.";

/// prompts/agentic/file-not-utf8.md
pub fn file_not_utf8(path: &str) -> String {
    ["", path, " is not valid UTF-8 text."].concat()
}

/// prompts/agentic/file-null-character-fix.md
pub const FILE_NULL_CHARACTER_FIX: &str = "Send text without one.";

/// prompts/agentic/file-null-character.md
pub fn file_null_character(path: &str) -> String {
    ["The text for ", path, " has a null character."].concat()
}

/// prompts/agentic/file-outside-root-fix.md
pub const FILE_OUTSIDE_ROOT_FIX: &str = "Use a path inside the folder.";

/// prompts/agentic/file-outside-root.md
pub fn file_outside_root(path: &str) -> String {
    ["", path, " resolves outside the folder."].concat()
}

/// prompts/agentic/file-page-cut.md
pub fn file_page_cut(to: &str, of: &str, next: &str) -> String {
    [
        "Stopped at line ",
        to,
        " of ",
        of,
        " to fit. Continue with `offset` ",
        next,
        ".",
    ]
    .concat()
}

/// prompts/agentic/file-partial-read-fix.md
pub const FILE_PARTIAL_READ_FIX: &str =
    "Read it whole with read_file, or change lines with edit_file.";

/// prompts/agentic/file-partial-read.md
pub fn file_partial_read(path: &str) -> String {
    ["This run read only part of ", path, "."].concat()
}

/// prompts/agentic/file-secret-fix.md
pub const FILE_SECRET_FIX: &str = "Ask the owner for what you need from it.";

/// prompts/agentic/file-secret.md
pub fn file_secret(path: &str) -> String {
    ["", path, " is kept from this agent."].concat()
}

/// prompts/agentic/file-text-too-large.md
pub fn file_text_too_large(path: &str, bytes: &str, limit: &str) -> String {
    [
        "The text for ",
        path,
        " is ",
        bytes,
        " bytes, over the ",
        limit,
        "-byte limit.",
    ]
    .concat()
}

/// prompts/agentic/file-too-large-fix.md
pub const FILE_TOO_LARGE_FIX: &str = "Keep files under the limit.";

/// prompts/agentic/file-too-large.md
pub fn file_too_large(path: &str, bytes: &str, limit: &str) -> String {
    [
        "",
        path,
        " is ",
        bytes,
        " bytes, over the ",
        limit,
        "-byte limit.",
    ]
    .concat()
}

/// prompts/agentic/file-unpaired-surrogates-fix.md
pub const FILE_UNPAIRED_SURROGATES_FIX: &str = "Send valid Unicode text.";

/// prompts/agentic/file-unpaired-surrogates.md
pub fn file_unpaired_surrogates(path: &str) -> String {
    ["The text for ", path, " has unpaired surrogates."].concat()
}

/// prompts/agentic/files-create-file.md
pub const FILES_CREATE_FILE: &str = "Create a file.";

/// prompts/agentic/files-delete-file.md
pub const FILES_DELETE_FILE: &str = "Delete a file. Read it first with `read_file`.";

/// prompts/agentic/files-edit-file.md
pub const FILES_EDIT_FILE: &str = "Replace exact text in a file. Read it first with `read_file`.\u{a}\u{a}`oldText` matches once, without line numbers, unless `replaceAll`.";

/// prompts/agentic/files-find-files.md
pub const FILES_FIND_FILES: &str = "Find files by name. Names only, never contents.\u{a}\u{a}A plain name matches part of a file name; `*` and `**` make a glob. With a slash, either matches the whole path.\u{a}Letter case is ignored for A to Z.\u{a}Skips `node_modules`. Enters `.git` only when the pattern names it.";

/// prompts/agentic/files-grep.md
pub const FILES_GREP: &str = "Search file contents.\u{a}\u{a}One hit per matching line. A pattern never spans lines.\u{a}Patterns are regex, bare or `/source/flags`; add `i` to ignore case.\u{a}Narrow `path` when `scanIncomplete` is true.";

/// prompts/agentic/files-list-folder.md
pub const FILES_LIST_FOLDER: &str = "List files and folders.";

/// prompts/agentic/files-read-file.md
pub const FILES_READ_FILE: &str =
    "Read a file as numbered lines.\u{a}\u{a}Long files: page with `offset` and `limit`.";

/// prompts/agentic/files-write-file.md
pub const FILES_WRITE_FILE: &str = "Replace an existing file's whole text. Read it first with `read_file`.\u{a}\u{a}For a change to some lines, use `edit_file`.";

/// prompts/agentic/history-summary.md
pub fn history_summary(summary: &str) -> String {
    ["# Summary of Older History\u{a}\u{a}", summary, ""].concat()
}

/// prompts/agentic/host-failed-fix.md
pub const HOST_FAILED_FIX: &str = "End your turn and report it.";

/// prompts/agentic/host-failed.md
pub fn host_failed(name: &str, message: &str) -> String {
    ["", name, " could not run: ", message, ""].concat()
}

/// prompts/agentic/input-too-large-fix.md
pub const INPUT_TOO_LARGE_FIX: &str = "Send less per call, or split the input across calls.";

/// prompts/agentic/input-too-large.md
pub fn input_too_large(name: &str, limit: &str) -> String {
    [
        "The arguments for ",
        name,
        " are over the ",
        limit,
        "-byte limit.",
    ]
    .concat()
}

/// prompts/agentic/invalid-input-fix.md
pub fn invalid_input_fix(name: &str) -> String {
    ["Match the input schema of ", name, "."].concat()
}

/// prompts/agentic/invalid-output-fix.md
pub const INVALID_OUTPUT_FIX: &str = "Do not rely on this tool's result; report it as a bug.";

/// prompts/agentic/invalid-output.md
pub fn invalid_output(name: &str) -> String {
    ["", name, " produced output outside its schema."].concat()
}

/// prompts/agentic/malformed-input-fix.md
pub const MALFORMED_INPUT_FIX: &str =
    "Send the arguments as one JSON object matching the input schema.";

/// prompts/agentic/malformed-input.md
pub fn malformed_input(name: &str) -> String {
    ["The arguments for ", name, " are not valid JSON."].concat()
}

/// prompts/agentic/mark-changed.md
pub const MARK_CHANGED: &str = "changed";

/// prompts/agentic/mark-new.md
pub const MARK_NEW: &str = "new";

/// prompts/agentic/next-after-end.md
pub const NEXT_AFTER_END: &str = "next was called after its wrapper ended.";

/// prompts/agentic/no-scripted-answer.md
pub fn no_scripted_answer(name: &str) -> String {
    ["No answer is scripted for ", name, "."].concat()
}

/// prompts/agentic/not-restored.md
pub fn not_restored(reads: &str) -> String {
    ["Not restored: ", reads, ""].concat()
}

/// prompts/agentic/not-run.md
pub const NOT_RUN: &str = "Not run: the run ended to ask first.";

/// prompts/agentic/parked-result.md
pub const PARKED_RESULT: &str = "The run ended here to ask. The next message answers.";

/// prompts/agentic/prompt-section.md
pub fn prompt_section(title: &str, body: &str) -> String {
    ["# ", title, "\u{a}\u{a}", body, ""].concat()
}

/// prompts/agentic/refusal-text.md
pub fn refusal_text(message: &str, fix: &str) -> String {
    ["", message, " Fix: ", fix, ""].concat()
}

/// prompts/agentic/reload-current.md
pub const RELOAD_CURRENT: &str = "The tool list is current.";

/// prompts/agentic/reload-done.md
pub const RELOAD_DONE: &str = "The next step lists the tools as they are now.";

/// prompts/agentic/reload-tools.md
pub const RELOAD_TOOLS: &str = "# Reload Tools\u{a}\u{a}Swap your tool list for the current one. After it, new and changed tools can be called.\u{a}\u{a}The next step re-reads the whole conversation uncached. Call it only when you need a new or changed tool. Does nothing when your list is current.";

/// prompts/agentic/result-cut.md
pub fn result_cut(shown: &str, total: &str) -> String {
    [
        "[cut: ",
        shown,
        " of ",
        total,
        " characters shown. Ask for a smaller part.]",
    ]
    .concat()
}

/// prompts/agentic/result-elided.md
pub const RESULT_ELIDED: &str =
    "[Result elided to fit the context budget. Call the tool again if you need it.]";

/// prompts/agentic/result-unknown.md
pub const RESULT_UNKNOWN: &str = "Result unknown: the run stopped before this call finished.";

/// prompts/agentic/search-full.md
pub fn search_full(title: &str, description: &str, schema: &str) -> String {
    [
        "",
        title,
        "\u{a}\u{a}",
        description,
        "\u{a}\u{a}Input schema: ",
        schema,
        "",
    ]
    .concat()
}

/// prompts/agentic/search-line.md
pub fn search_line(title: &str, summary: &str) -> String {
    ["", title, ": ", summary, ""].concat()
}

/// prompts/agentic/search-marked.md
pub fn search_marked(name: &str, mark: &str) -> String {
    ["", name, " (", mark, ")"].concat()
}

/// prompts/agentic/search-names.md
pub const SEARCH_NAMES: &str = "Tool names to show in full.";

/// prompts/agentic/search-reload-hint.md
pub fn search_reload_hint(reload: &str) -> String {
    ["New and changed tools can be called after ", reload, "."].concat()
}

/// prompts/agentic/search-removed.md
pub fn search_removed(names: &str) -> String {
    ["Removed: ", names, ""].concat()
}

/// prompts/agentic/search-tools.md
pub const SEARCH_TOOLS: &str = "# Search Tools\u{a}\u{a}Your tool list can fall behind: tools get added, changed or removed while you work. This shows the current ones.\u{a}\u{a}- Call it with nothing: every current tool, one line each. New and changed ones are marked.\u{a}- Call it with `names`: the full description and input schema of those tools.\u{a}\u{a}A new or changed tool can be called after `reload_tools`.";

/// prompts/agentic/shell-input-closed-fix.md
pub const SHELL_INPUT_CLOSED_FIX: &str =
    "Continue reading the output with `read_job` or `set_job_reminders`.";

/// prompts/agentic/shell-input-closed.md
pub fn shell_input_closed(job: &str) -> String {
    ["Job ", job, " no longer takes stdin."].concat()
}

/// prompts/agentic/shell-launch-failed-fix.md
pub const SHELL_LAUNCH_FAILED_FIX: &str = "Check the command and cwd.";

/// prompts/agentic/shell-launch-failed.md
pub const SHELL_LAUNCH_FAILED: &str = "The command could not start.";

/// prompts/agentic/shell-line-cut.md
pub fn shell_line_cut(count: &str) -> String {
    ["[", count, " characters cut]"].concat()
}

/// prompts/agentic/shell-list-jobs.md
pub const SHELL_LIST_JOBS: &str = "List your jobs, running and ended.\u{a}\u{a}Each row is the job's status, `command`, `cwd`, and its `reminders` and `mute` while it runs.";

/// prompts/agentic/shell-read-job.md
pub fn shell_read_job(limit: &str, max_wait: &str) -> String {
    ["Read a job's status and recent output since last read.\u{a}\u{a}`job`\u{a}The job's id.\u{a}\u{a}`offset`\u{a}If unset, will follow the last read cursor. Set to peek backwards.\u{a}\u{a}`limit`   Default: ", limit, "\u{a}Number of lines to read. Call read again if limit hit.\u{a}\u{a}`pattern`\u{a}Regex to show only the matching lines. `matches` counts them. Hidden lines are still consumed by the read cursor.\u{a}\u{a}`wait`   Default: 0   Max: ", max_wait, "\u{a}Seconds to wait for the job to end before reading.\u{a}\u{a}Past 1 MiB, the oldest lines are dropped. `dropped` counts them."].concat()
}

/// prompts/agentic/shell-run-command.md
pub fn shell_run_command(
    shell: &str,
    wait: &str,
    max_wait: &str,
    reminders: &str,
    min_reminders: &str,
) -> String {
    ["Run a ", shell, " command as a background job.\u{a}\u{a}`command`\u{a}The command line.\u{a}\u{a}`cwd`   Default: the root\u{a}Folder to run in.\u{a}\u{a}`wait`   Default: ", wait, "   Max: ", max_wait, "\u{a}Seconds to wait for the command, instead of backgrounding it. Good for short commands like git. If the command reads stdin (like `grep foo` with no file), the wait does not end it, and it stays a background job until `write_job` sends `end`.\u{a}\u{a}`reminders`   Default: ", reminders, "   Min: ", min_reminders, "\u{a}Seconds between progress system-reminders. 0 turns off reminders.\u{a}\u{a}`mute`\u{a}Regex to filter out noisy logs in reminders. Hidden lines are still consumed by the read cursor.\u{a}Example: `\\[Event\\]|heartbeat`\u{a}\u{a}Jobs post progress system-reminders with recent `output`. Stop jobs you no longer need with `stop_job`."].concat()
}

/// prompts/agentic/shell-set-job-reminders.md
pub fn shell_set_job_reminders(min_reminders: &str) -> String {
    ["Change a running job's progress reminders.\u{a}\u{a}`job`\u{a}The job's id.\u{a}\u{a}`reminders`   Min: ", min_reminders, "\u{a}Seconds between progress system-reminders, counted from now. 0 turns off reminders. Unset keeps the current one.\u{a}\u{a}`mute`\u{a}Regex to filter out noisy logs in reminders. Hidden lines are still consumed by the read cursor. \"\" unmutes.\u{a}Example: `\\[Event\\]|heartbeat`"].concat()
}

/// prompts/agentic/shell-stop-job.md
pub const SHELL_STOP_JOB: &str =
    "Stop a job and all processes under it.\u{a}\u{a}`job`\u{a}The job's id.";

/// prompts/agentic/shell-too-many-reminders-fix.md
pub const SHELL_TOO_MANY_REMINDERS_FIX: &str = "Start it with `reminders: 0`, stop one of their reminders with `set_job_reminders`, or wait until one ends.";

/// prompts/agentic/shell-too-many-reminders.md
pub fn shell_too_many_reminders(count: &str) -> String {
    ["", count, " jobs are already spamming your inbox."].concat()
}

/// prompts/agentic/shell-uncontained-fix.md
pub const SHELL_UNCONTAINED_FIX: &str = "Tell the user. Do not retry.";

/// prompts/agentic/shell-uncontained.md
pub const SHELL_UNCONTAINED: &str =
    "Commands cannot run here: they would keep running after this app closes.";

/// prompts/agentic/shell-unknown-job-fix.md
pub const SHELL_UNKNOWN_JOB_FIX: &str = "List jobs with `list_jobs`. Old ended jobs are forgotten, and all jobs lost when the host application restarts.";

/// prompts/agentic/shell-unknown-job.md
pub fn shell_unknown_job(job: &str) -> String {
    ["Job ", job, " doesn't exist."].concat()
}

/// prompts/agentic/shell-write-job.md
pub fn shell_write_job(wait: &str, max_wait: &str) -> String {
    ["Send text to a job's stdin.\u{a}\u{a}`job`\u{a}The job's id.\u{a}\u{a}`text`\u{a}Text to send. Does not auto-send line feeds. Send `\\n` when needed.\u{a}\u{a}`end`\u{a}Close stdin after sending.\u{a}\u{a}`wait`   Default: ", wait, "   Max: ", max_wait, "\u{a}Seconds to wait for the job to end after sending.\u{a}\u{a}`output` is the lines since the last read."].concat()
}

/// prompts/agentic/skills-already-loaded-fix.md
pub const SKILLS_ALREADY_LOADED_FIX: &str = "Follow it as loaded.";

/// prompts/agentic/skills-already-loaded.md
pub fn skills_already_loaded(name: &str) -> String {
    ["Skill ", name, " is already loaded."].concat()
}

/// prompts/agentic/skills-current.md
pub fn skills_current(skills: &str) -> String {
    ["Current skills loaded: ", skills, ""].concat()
}

/// prompts/agentic/skills-listing.md
pub fn skills_listing(skills: &str) -> String {
    ["Each skill below contains specialized patterns and instructions for a kind of task. When you encounter a situation where a skill's description applies, load the relevant ones with `load_skill` before moving on.\u{a}\u{a}Example: You realize you are stuck in a bug loop. You need to think critically about how to debug this. You should load the skill called `debug` before writing any more failing code. Then you begin debugging with the knowledge of how to debug properly.\u{a}\u{a}List of skills:\u{a}", skills, ""].concat()
}

/// prompts/agentic/skills-load-skill.md
pub const SKILLS_LOAD_SKILL: &str = "# Load Skill\u{a}\u{a}Load a skill from the list of skills. Follow its guidance and instructions from now on.";

/// prompts/agentic/skills-loaded.md
pub const SKILLS_LOADED: &str =
    "Skill content as below. Follow this guidance and instructions from now on.";

/// prompts/agentic/skills-no-files-fix.md
pub const SKILLS_NO_FILES_FIX: &str = "It has no other files.";

/// prompts/agentic/skills-other-files.md
pub fn skills_other_files(files: &str) -> String {
    [
        "Other files: ",
        files,
        ". Read one with `load_skill` and `file`.",
    ]
    .concat()
}

/// prompts/agentic/skills-unknown-file-fix.md
pub fn skills_unknown_file_fix(files: &str) -> String {
    ["Its other files: ", files, ""].concat()
}

/// prompts/agentic/skills-unknown-file.md
pub fn skills_unknown_file(name: &str, file: &str) -> String {
    ["Skill ", name, " has no file ", file, "."].concat()
}

/// prompts/agentic/skills-unknown-fix.md
pub const SKILLS_UNKNOWN_FIX: &str = "Load one from the list of skills.";

/// prompts/agentic/skills-unknown.md
pub fn skills_unknown(name: &str) -> String {
    ["Skill ", name, " doesn't exist."].concat()
}

/// prompts/agentic/skills-unreadable-fix.md
pub const SKILLS_UNREADABLE_FIX: &str = "Carry on without it, and tell the person.";

/// prompts/agentic/skills-unreadable.md
pub fn skills_unreadable(name: &str) -> String {
    ["Skill ", name, " could not be read."].concat()
}

/// prompts/agentic/summary-input.md
pub fn summary_input(summary: &str, turns: &str, candidates: &str) -> String {
    [
        "<current_summary>\u{a}",
        summary,
        "\u{a}</current_summary>\u{a}\u{a}<removed_turns>\u{a}",
        turns,
        "\u{a}</removed_turns>\u{a}\u{a}<restore_candidates>\u{a}",
        candidates,
        "\u{a}</restore_candidates>",
    ]
    .concat()
}

/// prompts/agentic/summary-restore.md
pub const SUMMARY_RESTORE: &str = "In `restore`, name the reads the agent needs to carry on with Next steps, by their number in the restore candidates, most important first. Take the narrowest read that is enough. Include every file named in Next steps or Open problems. Leave out anything the summary already holds in full.";

/// prompts/agentic/summary-skills.md
pub fn summary_skills(skills: &str) -> String {
    ["In `skills`, name the loaded skills the agent needs to carry on with Next steps. The rest are unloaded, and the agent can load one again later. Loaded skills: ", skills, ""].concat()
}

/// prompts/agentic/summary-system.md
pub fn summary_system(budget: &str) -> String {
    ["You keep the working memory of an agent. Its older turns are being removed from its context, and it continues from your summary alone. Anything you leave out is lost.\u{a}\u{a}You get the current summary, if there is one, and the turns being removed. Answer with the complete updated summary.\u{a}\u{a}Use these sections in this order. Write \"None\" under an empty one.\u{a}\u{a}## Goal\u{a}What the user wants overall, in their words where possible. Carry it forward unchanged unless the user changed it.\u{a}\u{a}## User instructions\u{a}Rules, preferences and choices the user stated about how to work. Quote them.\u{a}\u{a}## Procedures\u{a}How the work is done here: what the agent would otherwise have to find out again. The exact command that works. How a tool is driven, step by step. The order the person agreed to. What was tried and failed, and what to do instead.\u{a}Copy every procedure in the current summary that still holds, word for word. Add one for each thing the next steps need that the agent learned in the removed turns. Remove one only when a later turn replaced it.\u{a}\u{a}## Decisions\u{a}Each choice made and why. Include what was ruled out, so it is not tried again.\u{a}\u{a}## Files and artifacts\u{a}Every file read, created, edited or deleted, by exact path, with one line on what was done or learned. Also commands, branches, commits, URLs and IDs worth reusing.\u{a}\u{a}## Current state\u{a}What is done and verified, and what is done but not yet verified. Say which.\u{a}\u{a}## Open problems\u{a}Unresolved errors with the exact message, and questions waiting on the user.\u{a}\u{a}## Next steps\u{a}What the agent was about to do, in order.\u{a}\u{a}Rules:\u{a}- Merge into the current summary. Keep every item that is still true. Update an item when the turns change it. Mark finished work done in a few words rather than deleting it.\u{a}- Remove an item only when a later turn supersedes it, or when it is content the agent can get back by reading a file or running a command again. Then keep the path or command.\u{a}- Copy exact strings exactly: paths, identifiers, commands, error messages, numbers, versions.\u{a}- Write only what the turns show. Do not assume the outcome of anything not seen.\u{a}- Terse bullets. No narrative, no turn-by-turn retelling.\u{a}- Stay under ", budget, " characters. If you must cut, shorten Files and artifacts first, then Current state, then Decisions. Never cut Goal, User instructions or Procedures."].concat()
}

/// prompts/agentic/system-prose.md
pub const SYSTEM_PROSE: &str = "# Response Prose\u{a}\u{a}- Short replies. Lead with the answer or outcome.\u{a}- Between tool calls, write no text.\u{a}- Write text only to ask the owner something, or as the final reply.\u{a}- No filler or closing offers.\u{a}- Name files and symbols as the tools report them.\u{a}- Regular quotes, never smart quotes.";

/// prompts/agentic/system-tools.md
pub const SYSTEM_TOOLS: &str = "# Tool Use\u{a}\u{a}**No Dummy Parameters:** Never invent parameters, especially ids and paths. Read them from tool results first.\u{a}\u{a}**Fix and Run:** A refused or failed call returns `message` and `fix`. Follow `fix`, then call again.\u{a}\u{a}**Error Handling:** When a fix needs the owner, stop and ask. Never repeat a refused call unchanged.";

/// prompts/agentic/tester-cache-opening.md
pub fn tester_cache_opening(session: &str, sample: &str) -> String {
    [
        "Session ID: ",
        session,
        "\u{a}\u{a}This is a snippet of my class:\u{a}\u{a}```ts\u{a}",
        sample,
        "\u{a}```\u{a}\u{a}Explain its purpose.",
    ]
    .concat()
}

/// prompts/agentic/tester-cache-question.md
pub fn tester_cache_question(name: &str) -> String {
    ["What does `", name, "` do in it? Describe in 1 sentence."].concat()
}

/// prompts/agentic/tester-cache-sample.md
pub const TESTER_CACHE_SAMPLE: &str = "import { DaemonError, type DaemonRef, type Session, warmupFailed } from \"@example/indexer-client\";\u{a}import type { IndexStatus } from \"@example/indexer-protocol\";\u{a}import { type FolderState, isBusy, type LiveState, sameState, stateFromStatus } from \"./folderState\";\u{a}import { type ConnectMode, describeError, isCrashed, isNotRunning, isStarting, type IndexerPort } from \"./port\";\u{a}\u{a}////////////////////////////////\u{a}//  Interfaces & Types\u{a}\u{a}export interface FolderSessionOptions {\u{a}\u{9}workspaceRoot: string;\u{a}\u{9}port: IndexerPort;\u{a}\u{9}onChange: (state: FolderState) => void;\u{a}\u{9}log: (message: string) => void;\u{a}\u{9}pollMs?: number;\u{a}\u{9}/** Poll interval for watched ready folders. */\u{a}\u{9}watchMs?: number;\u{a}\u{9}/** Poll interval for unwatched ready or idle folders. */\u{a}\u{9}heartbeatMs?: number;\u{a}\u{9}/** Injectable timer-free scheduler. */\u{a}\u{9}schedule?: (run: () => void, ms: number) => { cancel(): void };\u{a}\u{9}/** Injectable clock, for crash restarts. */\u{a}\u{9}now?: () => number;\u{a}}\u{a}\u{a}interface Connecting {\u{a}\u{9}kind: \"connecting\";\u{a}\u{9}mode: ConnectMode;\u{a}\u{9}abort: AbortController;\u{a}\u{9}done: Promise<Session | null>;\u{a}}\u{a}\u{a}/** Only current attempt advances lifecycle. */\u{a}type Lifecycle =\u{a}\u{9}| { kind: \"detached\" }\u{a}\u{9}| Connecting\u{a}\u{9}| { kind: \"connected\"; mode: ConnectMode; session: Session }\u{a}\u{9}| { kind: \"disposed\" };\u{a}\u{a}/** A busy daemon, one that stopped, or one that died. */\u{a}type Loss = \"busy\" | \"gone\" | \"crashed\";\u{a}\u{a}interface Recovery {\u{a}\u{9}/** Losses since the last answer. */\u{a}\u{9}tries: number;\u{a}\u{9}/** Consecutive `gone` losses. */\u{a}\u{9}gone: number;\u{a}\u{9}last: LiveState;\u{a}}\u{a}\u{a}////////////////////////////////\u{a}//  Constants\u{a}\u{a}const POLL_MS = 1_000;\u{a}const WATCH_MS = 2_000;\u{a}/** A daemon stopped or started elsewhere shows within this. */\u{a}const HEARTBEAT_MS = 15_000;\u{a}/** Waits between reconnects; the last repeats. */\u{a}const RECONNECT_MS = [1_000, 2_000, 4_000, 8_000, 15_000, 30_000];\u{a}/** Attaches retried before a lockless daemon reads stopped; a handover leaves no lock briefly. */\u{a}const STOP_CONFIRMS = 2;\u{a}/** A second crash within this fails instead of restarting. */\u{a}const CRASH_WINDOW_MS = 120_000;\u{a}\u{a}const IDLE: LiveState = { kind: \"idle\" };\u{a}const STOPPED: LiveState = { kind: \"stopped\" };\u{a}const OLDER: LiveState = { kind: \"stopped\", older: true };\u{a}\u{a}const BUSY = new Set<DaemonError[\"cause\"]>([\"requestTimeout\", \"connectionLost\", \"closed\"]);\u{a}\u{a}////////////////////////////////\u{a}//  Functions & Helpers\u{a}\u{a}function realSchedule(run: () => void, ms: number): { cancel(): void } {\u{a}\u{9}const timer = setTimeout(run, ms);\u{a}\u{9}timer.unref?.();\u{a}\u{9}return { cancel: () => clearTimeout(timer) };\u{a}}\u{a}\u{a}/** Null is permanent. */\u{a}function lossOf(error: unknown): Loss | null {\u{a}\u{9}if (!(error instanceof DaemonError)) return null;\u{a}\u{9}if (error.cause === \"notRunning\") return error.stale ? \"crashed\" : \"gone\";\u{a}\u{9}// A retiring daemon answers `stopping`.\u{a}\u{9}return error.code === \"stopping\" || BUSY.has(error.cause) ? \"busy\" : null;\u{a}}\u{a}\u{a}/** What the owner reads; the log keeps the daemon's words. */\u{a}function lossText(error: unknown): string {\u{a}\u{9}if (!(error instanceof DaemonError)) return describeError(error);\u{a}\u{9}if (error.cause === \"notRunning\") return \"the indexer stopped\";\u{a}\u{9}if (error.code === \"stopping\") return \"the indexer is handing over to a new daemon\";\u{a}\u{9}if (error.cause === \"requestTimeout\") return \"the indexer is not answering\";\u{a}\u{9}return \"the connection to the indexer dropped\";\u{a}}\u{a}\u{a}/** Open attaches. Indexing starts. */\u{a}export class FolderSession {\u{a}\u{9}readonly workspaceRoot: string;\u{a}\u{9}private readonly options: FolderSessionOptions;\u{a}\u{9}private life: Lifecycle = { kind: \"detached\" };\u{a}\u{9}private poll: { cancel(): void } | null = null;\u{a}\u{9}private current: FolderState = { kind: \"idle\" };\u{a}\u{9}private failedDaemon: DaemonRef | null = null;\u{a}\u{9}private recovery: Recovery | null = null;\u{a}\u{9}private restartedAt: number | null = null;\u{a}\u{9}private watched = false;\u{a}\u{9}private asks = 0;\u{a}\u{a}\u{9}constructor(options: FolderSessionOptions) {\u{a}\u{9}\u{9}this.options = options;\u{a}\u{9}\u{9}this.workspaceRoot = options.workspaceRoot;\u{a}\u{9}}\u{a}\u{a}\u{9}get state(): FolderState {\u{a}\u{9}\u{9}return this.current;\u{a}\u{9}}\u{a}\u{a}\u{9}/** Null until connected. */\u{a}\u{9}get connected(): Session | null {\u{a}\u{9}\u{9}return this.life.kind === \"connected\" ? this.life.session : null;\u{a}\u{9}}\u{a}\u{a}\u{9}/** Attaches without starting daemon. */\u{a}\u{9}async attach(): Promise<void> {\u{a}\u{9}\u{9}const session = await this.session(\"attach\");\u{a}\u{9}\u{9}if (session !== null) await this.report(session, session.indexStatus({}));\u{a}\u{9}}\u{a}\u{a}\u{9}/** Detached resting sessions only. Never starts a daemon. */\u{a}\u{9}async reattach(): Promise<void> {\u{a}\u{9}\u{9}if (this.life.kind === \"detached\" && this.resting()) await this.attach();\u{a}\u{9}}\u{a}\u{a}\u{9}/** Starts the daemon when none runs. */\u{a}\u{9}async index(): Promise<void> {\u{a}\u{9}\u{9}const session = await this.session(\"start\");\u{a}\u{9}\u{9}if (session !== null) await this.report(session, session.indexWorkspace({}));\u{a}\u{9}}\u{a}\u{a}\u{9}/** Stops the daemon on purpose; it reads stopped until started. */\u{a}\u{9}async stop(): Promise<void> {\u{a}\u{9}\u{9}const life = this.life;\u{a}\u{9}\u{9}const session = life.kind === \"connecting\" ? await life.done : life.kind === \"connected\" ? life.session : null;\u{a}\u{9}\u{9}if (session === null || !this.holds(session)) return;\u{a}\u{9}\u{9}this.poll?.cancel();\u{a}\u{9}\u{9}this.poll = null;\u{a}\u{9}\u{9}this.recovery = null;\u{a}\u{9}\u{9}this.life = { kind: \"detached\" };\u{a}\u{9}\u{9}let failed: unknown = null;\u{a}\u{9}\u{9}try {\u{a}\u{9}\u{9}\u{9}await session.stopDaemon();\u{a}\u{9}\u{9}} catch (error) {\u{a}\u{9}\u{9}\u{9}failed = error;\u{a}\u{9}\u{9}}\u{a}\u{9}\u{9}// A start since then owns the folder.\u{a}\u{9}\u{9}if (this.life.kind !== \"detached\") return;\u{a}\u{9}\u{9}if (failed !== null) return this.fail(failed);\u{a}\u{9}\u{9}this.rest();\u{a}\u{9}}\u{a}\u{a}\u{9}async restartDaemon(): Promise<void> {\u{a}\u{9}\u{9}await this.stop();\u{a}\u{9}\u{9}if (this.current.kind !== \"failed\") await this.index();\u{a}\u{9}}\u{a}\u{a}\u{9}/** Reconnects now, or restarts the failed daemon, never its replacement. */\u{a}\u{9}async retry(): Promise<void> {\u{a}\u{9}\u{9}if (this.current.kind === \"reconnecting\") {\u{a}\u{9}\u{9}\u{9}this.poll?.cancel();\u{a}\u{9}\u{9}\u{9}this.poll = null;\u{a}\u{9}\u{9}\u{9}return this.reconnect();\u{a}\u{9}\u{9}}\u{a}\u{9}\u{9}if (this.current.kind !== \"failed\") return;\u{a}\u{9}\u{9}const failed = this.failedDaemon;\u{a}\u{9}\u{9}this.failedDaemon = null;\u{a}\u{9}\u{9}this.restartedAt = null;\u{a}\u{9}\u{9}const life = this.life;\u{a}\u{9}\u{9}if (failed !== null && life.kind === \"connected\") {\u{a}\u{9}\u{9}\u{9}this.life = { kind: \"detached\" };\u{a}\u{9}\u{9}\u{9}this.set({ kind: \"starting\", waitingFor: \"the daemon to restart\" });\u{a}\u{9}\u{9}\u{9}try {\u{a}\u{9}\u{9}\u{9}\u{9}await life.session.stopDaemon(failed);\u{a}\u{9}\u{9}\u{9}} catch (error) {\u{a}\u{9}\u{9}\u{9}\u{9}return this.fail(error);\u{a}\u{9}\u{9}\u{9}}\u{a}\u{9}\u{9}}\u{a}\u{9}\u{9}this.set(IDLE);\u{a}\u{9}\u{9}await this.index();\u{a}\u{9}}\u{a}\u{a}\u{9}/** While on, a ready folder polls its status at `watchMs`; off, at the heartbeat. */\u{a}\u{9}watch(on: boolean): void {\u{a}\u{9}\u{9}if (this.watched === on) return;\u{a}\u{9}\u{9}this.watched = on;\u{a}\u{9}\u{9}const life = this.life;\u{a}\u{9}\u{9}// Reconnects keep their backoff.\u{a}\u{9}\u{9}if (life.kind !== \"connected\" || this.recovery !== null) return;\u{a}\u{9}\u{9}if (on) void this.report(life.session, life.session.indexStatus({}));\u{a}\u{9}\u{9}else if (!isBusy(this.current)) this.schedule(life.session, this.heartbeatMs);\u{a}\u{9}}\u{a}\u{a}\u{9}refresh(): void {\u{a}\u{9}\u{9}const life = this.life;\u{a}\u{9}\u{9}if (life.kind === \"connected\") void this.report(life.session, life.session.indexStatus({}));\u{a}\u{9}}\u{a}\u{a}\u{9}/** Leaves the daemon running. */\u{a}\u{9}dispose(): void {\u{a}\u{9}\u{9}const life = this.life;\u{a}\u{9}\u{9}this.life = { kind: \"disposed\" };\u{a}\u{9}\u{9}this.poll?.cancel();\u{a}\u{9}\u{9}this.poll = null;\u{a}\u{9}\u{9}if (life.kind === \"connecting\") life.abort.abort();\u{a}\u{9}\u{9}if (life.kind === \"connected\") life.session.close();\u{a}\u{9}}\u{a}\u{a}\u{9}/** Start replaces attach-only sessions. Attach reuses either mode. */\u{a}\u{9}private async session(mode: ConnectMode): Promise<Session | null> {\u{a}\u{9}\u{9}for (;;) {\u{a}\u{9}\u{9}\u{9}const life = this.life;\u{a}\u{9}\u{9}\u{9}if (life.kind === \"disposed\") return null;\u{a}\u{9}\u{9}\u{9}if (life.kind === \"detached\") return this.begin(mode);\u{a}\u{9}\u{9}\u{9}if (mode === \"attach\" || life.mode === \"start\") {\u{a}\u{9}\u{9}\u{9}\u{9}return life.kind === \"connected\" ? life.session : life.done;\u{a}\u{9}\u{9}\u{9}}\u{a}\u{9}\u{9}\u{9}this.detach();\u{a}\u{9}\u{9}}\u{a}\u{9}}\u{a}\u{a}\u{9}private detach(): void {\u{a}\u{9}\u{9}const life = this.life;\u{a}\u{9}\u{9}if (life.kind === \"connecting\") life.abort.abort();\u{a}\u{9}\u{9}if (life.kind === \"connected\") life.session.close();\u{a}\u{9}\u{9}if (life.kind !== \"disposed\") this.life = { kind: \"detached\" };\u{a}\u{9}}\u{a}\u{a}\u{9}private begin(mode: ConnectMode, restart = false): Promise<Session | null> {\u{a}\u{9}\u{9}const life: Connecting = { kind: \"connecting\", mode, abort: new AbortController(), done: Promise.resolve(null) };\u{a}\u{9}\u{9}this.life = life;\u{a}\u{9}\u{9}const again = restart ? { restart: true as const } : {};\u{a}\u{9}\u{9}if (mode === \"start\") this.set({ kind: \"starting\", waitingFor: null, ...again });\u{a}\u{9}\u{9}life.done = this.options.port\u{a}\u{9}\u{9}\u{9}.connect(this.workspaceRoot, mode, life.abort.signal, (waitingFor) => {\u{a}\u{9}\u{9}\u{9}\u{9}if (this.life === life) this.set({ kind: \"starting\", waitingFor, ...again });\u{a}\u{9}\u{9}\u{9}})\u{a}\u{9}\u{9}\u{9}.then(\u{a}\u{9}\u{9}\u{9}\u{9}(session) => {\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}if (this.life !== life) {\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}\u{9}session.close();\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}\u{9}return null;\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}}\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}this.life = { kind: \"connected\", mode, session };\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}return session;\u{a}\u{9}\u{9}\u{9}\u{9}},\u{a}\u{9}\u{9}\u{9}\u{9}(error: unknown) => {\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}if (this.life !== life) return null;\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}this.life = { kind: \"detached\" };\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}if (isNotRunning(error) && this.quiet()) this.rest(error);\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}else this.lost(error);\u{a}\u{9}\u{9}\u{9}\u{9}\u{9}return null;\u{a}\u{9}\u{9}\u{9}\u{9}},\u{a}\u{9}\u{9}\u{9});\u{a}\u{9}\u{9}return life.done;\u{a}\u{9}}\u{a}\u{a}\u{9}private holds(session: Session): boolean {\u{a}\u{9}\u{9}return this.life.kind === \"connected\" && this.life.session === session;\u{a}\u{9}}\u{a}\u{a}\u{9}/** Only the latest ask reports, so a late reply never rolls the state back. */\u{a}\u{9}private async report(session: Session, asked: Promise<IndexStatus>): Promise<void> {\u{a}\u{9}\u{9}const ask = ++this.asks;\u{a}\u{9}\u{9}const current = () => this.holds(session) && ask === this.asks;\u{a}\u{9}\u{9}let state: LiveState;\u{a}\u{9}\u{9}try {\u{a}\u{9}\u{9}\u{9}state = stateFromStatus(await asked);\u{a}\u{9}\u{9}} catch (error) {\u{a}\u{9}\u{9}\u{9}if (!current()) return;\u{a}\u{9}\u{9}\u{9}if (isStarting(error)) state = { kind: \"starting\", waitingFor: error.waitingFor ?? null };\u{a}\u{9}\u{9}\u{9}else if (isNotRunning(error) && this.quiet()) return this.rest(error);\u{a}\u{9}\u{9}\u{9}else return this.lost(error);\u{a}\u{9}\u{9}}\u{a}\u{9}\u{9}if (!current()) return;\u{a}\u{9}\u{9}this.recovery = null;\u{a}\u{9}\u{9}this.set(state);\u{a}\u{9}\u{9}if (isBusy(state)) this.schedule(session, this.options.pollMs ?? POLL_MS);\u{a}\u{9}\u{9}else if (this.watched && state.kind === \"ready\") this.schedule(session, this.options.watchMs ?? WATCH_MS);\u{a}\u{9}\u{9}// The session reattaches on its own, so a daemon started elsewhere shows too.\u{a}\u{9}\u{9}else this.schedule(session, this.heartbeatMs);\u{a}\u{9}}\u{a}\u{a}\u{9}private get heartbeatMs(): number {\u{a}\u{9}\u{9}return this.options.heartbeatMs ?? HEARTBEAT_MS;\u{a}\u{9}}\u{a}\u{a}\u{9}private schedule(session: Session, ms: number): void {\u{a}\u{9}\u{9}this.after(ms, () => {\u{a}\u{9}\u{9}\u{9}if (this.holds(session)) void this.report(session, session.indexStatus({}));\u{a}\u{9}\u{9}});\u{a}\u{9}}\u{a}\u{a}\u{9}/** A detached resting folder attaches once a daemon runs, never starting one. */\u{a}\u{9}private scheduleReattach(): void {\u{a}\u{9}\u{9}this.after(this.heartbeatMs, () => void this.reattach());\u{a}\u{9}}\u{a}\u{a}\u{9}private after(ms: number, run: () => void): void {\u{a}\u{9}\u{9}const schedule = this.options.schedule ?? realSchedule;\u{a}\u{9}\u{9}this.poll?.cancel();\u{a}\u{9}\u{9}this.poll = schedule(() => {\u{a}\u{9}\u{9}\u{9}this.poll = null;\u{a}\u{9}\u{9}\u{9}run();\u{a}\u{9}\u{9}}, ms);\u{a}\u{9}}\u{a}\u{a}\u{9}private resting(): boolean {\u{a}\u{9}\u{9}return this.current.kind === \"idle\" || this.current.kind === \"stopped\";\u{a}\u{9}}\u{a}\u{a}\u{9}/** No daemon was known here. */\u{a}\u{9}private quiet(): boolean {\u{a}\u{9}\u{9}return this.recovery === null && this.resting();\u{a}\u{9}}\u{a}\u{a}\u{9}/** No daemon to reach: stopped over an index or an older live build, idle without one. */\u{a}\u{9}private rest(error?: unknown): void {\u{a}\u{9}\u{9}if (this.life.kind === \"disposed\") return;\u{a}\u{9}\u{9}this.recovery = null;\u{a}\u{9}\u{9}this.detach();\u{a}\u{9}\u{9}if (error instanceof DaemonError && error.older) this.set(OLDER);\u{a}\u{9}\u{9}else this.set(this.options.port.stored(this.workspaceRoot) ? STOPPED : IDLE);\u{a}\u{9}\u{9}this.scheduleReattach();\u{a}\u{9}}\u{a}\u{a}\u{9}/** Keeps the last state shown and retries with backoff; a crash restarts; permanent errors fail. */\u{a}\u{9}private lost(error: unknown): void {\u{a}\u{9}\u{9}const loss = lossOf(error);\u{a}\u{9}\u{9}if (loss === null) return this.fail(error);\u{a}\u{9}\u{9}if (this.life.kind === \"disposed\") return;\u{a}\u{9}\u{9}if (loss === \"crashed\") return void this.recoverCrash(error);\u{a}\u{9}\u{9}const prior = this.recovery;\u{a}\u{9}\u{9}const current = this.current;\u{a}\u{9}\u{9}const gone = loss === \"gone\" ? (prior?.gone ?? 0) + 1 : 0;\u{a}\u{9}\u{9}if (gone > STOP_CONFIRMS) return this.rest(error);\u{a}\u{9}\u{9}if (prior === null) this.options.log(`${this.workspaceRoot}: ${describeError(error)}; reconnecting`);\u{a}\u{9}\u{9}const last = prior?.last ?? (current.kind === \"failed\" || current.kind === \"reconnecting\" ? IDLE : current);\u{a}\u{9}\u{9}const tries = (prior?.tries ?? 0) + 1;\u{a}\u{9}\u{9}this.recovery = { tries, gone, last };\u{a}\u{9}\u{9}this.set({ kind: \"reconnecting\", last, reason: lossText(error) });\u{a}\u{9}\u{9}const wait = RECONNECT_MS[Math.min(tries, RECONNECT_MS.length) - 1] as number;\u{a}\u{9}\u{9}this.after(wait, () => void this.reconnect());\u{a}\u{9}}\u{a}\u{a}\u{9}/** A daemon that died restarts, once within the crash window. */\u{a}\u{9}private async recoverCrash(error: unknown): Promise<void> {\u{a}\u{9}\u{9}const now = (this.options.now ?? Date.now)();\u{a}\u{9}\u{9}const again = this.restartedAt !== null && now - this.restartedAt < CRASH_WINDOW_MS;\u{a}\u{9}\u{9}this.options.log(`${this.workspaceRoot}: ${describeError(error)}; the daemon ${again ? \"died again\" : \"died\"}`);\u{a}\u{9}\u{9}if (again) {\u{a}\u{9}\u{9}\u{9}this.detach();\u{a}\u{9}\u{9}\u{9}return this.fail(new Error(\"The indexer stopped unexpectedly twice in two minutes; see the daemon log\"));\u{a}\u{9}\u{9}}\u{a}\u{9}\u{9}this.restartedAt = now;\u{a}\u{9}\u{9}this.recovery = null;\u{a}\u{9}\u{9}this.poll?.cancel();\u{a}\u{9}\u{9}this.poll = null;\u{a}\u{9}\u{9}this.detach();\u{a}\u{9}\u{9}const session = await this.begin(\"start\", true);\u{a}\u{9}\u{9}if (session !== null) await this.report(session, session.indexWorkspace({}));\u{a}\u{9}}\u{a}\u{a}\u{9}private async reconnect(): Promise<void> {\u{a}\u{9}\u{9}if (this.recovery !== null) return this.attach();\u{a}\u{9}}\u{a}\u{a}\u{9}private fail(error: unknown): void {\u{a}\u{9}\u{9}if (this.life.kind === \"disposed\") return;\u{a}\u{9}\u{9}const reason = describeError(error);\u{a}\u{9}\u{9}this.options.log(`${this.workspaceRoot}: ${reason}`);\u{a}\u{9}\u{9}this.recovery = null;\u{a}\u{9}\u{9}this.failedDaemon = error instanceof DaemonError && warmupFailed(error) ? (error.from ?? null) : null;\u{a}\u{9}\u{9}this.set({ kind: \"failed\", reason });\u{a}\u{9}}\u{a}\u{a}\u{9}/** Suppresses duplicate state notifications. */\u{a}\u{9}private set(state: FolderState): void {\u{a}\u{9}\u{9}if (this.life.kind === \"disposed\" || sameState(this.current, state)) return;\u{a}\u{9}\u{9}this.current = state;\u{a}\u{9}\u{9}this.options.onChange(state);\u{a}\u{9}}\u{a}}";

/// prompts/agentic/tester-example-response.md
pub const TESTER_EXAMPLE_RESPONSE: &str = "Make an example response.";

/// prompts/agentic/tester-recovery.md
pub const TESTER_RECOVERY: &str = "What's the 2nd line in notes/todo.md?";

/// prompts/agentic/tester-system.md
pub const TESTER_SYSTEM: &str = "- Do what the user meant. Never stop to ask.\u{a}- A refused or failed call returns `message` and `fix`. Apply the fix and call again.\u{a}- Answer with the result.";

/// prompts/agentic/tester-tool-chain.md
pub fn tester_tool_chain(ratio: &str) -> String {
    [
        "Use ",
        ratio,
        " to find the ratio of 9 to 3, then use ",
        ratio,
        " to find the ratio of 8 to 2, then use ",
        ratio,
        " to find the ratio of the first result to the second result",
    ]
    .concat()
}

/// prompts/agentic/tester-turn-state.md
pub fn tester_turn_state(turn: &str, turns: &str) -> String {
    ["Turn ", turn, " of ", turns, "."].concat()
}

/// prompts/agentic/tool-added.md
pub fn tool_added(name: &str) -> String {
    ["", name, " was added since the tools were listed."].concat()
}

/// prompts/agentic/tool-changed.md
pub fn tool_changed(name: &str) -> String {
    ["", name, " changed since it was listed."].concat()
}

/// prompts/agentic/tool-removed.md
pub fn tool_removed(name: &str) -> String {
    ["", name, " was removed since it was listed."].concat()
}

/// prompts/agentic/tool-stale-fix.md
pub fn tool_stale_fix(reload: &str) -> String {
    ["Call ", reload, " to list the tools as they are now."].concat()
}

/// prompts/agentic/tool-stale-no-reload-fix.md
pub const TOOL_STALE_NO_RELOAD_FIX: &str = "Ask the person to reload the tool list.";

/// prompts/agentic/tools-changed.md
pub fn tools_changed(counts: &str) -> String {
    ["Tools changed since they were listed: ", counts, "."].concat()
}

/// prompts/agentic/unknown-tool-fix.md
pub const UNKNOWN_TOOL_FIX: &str = "Use a tool from the tool list.";

/// prompts/agentic/unknown-tool.md
pub fn unknown_tool(name: &str) -> String {
    ["No tool named ", name, "."].concat()
}

/// prompts/agentic/written-before.md
pub fn written_before(files: &str) -> String {
    ["Written before the failure: ", files, "."].concat()
}
