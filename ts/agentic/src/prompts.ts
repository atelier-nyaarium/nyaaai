// Generated from prompts/agentic by scripts/contract.ts. Do not edit.

/** prompts/agentic/answer-correction.md */
export const answerCorrection = (slots: { issues: string }): string =>
	`The answer does not match its schema:
${slots.issues}

Send the whole corrected answer.`;

/** prompts/agentic/answer-not-json.md */
export const answerNotJson = "The answer is not valid JSON.";

/** prompts/agentic/cancelled-fix.md */
export const cancelledFix = "End your turn.";

/** prompts/agentic/cancelled.md */
export const cancelled = (slots: { name: string }): string => `${slots.name} was cancelled.`;

/** prompts/agentic/crashed-fix.md */
export const crashedFix = "Check the current state, then retry.";

/** prompts/agentic/crashed.md */
export const crashed = (slots: { name: string; message: string }): string => `${slots.name} failed: ${slots.message}`;

/** prompts/agentic/drift-changed.md */
export const driftChanged = (slots: { count: string }): string => `${slots.count} changed`;

/** prompts/agentic/drift-new.md */
export const driftNew = (slots: { count: string }): string => `${slots.count} new`;

/** prompts/agentic/drift-removed.md */
export const driftRemoved = (slots: { count: string }): string => `${slots.count} removed`;

/** prompts/agentic/file-bad-pattern-fix.md */
export const fileBadPatternFix = "Correct the regex.";

/** prompts/agentic/file-bad-pattern.md */
export const fileBadPattern = (slots: { reason: string }): string => `Invalid pattern: ${slots.reason}.`;

/** prompts/agentic/file-binary-fix.md */
export const fileBinaryFix = "Use text files only.";

/** prompts/agentic/file-binary.md */
export const fileBinary = (slots: { path: string }): string => `${slots.path} is binary.`;

/** prompts/agentic/file-changed-since-read-fix.md */
export const fileChangedSinceReadFix = "Read it again with read_file.";

/** prompts/agentic/file-changed-since-read.md */
export const fileChangedSinceRead = (slots: { path: string }): string => `${slots.path} changed since its last read.`;

/** prompts/agentic/file-edit-no-change-fix.md */
export const fileEditNoChangeFix = "Send the text that should change.";

/** prompts/agentic/file-edit-no-change.md */
export const fileEditNoChange = (slots: { path: string }): string =>
	`The new text for ${slots.path} equals the old text.`;

/** prompts/agentic/file-edit-not-found-fix.md */
export const fileEditNotFoundFix = "Copy it exactly from read_file, without the line numbers.";

/** prompts/agentic/file-edit-not-found.md */
export const fileEditNotFound = (slots: { path: string }): string => `The old text is not in ${slots.path}.`;

/** prompts/agentic/file-edit-not-unique-fix.md */
export const fileEditNotUniqueFix = "Include nearby lines to make it unique, or set replaceAll.";

/** prompts/agentic/file-edit-not-unique.md */
export const fileEditNotUnique = (slots: { path: string; count: string }): string =>
	`The old text is in ${slots.path} ${slots.count} times.`;

/** prompts/agentic/file-exists-fix.md */
export const fileExistsFix = "Use write_file to change it.";

/** prompts/agentic/file-exists.md */
export const fileExists = (slots: { path: string }): string => `${slots.path} already exists.`;

/** prompts/agentic/file-io-failed-fix.md */
export const fileIoFailedFix = "Check the path and its permissions, then retry.";

/** prompts/agentic/file-io-failed.md */
export const fileIoFailed = (slots: { path: string; code: string }): string =>
	`The file system refused ${slots.path}: ${slots.code}.`;

/** prompts/agentic/file-missing-fix.md */
export const fileMissingFix = "Use create_file, or check the path with list_folder.";

/** prompts/agentic/file-missing.md */
export const fileMissing = (slots: { path: string }): string => `${slots.path} does not exist.`;

/** prompts/agentic/file-mixed-endings-fix.md */
export const fileMixedEndingsFix = "Ask the owner to normalize its line endings, then retry.";

/** prompts/agentic/file-mixed-endings.md */
export const fileMixedEndings = (slots: { path: string }): string => `${slots.path} has mixed line endings.`;

/** prompts/agentic/file-not-file-fix.md */
export const fileNotFileFix = "List it with list_folder.";

/** prompts/agentic/file-not-file.md */
export const fileNotFile = (slots: { path: string }): string => `${slots.path} is not a file.`;

/** prompts/agentic/file-not-folder-fix.md */
export const fileNotFolderFix = "List its parent folder to find the right path.";

/** prompts/agentic/file-not-folder.md */
export const fileNotFolder = (slots: { path: string }): string => `${slots.path} is not a folder.`;

/** prompts/agentic/file-not-read-fix.md */
export const fileNotReadFix = "Read it with read_file, then retry.";

/** prompts/agentic/file-not-read.md */
export const fileNotRead = (slots: { path: string }): string => `No current read of ${slots.path}.`;

/** prompts/agentic/file-not-utf8-fix.md */
export const fileNotUtf8Fix = "Use UTF-8 text files only.";

/** prompts/agentic/file-not-utf8.md */
export const fileNotUtf8 = (slots: { path: string }): string => `${slots.path} is not valid UTF-8 text.`;

/** prompts/agentic/file-null-character-fix.md */
export const fileNullCharacterFix = "Send text without one.";

/** prompts/agentic/file-null-character.md */
export const fileNullCharacter = (slots: { path: string }): string =>
	`The text for ${slots.path} has a null character.`;

/** prompts/agentic/file-outside-root-fix.md */
export const fileOutsideRootFix = "Use a path inside the folder.";

/** prompts/agentic/file-outside-root.md */
export const fileOutsideRoot = (slots: { path: string }): string => `${slots.path} resolves outside the folder.`;

/** prompts/agentic/file-page-cut.md */
export const filePageCut = (slots: { to: string; of: string; next: string }): string =>
	`Stopped at line ${slots.to} of ${slots.of} to fit. Continue with \`offset\` ${slots.next}.`;

/** prompts/agentic/file-partial-read-fix.md */
export const filePartialReadFix = "Read it whole with read_file, or change lines with edit_file.";

/** prompts/agentic/file-partial-read.md */
export const filePartialRead = (slots: { path: string }): string => `This run read only part of ${slots.path}.`;

/** prompts/agentic/file-secret-fix.md */
export const fileSecretFix = "Ask the owner for what you need from it.";

/** prompts/agentic/file-secret.md */
export const fileSecret = (slots: { path: string }): string => `${slots.path} is kept from this agent.`;

/** prompts/agentic/file-text-too-large.md */
export const fileTextTooLarge = (slots: { path: string; bytes: string; limit: string }): string =>
	`The text for ${slots.path} is ${slots.bytes} bytes, over the ${slots.limit}-byte limit.`;

/** prompts/agentic/file-too-large-fix.md */
export const fileTooLargeFix = "Keep files under the limit.";

/** prompts/agentic/file-too-large.md */
export const fileTooLarge = (slots: { path: string; bytes: string; limit: string }): string =>
	`${slots.path} is ${slots.bytes} bytes, over the ${slots.limit}-byte limit.`;

/** prompts/agentic/file-unpaired-surrogates-fix.md */
export const fileUnpairedSurrogatesFix = "Send valid Unicode text.";

/** prompts/agentic/file-unpaired-surrogates.md */
export const fileUnpairedSurrogates = (slots: { path: string }): string =>
	`The text for ${slots.path} has unpaired surrogates.`;

/** prompts/agentic/files-create-file.md */
export const filesCreateFile = "Create a file.";

/** prompts/agentic/files-delete-file.md */
export const filesDeleteFile = "Delete a file. Read it first with `read_file`.";

/** prompts/agentic/files-edit-file.md */
export const filesEditFile =
	"Replace exact text in a file. Read it first with `read_file`.\n\n`oldText` matches once, without line numbers, unless `replaceAll`.";

/** prompts/agentic/files-find-files.md */
export const filesFindFiles =
	"Find files by name. Names only, never contents.\n\nA plain name matches part of a file name; `*` and `**` make a glob. With a slash, either matches the whole path.\nLetter case is ignored for A to Z.\nSkips `node_modules`. Enters `.git` only when the pattern names it.";

/** prompts/agentic/files-grep.md */
export const filesGrep =
	"Search file contents.\n\nOne hit per matching line. A pattern never spans lines.\nPatterns are regex, bare or `/source/flags`; add `i` to ignore case.\nNarrow `path` when `scanIncomplete` is true.";

/** prompts/agentic/files-list-folder.md */
export const filesListFolder = "List files and folders.";

/** prompts/agentic/files-read-file.md */
export const filesReadFile = "Read a file as numbered lines.\n\nLong files: page with `offset` and `limit`.";

/** prompts/agentic/files-write-file.md */
export const filesWriteFile =
	"Replace an existing file's whole text. Read it first with `read_file`.\n\nFor a change to some lines, use `edit_file`.";

/** prompts/agentic/history-summary.md */
export const historySummary = (slots: { summary: string }): string =>
	`# Summary of Older History

${slots.summary}`;

/** prompts/agentic/host-failed-fix.md */
export const hostFailedFix = "End your turn and report it.";

/** prompts/agentic/host-failed.md */
export const hostFailed = (slots: { name: string; message: string }): string =>
	`${slots.name} could not run: ${slots.message}`;

/** prompts/agentic/input-too-large-fix.md */
export const inputTooLargeFix = "Send less per call, or split the input across calls.";

/** prompts/agentic/input-too-large.md */
export const inputTooLarge = (slots: { name: string; limit: string }): string =>
	`The arguments for ${slots.name} are over the ${slots.limit}-byte limit.`;

/** prompts/agentic/invalid-input-fix.md */
export const invalidInputFix = (slots: { name: string }): string => `Match the input schema of ${slots.name}.`;

/** prompts/agentic/invalid-output-fix.md */
export const invalidOutputFix = "Do not rely on this tool's result; report it as a bug.";

/** prompts/agentic/invalid-output.md */
export const invalidOutput = (slots: { name: string }): string => `${slots.name} produced output outside its schema.`;

/** prompts/agentic/malformed-input-fix.md */
export const malformedInputFix = "Send the arguments as one JSON object matching the input schema.";

/** prompts/agentic/malformed-input.md */
export const malformedInput = (slots: { name: string }): string =>
	`The arguments for ${slots.name} are not valid JSON.`;

/** prompts/agentic/mark-changed.md */
export const markChanged = "changed";

/** prompts/agentic/mark-new.md */
export const markNew = "new";

/** prompts/agentic/next-after-end.md */
export const nextAfterEnd = "next was called after its wrapper ended.";

/** prompts/agentic/no-scripted-answer.md */
export const noScriptedAnswer = (slots: { name: string }): string => `No answer is scripted for ${slots.name}.`;

/** prompts/agentic/not-restored.md */
export const notRestored = (slots: { reads: string }): string => `Not restored: ${slots.reads}`;

/** prompts/agentic/not-run.md */
export const notRun = "Not run: the run ended to ask first.";

/** prompts/agentic/parked-result.md */
export const parkedResult = "The run ended here to ask. The next message answers.";

/** prompts/agentic/prompt-section.md */
export const promptSection = (slots: { title: string; body: string }): string =>
	`# ${slots.title}

${slots.body}`;

/** prompts/agentic/refusal-text.md */
export const refusalText = (slots: { message: string; fix: string }): string => `${slots.message} Fix: ${slots.fix}`;

/** prompts/agentic/reload-current.md */
export const reloadCurrent = "The tool list is current.";

/** prompts/agentic/reload-done.md */
export const reloadDone = "The next step lists the tools as they are now.";

/** prompts/agentic/reload-tools.md */
export const reloadTools =
	"# Reload Tools\n\nSwap your tool list for the current one. After it, new and changed tools can be called.\n\nThe next step re-reads the whole conversation uncached. Call it only when you need a new or changed tool. Does nothing when your list is current.";

/** prompts/agentic/result-cut.md */
export const resultCut = (slots: { shown: string; total: string }): string =>
	`[cut: ${slots.shown} of ${slots.total} characters shown. Ask for a smaller part.]`;

/** prompts/agentic/result-elided.md */
export const resultElided = "[Result elided to fit the context budget. Call the tool again if you need it.]";

/** prompts/agentic/result-unknown.md */
export const resultUnknown = "Result unknown: the run stopped before this call finished.";

/** prompts/agentic/search-full.md */
export const searchFull = (slots: { title: string; description: string; schema: string }): string =>
	`${slots.title}

${slots.description}

Input schema: ${slots.schema}`;

/** prompts/agentic/search-line.md */
export const searchLine = (slots: { title: string; summary: string }): string => `${slots.title}: ${slots.summary}`;

/** prompts/agentic/search-marked.md */
export const searchMarked = (slots: { name: string; mark: string }): string => `${slots.name} (${slots.mark})`;

/** prompts/agentic/search-names.md */
export const searchNames = "Tool names to show in full.";

/** prompts/agentic/search-reload-hint.md */
export const searchReloadHint = (slots: { reload: string }): string =>
	`New and changed tools can be called after ${slots.reload}.`;

/** prompts/agentic/search-removed.md */
export const searchRemoved = (slots: { names: string }): string => `Removed: ${slots.names}`;

/** prompts/agentic/search-tools.md */
export const searchTools =
	"# Search Tools\n\nYour tool list can fall behind: tools get added, changed or removed while you work. This shows the current ones.\n\n- Call it with nothing: every current tool, one line each. New and changed ones are marked.\n- Call it with `names`: the full description and input schema of those tools.\n\nA new or changed tool can be called after `reload_tools`.";

/** prompts/agentic/shell-input-closed-fix.md */
export const shellInputClosedFix = "Continue reading the output with `read_job` or `set_job_reminders`.";

/** prompts/agentic/shell-input-closed.md */
export const shellInputClosed = (slots: { job: string }): string => `Job ${slots.job} no longer takes stdin.`;

/** prompts/agentic/shell-launch-failed-fix.md */
export const shellLaunchFailedFix = "Check the command and cwd.";

/** prompts/agentic/shell-launch-failed.md */
export const shellLaunchFailed = "The command could not start.";

/** prompts/agentic/shell-line-cut.md */
export const shellLineCut = (slots: { count: string }): string => `[${slots.count} characters cut]`;

/** prompts/agentic/shell-list-jobs.md */
export const shellListJobs =
	"List your jobs, running and ended.\n\nEach row is the job's status, `command`, `cwd`, and its `reminders` and `mute` while it runs.";

/** prompts/agentic/shell-read-job.md */
export const shellReadJob = (slots: { limit: string; maxWait: string }): string =>
	`Read a job's status and recent output since last read.

\`job\`
The job's id.

\`offset\`
If unset, will follow the last read cursor. Set to peek backwards.

\`limit\`   Default: ${slots.limit}
Number of lines to read. Call read again if limit hit.

\`pattern\`
Regex to show only the matching lines. \`matches\` counts them. Hidden lines are still consumed by the read cursor.

\`wait\`   Default: 0   Max: ${slots.maxWait}
Seconds to wait for the job to end before reading.

Past 1 MiB, the oldest lines are dropped. \`dropped\` counts them.`;

/** prompts/agentic/shell-run-command.md */
export const shellRunCommand = (slots: {
	shell: string;
	wait: string;
	maxWait: string;
	reminders: string;
	minReminders: string;
}): string =>
	`Run a ${slots.shell} command as a background job.

\`command\`
The command line.

\`cwd\`   Default: the root
Folder to run in.

\`wait\`   Default: ${slots.wait}   Max: ${slots.maxWait}
Seconds to wait for the command, instead of backgrounding it. Good for short commands like git. If the command reads stdin (like \`grep foo\` with no file), the wait does not end it, and it stays a background job until \`write_job\` sends \`end\`.

\`reminders\`   Default: ${slots.reminders}   Min: ${slots.minReminders}
Seconds between progress system-reminders. 0 turns off reminders.

\`mute\`
Regex to filter out noisy logs in reminders. Hidden lines are still consumed by the read cursor.
Example: \`\\[Event\\]|heartbeat\`

Jobs post progress system-reminders with recent \`output\`. Stop jobs you no longer need with \`stop_job\`.`;

/** prompts/agentic/shell-set-job-reminders.md */
export const shellSetJobReminders = (slots: { minReminders: string }): string =>
	`Change a running job's progress reminders.

\`job\`
The job's id.

\`reminders\`   Min: ${slots.minReminders}
Seconds between progress system-reminders, counted from now. 0 turns off reminders. Unset keeps the current one.

\`mute\`
Regex to filter out noisy logs in reminders. Hidden lines are still consumed by the read cursor. "" unmutes.
Example: \`\\[Event\\]|heartbeat\``;

/** prompts/agentic/shell-stop-job.md */
export const shellStopJob = "Stop a job and all processes under it.\n\n`job`\nThe job's id.";

/** prompts/agentic/shell-too-many-reminders-fix.md */
export const shellTooManyRemindersFix =
	"Start it with `reminders: 0`, stop one of their reminders with `set_job_reminders`, or wait until one ends.";

/** prompts/agentic/shell-too-many-reminders.md */
export const shellTooManyReminders = (slots: { count: string }): string =>
	`${slots.count} jobs are already spamming your inbox.`;

/** prompts/agentic/shell-uncontained-fix.md */
export const shellUncontainedFix = "Tell the user. Do not retry.";

/** prompts/agentic/shell-uncontained.md */
export const shellUncontained = "Commands cannot run here: they would keep running after this app closes.";

/** prompts/agentic/shell-unknown-job-fix.md */
export const shellUnknownJobFix =
	"List jobs with `list_jobs`. Old ended jobs are forgotten, and all jobs lost when the host application restarts.";

/** prompts/agentic/shell-unknown-job.md */
export const shellUnknownJob = (slots: { job: string }): string => `Job ${slots.job} doesn't exist.`;

/** prompts/agentic/shell-write-job.md */
export const shellWriteJob = (slots: { wait: string; maxWait: string }): string =>
	`Send text to a job's stdin.

\`job\`
The job's id.

\`text\`
Text to send. Does not auto-send line feeds. Send \`\\n\` when needed.

\`end\`
Close stdin after sending.

\`wait\`   Default: ${slots.wait}   Max: ${slots.maxWait}
Seconds to wait for the job to end after sending.

\`output\` is the lines since the last read.`;

/** prompts/agentic/skills-already-loaded-fix.md */
export const skillsAlreadyLoadedFix = "Follow it as loaded.";

/** prompts/agentic/skills-already-loaded.md */
export const skillsAlreadyLoaded = (slots: { name: string }): string => `Skill ${slots.name} is already loaded.`;

/** prompts/agentic/skills-dropped.md */
export const skillsDropped = (slots: { skills: string }): string => `Skills no longer loaded: ${slots.skills}`;

/** prompts/agentic/skills-listing.md */
export const skillsListing = (slots: { skills: string }): string =>
	`Each skill below contains specialized patterns and instructions for a kind of task. When you encounter a situation where a skill's description applies, load the relevant ones with \`load_skill\` before moving on.

Example: You realize you are stuck in a bug loop. You need to think critically about how to debug this. You should load the skill called \`debug\` before writing any more failing code. Then you begin debugging with the knowledge of how to debug properly.

List of skills:
${slots.skills}`;

/** prompts/agentic/skills-load-skill.md */
export const skillsLoadSkill =
	"# Load Skill\n\nLoad a skill from the list of skills. Follow its guidance and instructions from now on.";

/** prompts/agentic/skills-loaded.md */
export const skillsLoaded = "Skill content as below. Follow this guidance and instructions from now on.";

/** prompts/agentic/skills-no-files-fix.md */
export const skillsNoFilesFix = "It has no other files.";

/** prompts/agentic/skills-other-files.md */
export const skillsOtherFiles = (slots: { files: string }): string =>
	`Other files: ${slots.files}. Read one with \`load_skill\` and \`file\`.`;

/** prompts/agentic/skills-unknown-file-fix.md */
export const skillsUnknownFileFix = (slots: { files: string }): string => `Its other files: ${slots.files}`;

/** prompts/agentic/skills-unknown-file.md */
export const skillsUnknownFile = (slots: { name: string; file: string }): string =>
	`Skill ${slots.name} has no file ${slots.file}.`;

/** prompts/agentic/skills-unknown-fix.md */
export const skillsUnknownFix = "Load one from the list of skills.";

/** prompts/agentic/skills-unknown.md */
export const skillsUnknown = (slots: { name: string }): string => `Skill ${slots.name} doesn't exist.`;

/** prompts/agentic/skills-unreadable-fix.md */
export const skillsUnreadableFix = "Carry on without it, and tell the person.";

/** prompts/agentic/skills-unreadable.md */
export const skillsUnreadable = (slots: { name: string }): string => `Skill ${slots.name} could not be read.`;

/** prompts/agentic/summary-input.md */
export const summaryInput = (slots: { summary: string; turns: string; candidates: string }): string =>
	`<current_summary>
${slots.summary}
</current_summary>

<removed_turns>
${slots.turns}
</removed_turns>

<restore_candidates>
${slots.candidates}
</restore_candidates>`;

/** prompts/agentic/summary-restore.md */
export const summaryRestore =
	"In `restore`, name the reads the agent needs to carry on with Next steps, by their number in the restore candidates, most important first. Take the narrowest read that is enough. Include every file named in Next steps or Open problems. Leave out anything the summary already holds in full.";

/** prompts/agentic/summary-skills.md */
export const summarySkills = (slots: { skills: string }): string =>
	`In \`skills\`, name the loaded skills the agent needs to carry on with Next steps. The rest are unloaded, and the agent can load one again later. Loaded skills: ${slots.skills}`;

/** prompts/agentic/summary-system.md */
export const summarySystem = (slots: { budget: string }): string =>
	`You keep the working memory of an agent. Its older turns are being removed from its context, and it continues from your summary alone. Anything you leave out is lost.

You get the current summary, if there is one, and the turns being removed. Answer with the complete updated summary.

Use these sections in this order. Write "None" under an empty one.

## Goal
What the user wants overall, in their words where possible. Carry it forward unchanged unless the user changed it.

## User instructions
Rules, preferences and choices the user stated about how to work. Quote them.

## Procedures
How the work is done here: what the agent would otherwise have to find out again. The exact command that works. How a tool is driven, step by step. The order the person agreed to. What was tried and failed, and what to do instead.
Copy every procedure in the current summary that still holds, word for word. Add one for each thing the next steps need that the agent learned in the removed turns. Remove one only when a later turn replaced it.

## Decisions
Each choice made and why. Include what was ruled out, so it is not tried again.

## Files and artifacts
Every file read, created, edited or deleted, by exact path, with one line on what was done or learned. Also commands, branches, commits, URLs and IDs worth reusing.

## Current state
What is done and verified, and what is done but not yet verified. Say which.

## Open problems
Unresolved errors with the exact message, and questions waiting on the user.

## Next steps
What the agent was about to do, in order.

Rules:
- Merge into the current summary. Keep every item that is still true. Update an item when the turns change it. Mark finished work done in a few words rather than deleting it.
- Remove an item only when a later turn supersedes it, or when it is content the agent can get back by reading a file or running a command again. Then keep the path or command.
- Copy exact strings exactly: paths, identifiers, commands, error messages, numbers, versions.
- Write only what the turns show. Do not assume the outcome of anything not seen.
- Terse bullets. No narrative, no turn-by-turn retelling.
- Stay under ${slots.budget} characters. If you must cut, shorten Files and artifacts first, then Current state, then Decisions. Never cut Goal, User instructions or Procedures.`;

/** prompts/agentic/system-prose.md */
export const systemProse =
	"# Response Prose\n\n- Short replies. Lead with the answer or outcome.\n- Between tool calls, write no text.\n- Write text only to ask the owner something, or as the final reply.\n- No filler or closing offers.\n- Name files and symbols as the tools report them.\n- Regular quotes, never smart quotes.";

/** prompts/agentic/system-tools.md */
export const systemTools =
	"# Tool Use\n\n**No Dummy Parameters:** Never invent parameters, especially ids and paths. Read them from tool results first.\n\n**Fix and Run:** A refused or failed call returns `message` and `fix`. Follow `fix`, then call again.\n\n**Error Handling:** When a fix needs the owner, stop and ask. Never repeat a refused call unchanged.";

/** prompts/agentic/tool-added.md */
export const toolAdded = (slots: { name: string }): string => `${slots.name} was added since the tools were listed.`;

/** prompts/agentic/tool-changed.md */
export const toolChanged = (slots: { name: string }): string => `${slots.name} changed since it was listed.`;

/** prompts/agentic/tool-removed.md */
export const toolRemoved = (slots: { name: string }): string => `${slots.name} was removed since it was listed.`;

/** prompts/agentic/tool-stale-fix.md */
export const toolStaleFix = (slots: { reload: string }): string =>
	`Call ${slots.reload} to list the tools as they are now.`;

/** prompts/agentic/tool-stale-no-reload-fix.md */
export const toolStaleNoReloadFix = "Ask the person to reload the tool list.";

/** prompts/agentic/tools-changed.md */
export const toolsChanged = (slots: { counts: string }): string =>
	`Tools changed since they were listed: ${slots.counts}.`;

/** prompts/agentic/unknown-tool-fix.md */
export const unknownToolFix = "Use a tool from the tool list.";

/** prompts/agentic/unknown-tool.md */
export const unknownTool = (slots: { name: string }): string => `No tool named ${slots.name}.`;

/** prompts/agentic/written-before.md */
export const writtenBefore = (slots: { files: string }): string => `Written before the failure: ${slots.files}.`;
