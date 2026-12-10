import { z } from "@nyaaai/contract/shape";
import { Spool } from "@nyaaai/process/spool";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { spoolCases } from "../caseSources/spool";

////////////////////////////////
//  Shapes

const SpoolStream = z.enum(["out", "err"]);

const SpoolPart = z.object({ stream: SpoolStream, text: z.string() });

/** Raw bytes, so a case can split a character or send an invalid byte. */
const SpoolPush = z.object({ push: SpoolStream, bytes: z.array(z.int().min(0).max(255)) });

const SpoolFinish = z.object({ finish: SpoolStream });

const SpoolReadStep = z.object({ read: z.int().min(0), max: z.int().min(0) });

const SpoolStep = z.union([SpoolPush, SpoolFinish, SpoolReadStep]);

const SpoolEntry = z.object({
	parts: z.array(SpoolPart),
	next: z.int().min(0),
	dropped: z.int().min(0),
	start: z.int().min(0),
	end: z.int().min(0),
	lines: z.int().min(0),
	droppedLines: z.int().min(0),
});

////////////////////////////////
//  Group

export const spool = caseGroup("spool", {
	shapes: { SpoolStream, SpoolPart, SpoolPush, SpoolFinish, SpoolReadStep, SpoolStep, SpoolEntry },
	kinds: {
		/** One spool, driven by pushes, finishes and reads. */
		run: kind(
			z.object({ cap: z.int().min(0), steps: z.array(SpoolStep).min(1) }),
			z.object({ entries: z.array(SpoolEntry) }),
			(input) => {
				const spool = new Spool(input.cap);
				const entries: Array<z.infer<typeof SpoolEntry>> = [];
				for (const step of input.steps) {
					if ("push" in step) spool.push(step.push, Uint8Array.from(step.bytes));
					else if ("finish" in step) spool.finish(step.finish);
					else
						entries.push({
							...spool.read(step.read, step.max),
							start: spool.start,
							end: spool.end,
							lines: spool.lines,
							droppedLines: spool.droppedLines,
						});
				}
				return { entries };
			},
		),
	},
	sources: casesFor("spool", spoolCases),
});
