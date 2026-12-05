// Sentences for model notices.

////////////////////////////////
//  Functions & Helpers

/** Undefined: the label is unknown. */
export function overloadedText(model: string | undefined): string {
	return `${model ?? "The model"} is overloaded at its provider.`;
}

/** Undefined: the label is unknown. */
export function contextLengthText(model: string | undefined): string {
	return `The request does not fit ${model === undefined ? "the model" : `${model}'s`} context window.`;
}

/** Undefined: the label is unknown. */
export function unavailableText(model: string | undefined, entry: string | undefined): string {
	return `${model ?? "The model"} is unavailable on ${entry ?? "its provider"}.`;
}
