// Spawn cases: one child process, signalled as a group.

import { existsSync } from "node:fs";
import { z } from "@nyaaai/contract/shape";
import { systemScheduler } from "@nyaaai/contract/time";
import { type Exit, launch, stop } from "@nyaaai/process/spawn";
import { Spool } from "@nyaaai/process/spool";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { spawnCases } from "../caseSources/spawn";

////////////////////////////////
//  Shapes

const SpawnStop = z.object({ afterMs: z.int().min(0), graceMs: z.int().min(0) });

const SpawnExit = z.union([
	z.object({ code: z.int().nullable(), signal: z.int().nullable() }),
	z.object({ unstarted: z.enum(["failed", "uncontained"]) }),
]);

////////////////////////////////
//  Constants

/** Holds a case's output. */
const CAP = 1 << 20;

/** Given for a killed process to go. */
const GONE_MS = 200;

////////////////////////////////
//  Functions & Helpers

/** Digits only, and not empty. */
function isPid(text: string): boolean {
	if (text === "") return false;
	for (const character of text) if (character < "0" || character > "9") return false;
	return true;
}

/** The last line that is not empty. */
function lastLine(text: string): string {
	const lines = text.split("\n");
	for (let at = lines.length - 1; at >= 0; at -= 1) {
		const line = lines[at] as string;
		if (line !== "") return line;
	}
	return "";
}

function textOf(spool: Spool, stream: "out" | "err"): string {
	let text = "";
	for (const part of spool.read(0, CAP).parts) if (part.stream === stream) text += part.text;
	return text;
}

////////////////////////////////
//  Group

export const spawn = caseGroup("spawn", {
	shapes: { SpawnStop, SpawnExit },
	kinds: {
		/** One child, its two streams read apart. */
		run: kind(
			z.object({
				command: z.string(),
				/** Launched with no arguments instead of `sh -c`. */
				program: z.string().exactOptional(),
				/** Written then input closed; absent means no stdin. */
				stdin: z.string().exactOptional(),
				lifeline: z.boolean(),
				stop: SpawnStop.exactOptional(),
			}),
			z.object({
				exit: SpawnExit,
				out: z.string(),
				err: z.string(),
				/** The pid on the last line of `out`, if alive 200 ms on. */
				leftAlive: z.boolean().exactOptional(),
			}),
			async (input, context) => {
				const sink = new Spool(CAP);
				const child = launch({
					program: input.program ?? "/bin/sh",
					args: input.program === undefined ? ["-c", input.command] : [],
					cwd: context.tmp(),
					env: { PATH: process.env["PATH"] ?? "" },
					stdin: input.stdin === undefined ? "none" : "pipe",
					lifeline: input.lifeline,
					sink,
				});
				if (input.stdin !== undefined) {
					child.write(input.stdin);
					child.closeInput();
				}
				const at = input.stop;
				let exit: Exit;
				if (at === undefined) exit = await child.exited;
				else {
					await systemScheduler.sleep(at.afterMs);
					exit = await stop(child, at.graceMs);
				}
				let out = textOf(sink, "out");
				const err = textOf(sink, "err");
				const tail = lastLine(out);
				const pid = isPid(tail) ? Number(tail) : 0;
				let leftAlive: boolean | undefined;
				if (pid > 0) {
					// A pid is never reported.
					out = out.replaceAll(tail, "<pid>");
					await systemScheduler.sleep(GONE_MS);
					leftAlive = existsSync(`/proc/${pid}`);
				}
				return {
					exit:
						"unstarted" in exit ? { unstarted: exit.unstarted } : { code: exit.code, signal: exit.signal },
					out,
					err,
					...(leftAlive === undefined ? {} : { leftAlive }),
				};
			},
			{ context: true },
		),
	},
	sources: casesFor("spawn", spawnCases),
});
