// A lone surrogate, which no case can carry: a Rust string and a JSON reader both replace one.

import { expect, it } from "bun:test";
import { ABSENT, imageOf } from "../files/text";

it("refuses a text that holds an unpaired surrogate", () => {
	const made = imageOf("a.ts", "x\ud800y", ABSENT);
	expect(made.ok ? "ok" : made.error.code).toBe("unpairedSurrogates");
});
