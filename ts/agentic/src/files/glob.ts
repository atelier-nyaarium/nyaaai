import { asciiLower } from "@nyaaai/contract/text";

////////////////////////////////
//  Interfaces & Types

type GlobStep = { kind: "text"; text: string } | { kind: "star" | "any" | "dirs" | "tail" };

////////////////////////////////
//  Constants

const SLASH = "/";
const STAR = "*";

////////////////////////////////
//  Functions & Helpers

// `*` stays in one part; slash-adjacent `**` may match empty.
function globSteps(glob: string): GlobStep[] {
	const steps: GlobStep[] = [];
	let text = "";
	const push = (kind: Exclude<GlobStep["kind"], "text">) => {
		if (text.length > 0) steps.push({ kind: "text", text });
		text = "";
		steps.push({ kind });
	};
	for (let at = 0; at < glob.length; at++) {
		const char = glob.charAt(at);
		const stars = (from: number) => glob.charAt(from) === STAR && glob.charAt(from + 1) === STAR;
		if (char === SLASH && stars(at + 1)) {
			if (glob.charAt(at + 3) === SLASH) {
				text += SLASH;
				push("dirs");
				at += 3;
			} else {
				push("tail");
				at += 2;
			}
			continue;
		}
		if (char !== STAR) {
			text += char;
			continue;
		}
		if (!stars(at)) {
			push("star");
			continue;
		}
		const dirs = glob.charAt(at + 2) === SLASH;
		push(dirs ? "dirs" : "any");
		at += dirs ? 2 : 1;
	}
	if (text.length > 0) steps.push({ kind: "text", text });
	return steps;
}

/** Whole-path match; each offset is visited once per step. */
function takes(steps: readonly GlobStep[], path: string): boolean {
	const end = path.length;
	let reach = new Uint8Array(end + 1);
	reach[0] = 1;
	for (const step of steps) {
		const next = new Uint8Array(end + 1);
		// Carries an earlier reach.
		let open = false;
		for (let at = 0; at <= end; at++) {
			const reached = reach[at] === 1;
			const slash = path.charAt(at) === SLASH;
			switch (step.kind) {
				case "text":
					if (reached && path.startsWith(step.text, at)) next[at + step.text.length] = 1;
					break;
				case "star":
					open ||= reached;
					if (open) next[at] = 1;
					if (slash) open = false;
					break;
				case "any":
					open ||= reached;
					if (open) next[at] = 1;
					break;
				case "dirs":
					open ||= reached;
					if (reached) next[at] = 1;
					if (open && slash) next[at + 1] = 1;
					break;
				case "tail":
					if (open || reached) next[at] = 1;
					open ||= reached && slash;
					break;
			}
		}
		reach = next;
	}
	return reach[end] === 1;
}

/** Whole-path, ASCII-case-insensitive match. */
export function globMatcher(glob: string): (path: string) => boolean {
	const steps = globSteps(asciiLower(glob));
	return (path) => takes(steps, asciiLower(path));
}

/** Plain names substring-match; globs match whole names; `/` selects paths. ASCII-insensitive. */
export function nameMatcher(pattern: string): (file: string) => boolean {
	const whole = pattern.includes(SLASH);
	const target = (file: string) => (whole ? file : file.slice(file.lastIndexOf(SLASH) + 1));
	if (pattern.includes(STAR)) {
		const glob = globMatcher(pattern);
		return (file) => glob(target(file));
	}
	const needle = asciiLower(pattern);
	return (file) => asciiLower(target(file)).includes(needle);
}
