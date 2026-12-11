# nyaaai

AI framework stuff for Nyaarium tools and workflows.

One design in two languages:

- `ts/`: TypeScript packages, taken as source through a git submodule.
- `rust/`: Rust crates and the `nyaaai` command line tool.
- `schema/`: the contract as JSON Schema, generated from Zod.
- `prompts/`: prompt texts both halves embed.
- `cases/`: cases both halves must pass.

Layout, commands and rules are in `AGENTS.md`. To add the settings page to an app, see [`ts/ui/README.md`](ts/ui/README.md).

## Conversations

A `Conversation` runs a model's turns over a record. The host stores each event, runs the tools and shows the text as it streams. Here the record is one file:

```ts
import { CHAT, type ConversationEngine, open } from "@nyaaai/agentic/engine";
import { emptyThread } from "@nyaaai/agentic/thread/entries";
import { appendThreadFile, readThreadFile, writeThreadFile } from "@nyaaai/agentic/thread/file";
import { randomIds } from "@nyaaai/contract/id";
import { systemScheduler } from "@nyaaai/contract/time";

/** `engine` comes from `composeEngine`. */
async function chat(engine: ConversationEngine, model: string, file: string) {
	const saved = await readThreadFile(file);
	if (saved?.skipped.some(({ why }) => why === "unknownKind")) throw new Error("A newer build wrote this conversation.");
	const thread = saved?.thread ?? emptyThread({ id: randomIds.newId(), at: Date.now(), model });
	await writeThreadFile(file, thread);
	return open({
		engine,
		scheduler: systemScheduler,
		ids: randomIds,
		thread,
		options: { use: CHAT, tag: { feature: "chat" }, rules: [], tools: [] },
		host: {
			store: (event) => appendThreadFile(file, event),
			state: async () => null,
			seen: async () => {},
			call: async ({ tool }) => {
				throw new Error(`${tool} is not listed`);
			},
			live: (frame) => {
				if (frame.kind === "stepSnapshot") console.log(frame.parts);
			},
		},
	});
}
```

Then:

```ts
const talk = await chat(engine, "<model key>", "chat.jsonl");
await talk.send({ text: "Which planet has the most moons?" });
```

While a run works, `steer` adds a message and `interrupt` stops it. Between runs, `rewind` and `compactAbove` change what the model sees. Both can be undone until the next message. `clearAbove` deletes what a summary covers. Rust has the same names in snake case.

## Sessions of agent CLIs

`@nyaaai/operator/sessions` works on the sessions of Claude Code, OpenCode, GitHub Copilot CLI and Codex.

List them, newest first:

```ts
import { listSessions } from "@nyaaai/operator/sessions";

for (const { cli, id, folder, title } of await listSessions()) {
	console.log(cli, id, folder ?? "", title ?? "");
}
```

Write one into another CLI as a new session and print the command that opens it:

```ts
import { handoffText } from "@nyaaai/contract/handoff";
import { convertSession } from "@nyaaai/operator/sessions";
import { shellLine } from "@nyaaai/process/shell";

const made = await convertSession({ cli: "claude", id: "<session id>" }, { cli: "opencode" });
if (made.ok) console.log(shellLine(made.open.program, made.open.args, made.open.cwd));
else console.error(made.reason, made.detail);
// Read, but not written: paste it instead.
if (!made.ok && made.handoff) console.log(handoffText(made.handoff));
```

Move one to another folder, whole and under its id. Close the session first:

```ts
import { moveSession } from "@nyaaai/operator/sessions";

const moved = await moveSession("claude", "<session id>", "/path/to/folder");
if (!moved.ok) console.error(moved.reason, moved.detail);
```

Ask how full one is. The count is the CLI's own where it records one:

```ts
import { sessionLoad } from "@nyaaai/operator/sessions";

const load = await sessionLoad("copilot", "<session id>");
if (load.ok) console.log(`${load.tokens} of ${load.window}`);
```

Compact a Claude Code session above a message. Stop the session between turns first. The compacted session is a new one; the old file stays:

```ts
import { compactAbove, sessionMessages } from "@nyaaai/operator/sessions";

const id = "<session id>";
const said = await sessionMessages("claude", id);
const chosen = said.ok ? said.messages[0] : undefined;
if (chosen) {
	const compacted = await compactAbove({ id, messageId: chosen.id });
	console.log(compacted.ok ? compacted.id : compacted.detail);
}
```
