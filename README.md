# nyaaai

AI framework stuff for Nyaarium tools and workflows.

One design in two languages:

- `ts/`: TypeScript packages, taken as source through a git submodule.
- `rust/`: Rust crates and the `nyaaai` command line tool.
- `schema/`: the contract as JSON Schema, generated from Zod.
- `prompts/`: prompt texts both halves embed.
- `cases/`: cases both halves must pass.

Layout, commands and rules are in `AGENTS.md`. To add the settings page to an app, see [`ts/ui/README.md`](ts/ui/README.md).

## Sessions of agent CLIs

`@nyaaai/operator/sessions` works on the sessions of Claude Code, OpenCode and GitHub Copilot CLI.

List them, newest first:

```ts
import { listSessions } from "@nyaaai/operator/sessions";

for (const { cli, id, folder, title } of await listSessions()) {
	console.log(cli, id, folder ?? "", title ?? "");
}
```

Move one to another CLI and print the command that opens it:

```ts
import { handoffText } from "@nyaaai/operator/handoff";
import { moveSession } from "@nyaaai/operator/sessions";
import { shellLine } from "@nyaaai/process/shell";

const moved = await moveSession({ cli: "claude", id: "<session id>" }, { cli: "opencode" });
if (moved.ok) console.log(shellLine(moved.open.program, moved.open.args, moved.open.cwd));
else console.error(moved.reason, moved.detail);
// Read, but not written: paste it instead.
if (!moved.ok && moved.handoff) console.log(handoffText(moved.handoff));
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
