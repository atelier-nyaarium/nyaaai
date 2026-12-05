// How much of a step a tool's results may fill, and the cut that keeps one inside its room.

import { numberText } from "@nyaaai/contract/number";
import type { ToolAnswer } from "@nyaaai/contract/shapes/conversation";
import type { CallEffect } from "@nyaaai/contract/shapes/thread";
import { headOf, textLength } from "@nyaaai/contract/text";
import { resultCut } from "../prompts";
import { type Budget, budgetOf, RequestSizer } from "./budget";

////////////////////////////////
//  Constants

/** Of the pool, what one step's results may fill together. */
export const RESULT_SHARE = 0.25;

////////////////////////////////
//  Functions & Helpers

/** Characters one step's results may fill. */
export const stepShareOf = (budget: Pick<Budget, "poolTokens">, sizer: Pick<RequestSizer, "charsOf">): number =>
	sizer.charsOf(Math.floor(budget.poolTokens * RESULT_SHARE));

/** The share of the default window: the room of a result whose model is unknown. */
export const resultCeiling = (): number => stepShareOf(budgetOf(undefined), new RequestSizer());

/** The head that fits `room` with the marker after it; the marker alone when no head fits. `shown` counts the head. */
export function cutText(text: string, room: number): { text: string; shown: number } {
	const total = textLength(text);
	if (total <= room) return { text, shown: total };
	const marker = (shown: number) => resultCut({ shown: numberText(shown), total: numberText(total) });
	// The marker for `room` is at least as long as the one for any shorter head.
	const head = headOf(text, Math.max(0, room - textLength(marker(room)) - 1));
	const shown = textLength(head);
	return { text: shown === 0 ? marker(0) : `${head}\n${marker(shown)}`, shown };
}

/** What a cut keeps of an effect: what it changed. The same object when it drops nothing. */
function cutEffect(effect: CallEffect | undefined): CallEffect | undefined {
	if (effect?.kind === "held") return effect;
	if (effect?.kind !== "written") return undefined;
	if (effect.views === undefined) return effect;
	const { views: _, ...changed } = effect;
	return changed;
}

/** A cut result keeps what it changed and drops what it claims was shown. */
export function cutAnswer<A extends ToolAnswer>(answer: A, room: number): { answer: A; shown: number } {
	const { text, shown } = cutText(answer.result.text, room);
	if (text === answer.result.text) return { answer, shown };
	const { effect, ...rest } = answer;
	const kept = cutEffect(effect);
	return {
		answer: { ...rest, ...(kept === undefined ? {} : { effect: kept }), result: { ...answer.result, text } } as A,
		shown,
	};
}

/** A result a host lands itself, held to the ceiling. */
export const lateCut = <A extends ToolAnswer>(answer: A): A => cutAnswer(answer, resultCeiling()).answer;

/** Rooms for results landing together: each one that fits an even part stays whole, the rest share what is left. */
export function sharedRooms(lengths: readonly number[], left: number): number[] {
	const rooms = lengths.map(() => 0);
	let open = lengths.map((_, index) => index);
	let rest = Math.max(0, left);
	while (open.length > 0) {
		const even = Math.floor(rest / open.length);
		const fits = open.filter((index) => (lengths[index] ?? 0) <= even);
		if (fits.length === 0) {
			for (const index of open) rooms[index] = even;
			break;
		}
		for (const index of fits) {
			rooms[index] = lengths[index] ?? 0;
			rest -= lengths[index] ?? 0;
		}
		open = open.filter((index) => !fits.includes(index));
	}
	return rooms;
}
