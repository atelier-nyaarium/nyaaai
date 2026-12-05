// What the summarizer sizes a piece by is what `ask` sends.

import { expect, it } from "bun:test";
import { ask, type Question, questionParts } from "@nyaaai/agentic/conversation/ask";
import { RequestSizer } from "@nyaaai/agentic/conversation/budget";
import type { Resolved } from "@nyaaai/agentic/provider/resolver";
import { countedIds } from "@nyaaai/contract/id";
import type { CanonicalRequest } from "@nyaaai/contract/shapes/step";
import { fakeScheduler, TimerWheel } from "@nyaaai/testkit/scheduler";
import { scriptedEngine } from "../caseGroups/conversation";
import { finish, text } from "../caseSources/codecFixtures";
import { LUNA, START, USAGE } from "../caseSources/lifecycleKit";
import { DONE_TEXT, frame, SSE_HEAD } from "../caseSources/transportKit";

////////////////////////////////
//  Constants

const QUESTION: Question = {
	model: LUNA,
	use: { name: "chat", requires: [], hides: true },
	tag: { feature: "chat" },
	system: [{ title: "Role", body: "You judge files." }],
	text: "Is it good?",
	answer: {
		name: "verdict",
		schema: {
			type: "object",
			properties: { good: { type: "boolean" } },
			required: ["good"],
			additionalProperties: false,
		},
	},
};

////////////////////////////////
//  Tests

it("the first request ask sends measures as its question parts", async () => {
	const scheduler = fakeScheduler(new TimerWheel(START));
	const { engine, close } = scriptedEngine(
		{
			startMs: START,
			entries: [{ id: "a", kind: "openrouter", label: "Alpha" }],
			keys: { a: { kind: "key", key: "fake-key-one" } },
			rows: [LUNA],
			exchanges: [
				{
					status: 200,
					headers: SSE_HEAD,
					chunks: [frame(text('{"good":true}')), frame(finish("stop", USAGE)), DONE_TEXT],
				},
			],
		},
		scheduler,
		() => {},
	);
	const sent: CanonicalRequest[] = [];
	const recorded = (route: Resolved): Resolved => {
		const real = route.transport;
		const transport: Resolved["transport"] = {
			stream: (codec, request, signal) => {
				sent.push(request);
				return real.stream(codec, request, signal);
			},
			complete: (...given) => real.complete(...given),
			getJson: (...given) => real.getJson(...given),
		};
		return { ...route, transport };
	};
	const routes = engine.resolver.routes.bind(engine.resolver);
	engine.resolver.routes = async (key, use) => {
		const routed = await routes(key, use);
		if (!routed.ok) return routed;
		const [first, ...rest] = routed.candidates;
		return { ...routed, candidates: [recorded(first), ...rest.map(recorded)] };
	};

	const asked = await ask({ engine, scheduler, ids: countedIds("x") }, QUESTION);
	close();

	expect(asked.result.outcome).toBe("done");
	const [first] = sent;
	if (first === undefined) throw new Error("ask sent nothing");
	const sizer = new RequestSizer();
	expect(sizer.measure(first)).toEqual(sizer.measure(questionParts(QUESTION)));
});
