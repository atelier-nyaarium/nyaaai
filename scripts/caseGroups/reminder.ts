import { cacheLifetimeMs, coldReason } from "@nyaaai/agentic/conversation/front";
import { fingerprint } from "@nyaaai/contract/fingerprint";
import {
	cappedReminderBlocks,
	collapsedLine,
	composeModelMessage,
	modeBlock,
	neutralizeMarkup,
	reminderBlock,
	reminderBlocks,
} from "@nyaaai/contract/reminder";
import { z } from "@nyaaai/contract/shape";
import { AgentMode } from "@nyaaai/contract/shapes/conversation";
import { Reminder } from "@nyaaai/contract/shapes/reminder";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { reminderCases } from "../caseSources/reminder";

const Standing = z.object({ hash: z.string(), fixed: z.string(), lifetimeMs: z.int().min(0), at: z.int().min(0) });

const ColdRow = z.object({
	standing: Standing.nullable(),
	rewritten: z.boolean(),
	lastStepAt: z.int().min(0).nullable(),
	now: z.int().min(0),
	fixed: z.string(),
	held: z.string().nullable(),
	live: z.string(),
	reload: z.boolean(),
});

const AskRow = z.object({
	kind: z.enum(["none", "implicit", "explicit"]),
	long: z.boolean(),
	foundMs: z.int().min(0).nullable(),
});

export const reminder = caseGroup("reminder", {
	kinds: {
		lines: kind(
			z.object({ texts: z.array(z.string()) }),
			z.object({ neutral: z.array(z.string()), collapsed: z.array(z.string()) }),
			(input) => ({
				neutral: input.texts.map(neutralizeMarkup),
				collapsed: input.texts.map(collapsedLine),
			}),
		),
		blocks: kind(
			z.object({ reminders: z.array(Reminder) }),
			z.object({ each: z.array(z.string()), joined: z.string() }),
			(input) => ({ each: input.reminders.map(reminderBlock), joined: reminderBlocks(input.reminders) }),
		),
		/** Each mode's notice, empty for none. */
		modes: kind(z.object({ modes: z.array(AgentMode) }), z.object({ blocks: z.array(z.string()) }), (input) => ({
			blocks: input.modes.map(modeBlock),
		})),
		capped: kind(
			z.object({ reminders: z.array(Reminder), caps: z.array(z.int().min(0)) }),
			z.object({ blocks: z.array(z.string()) }),
			(input) => ({ blocks: input.caps.map((cap) => cappedReminderBlocks(input.reminders, cap)) }),
		),
		compose: kind(
			z.object({ files: z.string().nullable(), reminders: z.array(Reminder), body: z.string().nullable() }),
			z.object({ message: z.string() }),
			(input) => ({
				message: composeModelMessage({
					...(input.files === null ? {} : { files: input.files }),
					reminders: reminderBlocks(input.reminders),
					...(input.body === null ? {} : { body: input.body }),
				}),
			}),
		),
		fingerprints: kind(
			z.object({ parts: z.array(z.array(z.string())) }),
			z.object({ hashes: z.array(z.string()) }),
			(input) => ({ hashes: input.parts.map(fingerprint) }),
		),
		cold: kind(
			z.object({ rows: z.array(ColdRow) }),
			z.object({ reasons: z.array(z.string().nullable()) }),
			(input) => ({
				reasons: input.rows.map(
					(row) =>
						coldReason({
							...row,
							standing: row.standing ?? undefined,
							held: row.held ?? undefined,
							lastStepAt: row.lastStepAt ?? undefined,
						}) ?? null,
				),
			}),
		),
		lifetimes: kind(z.object({ rows: z.array(AskRow) }), z.object({ ms: z.array(z.int()) }), (input) => ({
			ms: input.rows.map((row) =>
				cacheLifetimeMs(
					{ kind: row.kind, ...(row.long ? { ttl: "1h" as const } : {}) },
					row.foundMs ?? undefined,
				),
			),
		})),
	},
	sources: casesFor("reminder", reminderCases),
});
