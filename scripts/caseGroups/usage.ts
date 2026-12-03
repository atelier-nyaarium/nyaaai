import { appOf, callRecordOf, dayOf, linesOf, lineText, statsLineOf } from "@nyaaai/agentic/usage/record";
import * as text from "@nyaaai/agentic/usage/text";
import { usageView } from "@nyaaai/agentic/usage/view";
import { z } from "@nyaaai/contract/shape";
import { CallRecord, StatsLine, UsageAsk, UsageLine, UsageRecord, UsageView } from "@nyaaai/contract/shapes/usage";
import { steppedClock } from "@nyaaai/contract/time";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { usageCases } from "../caseSources/usage";
import { usageViewCases } from "../caseSources/usageView";

const Offsets = z.array(z.object({ fromMs: z.int(), minutes: z.int() }));

/** Non-finite values set at paths before the call is used. */
const NonFinite = z.array(z.object({ path: z.string(), is: z.enum(["notANumber", "plusInfinity", "minusInfinity"]) }));

const FLOATS = {
	notANumber: Number.NaN,
	plusInfinity: Number.POSITIVE_INFINITY,
	minusInfinity: Number.NEGATIVE_INFINITY,
};

/** `value` copied with each path set to its non-finite number; a dot goes one level in. */
function withNonFinite(value: unknown, set: z.output<typeof NonFinite>): unknown {
	const held = structuredClone(value) as Record<string, unknown>;
	for (const { path, is } of set) {
		const keys = path.split(".");
		let at: Record<string, unknown> = held;
		for (const key of keys.slice(0, -1)) at = at[key] as Record<string, unknown>;
		at[keys[keys.length - 1] as string] = FLOATS[is];
	}
	return held;
}

const pathText = (path: ReadonlyArray<string | number>): string => path.join(".");

export const usage = caseGroup("usage", {
	kinds: {
		/** `call` is a metered call, with nulls and `nonFinite` numbers. `refusedAt` is the dotted path of the first refused field; record, line and day are then null. `day` is the day `nowMs` falls on under `offsets`. */
		record: kind(
			z.object({
				call: z.unknown(),
				nonFinite: NonFinite,
				id: z.string(),
				home: z.string(),
				nowMs: z.int(),
				offsets: Offsets,
			}),
			z.object({
				record: CallRecord.nullable(),
				refusedAt: z.string().nullable(),
				line: z.string().nullable(),
				day: z.string().nullable(),
			}),
			(input) => {
				const built = callRecordOf(
					withNonFinite(input.call, input.nonFinite) as Parameters<typeof callRecordOf>[0],
					input.id,
					input.home,
				);
				const day = dayOf(input.nowMs, steppedClock(0, 0, input.offsets)) ?? null;
				if (!built.ok) return { record: null, refusedAt: pathText(built.path), line: null, day };
				return { record: built.value, refusedAt: null, line: lineText({ call: built.value }), day };
			},
		),
		/** The same for a generation's stats. `stats` may hold nulls. */
		stats: kind(
			z.object({ stats: z.unknown(), nonFinite: NonFinite, id: z.string() }),
			z.object({
				line: StatsLine.nullable(),
				refusedAt: z.string().nullable(),
				text: z.string().nullable(),
			}),
			(input) => {
				const built = statsLineOf(
					input.id,
					withNonFinite(input.stats, input.nonFinite) as Parameters<typeof statsLineOf>[1],
				);
				if (!built.ok) return { line: null, refusedAt: pathText(built.path), text: null };
				return { line: built.value, refusedAt: null, text: lineText(built.value) };
			},
		),
		/** A day file read: what fits, and lines dropped. */
		lines: kind(
			z.object({ text: z.string() }),
			z.object({ lines: z.array(UsageLine), dropped: z.int() }),
			(input) => linesOf(input.text),
		),
		/** A folder shown with home as `~`; null for a blank folder, which records no `app`. */
		app: kind(
			z.object({ rows: z.array(z.object({ folder: z.string(), home: z.string() })) }),
			z.object({ apps: z.array(z.string().nullable()) }),
			(input) => ({ apps: input.rows.map((row) => appOf(row.folder, row.home) ?? null) }),
		),
		/** The local day of each instant under the zone `offsets` script; null outside years 0000 to 9999. */
		day: kind(
			z.object({ offsets: Offsets, instants: z.array(z.int()) }),
			z.object({ days: z.array(z.string().nullable()) }),
			(input) => {
				const clock = steppedClock(0, 0, input.offsets);
				return { days: input.instants.map((at) => dayOf(at, clock) ?? null) };
			},
		),
		/** `names` is the host's naming; a model it lacks is its own key and display. */
		view: kind(
			z.object({
				records: z.array(UsageRecord),
				ask: UsageAsk,
				names: z.array(
					z.object({
						model: z.string(),
						key: z.string(),
						label: z.string().exactOptional(),
						display: z.string(),
					}),
				),
			}),
			z.object({ view: UsageView }),
			(input) => ({
				view: usageView(
					input.records,
					input.ask,
					(model) => input.names.find((row) => row.model === model) ?? { key: model, display: model },
				),
			}),
		),
		/** Each text helper over its own list. */
		text: kind(
			z.object({
				usd: z.array(z.number()),
				spent: z.array(z.object({ usd: z.number().nullable(), estimated: z.boolean() })),
				cost: z.array(z.object({ usd: z.number(), estimated: z.boolean() })),
				tokens: z.array(z.number()),
				durations: z.array(z.number().nullable()),
				speeds: z.array(z.number().nullable()),
				failures: z.array(z.string()),
				failed: z.array(z.object({ failed: z.int().min(0), rate: z.number(), reason: z.string().nullable() })),
				features: z.array(z.string()),
			}),
			z.object({
				usd: z.array(z.string()),
				spent: z.array(z.string()),
				cost: z.array(z.string()),
				tokens: z.array(z.string()),
				durations: z.array(z.string()),
				speeds: z.array(z.string()),
				failures: z.array(z.string()),
				failed: z.array(z.string()),
				features: z.array(z.string()),
			}),
			(input) => ({
				usd: input.usd.map(text.usd),
				spent: input.spent.map((row) => text.spentText(row.usd, row.estimated)),
				cost: input.cost.map((row) => text.costText(row.usd, row.estimated)),
				tokens: input.tokens.map(text.tokensText),
				durations: input.durations.map(text.durationText),
				speeds: input.speeds.map(text.speedText),
				failures: input.failures.map(text.failureText),
				failed: input.failed.map(text.failedText),
				features: input.features.map(text.featureText),
			}),
		),
	},
	sources: casesFor("usage", usageCases, usageViewCases),
});
