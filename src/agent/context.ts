import type { Job, MasterResume, PreviewResume } from '../data/types'
import { RESUME_FIELD_CHARS, serializeResumeSnapshot, truncate } from '../data/serialize'
import { buildPreview } from '../data/workspace'
import { jdSourceLabel } from './jd'
import { tailoringProgress } from '../data/progress'

export const JD_CONTEXT_CHARS = 6000
export const COVER_LETTER_CONTEXT_CHARS = 2000
export const NOTE_BODY_CHARS = 4000

// Serialization helpers live with the resume renderers (data layer) so both
// renderings share them; re-exported here for existing callers.
export { RESUME_FIELD_CHARS, truncate }

/** Compact, bounded snapshot of the tailored resume for the system prompt. */
export function resumeSnapshot(job: Job, master: MasterResume): string {
	let preview: PreviewResume | null = null
	try {
		preview = buildPreview(master, job)
	} catch {
		preview = null
	}
	return serializeResumeSnapshot(job, preview)
}

export function jdBlock(job: Job): string {
	if (!job.jobDescription?.trim()) {
		return 'JD: NOT ATTACHED — ask the user to attach or paste the posting (JD pane) before tailoring. Give only generic advice until then.'
	}
	const label = jdSourceLabel(job) ?? 'attached'
	return [
		`JD: ATTACHED (${label}, ${job.jobDescription.length} chars)`,
		'--- JD text begins ---',
		truncate(job.jobDescription, JD_CONTEXT_CHARS),
		'--- JD text ends ---',
	].join('\n')
}

export function coverLetterBlock(job: Job): string {
	const letter = job.letter
	const text = (letter?.body || '').trim()
	const header = [
		letter?.recipientTitle?.trim(),
		letter?.jobTitle?.trim(),
		letter?.postingNumber?.trim() ? `Posting ${letter.postingNumber.trim()}` : '',
	]
		.filter(Boolean)
		.join(' | ')
	if (!text) return `Cover letter: empty draft.${header ? ` (${header})` : ''}`
	return `Cover letter draft (${text.length} chars)${header ? ` — ${header}` : ''}:\n${truncate(text, COVER_LETTER_CONTEXT_CHARS)}`
}

/** Index-only notebook block: titles go into every prompt, bodies stay behind read_note. */
export function notebookBlock(master: MasterResume): string {
	const notes = master?.notes || []
	if (!notes.length)
		return 'Notebook: empty — no private notes yet. If the user shares background worth reusing, save it with save_note.'
	const titles = notes.map((n) => n.title?.trim() || '(untitled)').slice(0, 30)
	const extra = notes.length > 30 ? ` (+${notes.length - 30} more)` : ''
	return [
		`Notebook: ${notes.length} private note(s) — ${titles.join(' | ')}${extra}`,
		'Check list_notes / search_notes / read_note before asking the user to repeat background they may have written down.',
	].join('\n')
}

/** Grounded per-job context appended to the base system prompt on every request. */
export function buildJobContext(job: Job, master: MasterResume): string {
	const scope =
		job.kind === 'master'
			? '## Scope: MASTER profile (shared canonical content). Coach freely and edit shared content (wording and entries) — title/summary/visibility/letter tools refuse on Master. Ask the user to switch to (or create) a job profile for tailoring.'
			: null
	return [
		`## Active job: ${job.name || '(untitled)'}`,
		...(scope ? [scope, ''] : []),
		jdBlock(job),
		...(job.kind === 'job' ? [tailoringProgress(job).summary] : []),
		'',
		'## Tailored resume snapshot',
		resumeSnapshot(job, master),
		'',
		notebookBlock(master),
		'',
		`## ${coverLetterBlock(job)}`,
	].join('\n')
}

/** Base prompt + live job context. The base stays user-editable in settings. */
export function composeSystemPrompt(base: string, job: Job, master: MasterResume): string {
	const clean = (base || '').trim()
	return `${clean}\n\n---\n${buildJobContext(job, master)}`
}
