// Run-scoped file ledger.

import type { VisibleFile } from "@nyaaai/contract/shapes/history";
import type { CallEffect } from "@nyaaai/contract/shapes/thread";
import { visibleHash } from "./text";

////////////////////////////////
//  Interfaces & Types

export interface SeenRead {
	/** Any view held. */
	read(file: string, scope?: string): boolean;
	/** True for matching text. */
	current(file: string, text: string, scope?: string): boolean;
	/** Entire file held. */
	whole(file: string, scope?: string): boolean;
}

export interface SeenView {
	hash: string;
	whole: boolean;
}

////////////////////////////////
//  Classes

/** Host-owned run ledger. */
export class SeenFiles implements SeenRead {
	private readonly views = new Map<string, SeenView>();
	private readonly held = new Map<string, Map<string, boolean>>();

	private key(file: string, scope?: string): string {
		return scope === undefined ? file : `${scope}\0${file}`;
	}

	saw(file: string, text: string, whole: boolean, scope?: string): void {
		this.views.set(this.key(file, scope), { hash: visibleHash(text), whole });
	}

	forget(file: string, scope?: string): void {
		this.views.delete(this.key(file, scope));
	}

	read(file: string, scope?: string): boolean {
		return this.views.has(this.key(file, scope));
	}

	current(file: string, text: string, scope?: string): boolean {
		return this.views.get(this.key(file, scope))?.hash === visibleHash(text);
	}

	whole(file: string, scope?: string): boolean {
		return this.views.get(this.key(file, scope))?.whole === true;
	}

	view(file: string, scope?: string): SeenView | undefined {
		return this.views.get(this.key(file, scope));
	}

	/** Tag was model-visible. */
	confirmed(file: string, tag: string): boolean {
		return this.held.get(file)?.get(tag) === true;
	}

	/** Tag visibility is monotonic. */
	bounced(file: string, tag: string, visible = true): void {
		const tags = this.held.get(file) ?? new Map<string, boolean>();
		tags.set(tag, visible || tags.get(tag) === true);
		this.held.set(file, tags);
	}

	fork(): SeenFiles {
		const copy = new SeenFiles();
		for (const [file, view] of this.views) copy.views.set(file, view);
		for (const [file, tags] of this.held) copy.held.set(file, new Map(tags));
		return copy;
	}

	/** Engine fold is authoritative. */
	reconcile(visible: readonly VisibleFile[]): void {
		this.views.clear();
		this.held.clear();
		for (const { file, scope, hash, whole, held } of visible) {
			if (hash !== undefined) this.views.set(this.key(file, scope), { hash, whole });
			for (const tag of held ?? []) this.bounced(file, tag);
		}
	}

	/** One effect between reconciles. */
	record(effect: CallEffect | undefined, ok: boolean): void {
		if (effect?.kind === "held") for (const tag of effect.tags) this.bounced(effect.file, tag);
		if (effect?.kind === "read" && ok) {
			const key = this.key(effect.file, effect.scope);
			const prior = this.views.get(key);
			if (effect.hash === undefined) this.views.delete(key);
			else {
				const whole = effect.whole === true || (prior?.hash === effect.hash && prior.whole);
				this.views.set(key, { hash: effect.hash, whole });
			}
		}
		if (effect?.kind !== "written") return;
		for (const file of effect.files) {
			const key = this.key(file, effect.scope);
			const view = ok ? effect.views?.find((held) => held.file === file) : undefined;
			if (view === undefined) this.views.delete(key);
			else this.views.set(key, { hash: view.hash, whole: view.whole });
		}
	}
}
