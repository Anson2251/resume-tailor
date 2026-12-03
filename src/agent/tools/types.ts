/**
 * Shared types and helpers for the domain tool modules in `src/agent/tools/`.
 * `JobMutations` is the write surface a caller implements; the rest is
 * validation and result shaping reused by more than one domain.
 */

import { CUSTOM_ITEM_FIELDS, SECTION_FIELDS, isSectionKey } from '../../data/resume'
import type { ContentItem, Job, MasterResume, MemoryNote } from '../../data/types'

export interface JobMutations {
	applyOverride: (itemId: string, patch: Record<string, string | boolean>) => void
	/** Append a new Master item (experience/projects) and show it on the active job. Returns the new id, or null when rejected. */
	addItem: (section: 'experience' | 'projects', fields: Record<string, string | boolean>) => string | null
	setCoverLetter: (text: string) => void
	setLetterField: (field: string, value: string | boolean) => void
	setVisibility: (section: string, ids: string[]) => void
	setTitle: (title: string) => void
	setSummary: (summary: string) => void
	/** Ask the user to confirm a mass-hide (hiding > half a section). Resolves true when accepted. */
	confirmHide: (hidden: number, total: number) => Promise<boolean>
	saveNote: (note: { id?: string; title: string; body: string }) => MemoryNote | null
	deleteNote: (id: string) => boolean
	patchNote: (id: string, search: string, replace: string) => PatchResult
	/** Record that the gap analysis is done (stage 2 provenance). */
	markAnalyzed: (by: 'user' | 'mira') => void
}

/** Outcome of a notebook string patch: exactly-one-match replaces, anything else refuses. */
export type PatchResult =
	| { ok: true; note: MemoryNote; beforeChars: number; afterChars: number }
	| { ok: false; reason: 'not_found' | 'no_match' | 'multiple' | 'too_long'; matches: number }

/**
 * What one `agentToolsFor` call closes over: the active profile, the shared
 * Master content, and the UI write callbacks. Passing the same context to every
 * domain factory keeps the split tool set behaviorally identical to the
 * original single closure.
 */
export interface ToolContext {
	job: Job
	master: MasterResume
	mutate: JobMutations
}

export const ok = (text: string, details: Record<string, unknown> = {}) => ({
	content: [{ type: 'text' as const, text }],
	details,
})

export const err = (text: string, details: Record<string, unknown> = {}) => ({
	content: [{ type: 'text' as const, text: `Error: ${text}` }],
	details: { error: true, ...details },
})

export function masterGuard(job: Job): ReturnType<typeof err> | null {
	if (job.kind !== 'master') return null
	return err(
		'This is the Master profile (shared canonical content). Title, summary, visibility, and cover letter live on job profiles — switch to a job to tailor those. Field rewrites are allowed here and refine the shared wording.',
	)
}

export function allMasterItems(master: MasterResume): Map<string, { item: ContentItem; section: string }> {
	const byId = new Map<string, { item: ContentItem; section: string }>()
	const put = (section: string, list: ContentItem[] | undefined): void => {
		for (const item of list || []) byId.set(item.id, { item, section })
	}
	put('experience', master.experience)
	put('projects', master.projects)
	put('education', master.education)
	put('skills', master.skills)
	for (const s of master.customSections || []) put(s.id, s.items)
	return byId
}

export function allowedFields(section: string): string[] | null {
	if (isSectionKey(section)) return SECTION_FIELDS[section]
	// Custom-section ids accept the generic custom item fields.
	return CUSTOM_ITEM_FIELDS
}

export function fieldAllowed(
	itemId: string,
	field: string,
	master: MasterResume,
): { section: string } | { error: string } {
	const found = allMasterItems(master).get(itemId)
	if (!found) return { error: `Unknown item id "${itemId}". Call read_resume first to list valid ids.` }
	const fields = allowedFields(found.section)
	if (!fields || !fields.includes(field)) {
		return {
			error: `Field "${field}" is not editable on this item. Allowed: ${(fields || []).join(', ') || '(none)'}.`,
		}
	}
	return { section: found.section }
}
