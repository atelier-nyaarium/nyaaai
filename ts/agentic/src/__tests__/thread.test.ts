import { describe, expect, test } from "bun:test";
import type { Thread } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import { applyEvents } from "../thread/apply";

const EMPTY: Thread = { version: 1, id: "t1", title: "", createdAt: 0, lastActivity: 0, runs: [], entries: [] };

describe("applyEvent", () => {
	test("a field outside an event's shape never reaches the record", () => {
		const leaky = { kind: "message", id: "m1", at: 1, text: "hi", authorization: "Bearer key" };
		const thread = applyEvents(EMPTY, [leaky as ThreadEvent]);
		expect(thread).toMatchObject({ entries: [{ kind: "message", id: "m1" }] });
		expect(JSON.stringify(thread)).not.toContain("authorization");
	});

	test("a value that is no event is refused", () => {
		expect(applyEvents(EMPTY, [{ kind: "message", id: "m1" } as ThreadEvent])).toBe("malformed");
	});
});
