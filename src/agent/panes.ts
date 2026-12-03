import { getChildren, getDefaultLeaf, getParent, type ChatThread } from './threads'

export type PaneView = 'form' | 'preview' | 'letter' | 'agent' | 'jdpdf' | 'notes'

export type PreviewTab = 'resume' | 'letter'

export function oppositePreviewTab(tab: PreviewTab): PreviewTab {
	return tab === 'resume' ? 'letter' : 'resume'
}

/**
 * Keep two preview panes on alternative views: when both panes show the preview
 * and their tabs agree, the `keep` pane holds its tab and the other takes the
 * opposite. Tab switches keep the clicked pane; pane switches keep the existing
 * preview so it doesn't jump under the user.
 */
export function syncPreviewTabs(
	a: PaneView,
	b: PaneView,
	tabA: PreviewTab,
	tabB: PreviewTab,
	keep: 'a' | 'b',
): [PreviewTab, PreviewTab] {
	if (a === 'preview' && b === 'preview' && tabA === tabB) {
		if (keep === 'a') return [tabA, oppositePreviewTab(tabA)]
		return [oppositePreviewTab(tabB), tabB]
	}
	return [tabA, tabB]
}

/** Form may only be open in one pane — the other falls back to Preview. */
export function resolvePaneViews(a: PaneView, b: PaneView): [PaneView, PaneView] {
	if (a === 'form' && b === 'form') return ['form', 'preview']
	return [a, b]
}

/**
 * Apply a pane-header selection. If the requested view already occupies the
 * other pane, swap the two views so the chosen panel appears on the side the
 * user picked. Preview is exempt: two preview panes are legitimate (their tabs
 * are kept distinct by syncPreviewTabs), so selecting preview never swaps.
 */
export function selectPaneView(current: [PaneView, PaneView], which: 'a' | 'b', view: PaneView): [PaneView, PaneView] {
	const [a, b] = current
	const currentView = which === 'a' ? a : b
	const otherView = which === 'a' ? b : a
	if (view === currentView) return [a, b]
	if (view !== 'preview' && view === otherView) {
		// Swap: the requested view moves here, the previous view moves across.
		return resolvePaneViews(which === 'a' ? view : currentView, which === 'b' ? view : currentView)
	}
	return resolvePaneViews(which === 'a' ? view : a, which === 'b' ? view : b)
}

/** Child indices from the entry message down to the leaf (wisp thread_decisions). */
export function decisionsForLeaf(t: ChatThread, leafId: string): number[] {
	const path: string[] = []
	let cur: string | null | undefined = leafId
	while (typeof cur === 'string') {
		path.unshift(cur)
		if (cur === t.entryId) break
		cur = t.edges[cur]
		if (cur === undefined) break
	}
	const decisions: number[] = []
	for (let i = 1; i < path.length; i++) decisions.push(getChildren(t, path[i - 1]).indexOf(path[i]))
	return decisions
}

/**
 * Move the viewed branch to the next/previous sibling by reordering children
 * (the default leaf is always the last child). Persists decisions.
 */
export function selectSibling(t: ChatThread, leafId: string, dir: 1 | -1): string {
	const parent = getParent(t, leafId)
	if (!parent) return leafId
	const sibs = getChildren(t, parent)
	if (sibs.length < 2) return leafId
	const next = sibs[(sibs.indexOf(leafId) + dir + sibs.length) % sibs.length]
	for (const id of sibs) {
		if (id === next) continue
		const v = t.edges[id]
		delete t.edges[id]
		t.edges[id] = v
	}
	const v = t.edges[next]
	delete t.edges[next]
	t.edges[next] = v
	t.decisions = decisionsForLeaf(t, next)
	return next
}

/**
 * Make an arbitrary leaf the viewed branch by moving each ancestor step to
 * the last-child position (the default leaf always follows last children).
 * Persists decisions. Returns the leaf id, or the current default when the
 * target is unknown.
 */
export function selectLeaf(t: ChatThread, leafId: string): string {
	const fallback = getDefaultLeaf(t)
	if (!t.messages[leafId]) return fallback ?? leafId
	const path: string[] = []
	let cur: string | null | undefined = leafId
	while (typeof cur === 'string') {
		path.unshift(cur)
		if (cur === t.entryId) break
		cur = t.edges[cur]
		if (cur === undefined) break
	}
	if (path[0] !== t.entryId) return fallback ?? leafId
	for (let i = 1; i < path.length; i++) {
		const parent = path[i - 1]
		const child = path[i]
		const sibs = getChildren(t, parent)
		if (sibs[sibs.length - 1] === child) continue
		for (const id of sibs) {
			if (id === child) continue
			const v = t.edges[id]
			delete t.edges[id]
			t.edges[id] = v
		}
		const v = t.edges[child]
		delete t.edges[child]
		t.edges[child] = v
	}
	t.decisions = decisionsForLeaf(t, leafId)
	return leafId
}
