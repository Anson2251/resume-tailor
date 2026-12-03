/**
 * UI-only state that must survive pane unmounts (App uses `v-if` on pane and
 * preview-tab views, so component-local state dies on a switch). Domain state
 * never belongs here — that lives in the workspace store (`useWorkspace.ts`).
 *
 * Pure module, no Vue imports: unit-tested directly (0.3.0 §F6).
 */

export type PaneSide = 'a' | 'b'

export interface PanelScroll {
	top: number
	left: number
}

/** Stable empty value: callers must never mutate it. */
export const EMPTY_SCROLL: Readonly<PanelScroll> = Object.freeze({ top: 0, left: 0 })

/** Old drafts are dropped beyond this many distinct conversations. */
export const MAX_DRAFTS = 50

const drafts = new Map<string, string>()
const scrolls = new Map<string, PanelScroll>()

const clamp = (value: number): number => (Number.isFinite(value) ? Math.max(0, Math.round(value)) : 0)

/** Key for one pane's chat state (draft + scroll): both panes can host an agent. */
export function agentKey(side: PaneSide, conversationId: string | null | undefined): string {
	return `agent:${side}:${conversationId || 'none'}`
}

/** Key for a scrollable surface inside a pane ("form", "letter", "jd", "preview"). */
export function scrollKey(kind: 'form' | 'letter' | 'jd' | 'preview', side: PaneSide, detail?: string): string {
	return `${kind}:${side}${detail ? `:${detail}` : ''}`
}

export function getAgentDraft(key: string): string {
	return drafts.get(key) ?? ''
}

/** Empty drafts are removed instead of stored (the composer is empty again). */
export function setAgentDraft(key: string, draft: string): void {
	if (!draft) {
		drafts.delete(key)
		return
	}
	// Re-inserting keeps the most recently edited keys at the end of the Map.
	drafts.delete(key)
	drafts.set(key, draft)
	while (drafts.size > MAX_DRAFTS) {
		const oldest = drafts.keys().next().value
		if (oldest === undefined) break
		drafts.delete(oldest)
	}
}

export function clearAgentDraft(key: string): void {
	drafts.delete(key)
}

/** Saved scroll for a key, or the shared empty value. */
export function getScroll(key: string): Readonly<PanelScroll> {
	return scrolls.get(key) ?? EMPTY_SCROLL
}

/** Save a scroll position; omitted axes keep their current value. */
export function setScroll(key: string, scroll: Partial<PanelScroll>): void {
	const previous = scrolls.get(key) ?? EMPTY_SCROLL
	const next = {
		top: scroll.top === undefined ? previous.top : clamp(scroll.top),
		left: scroll.left === undefined ? previous.left : clamp(scroll.left),
	}
	if (next.top === 0 && next.left === 0) {
		scrolls.delete(key)
		return
	}
	scrolls.set(key, next)
}

/** Forget everything (used by tests and by a full workspace reset). */
export function clearPanelUi(): void {
	drafts.clear()
	scrolls.clear()
}
