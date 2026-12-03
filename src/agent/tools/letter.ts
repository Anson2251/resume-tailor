import { Type } from '@earendil-works/pi-ai'
import type { AgentTool } from '@earendil-works/pi-agent-core'
import { err, masterGuard, ok, type ToolContext } from './types'

/**
 * Job-tailoring tools for the profile headline and cover letter: title,
 * summary, letter body, and the structured letter fields.
 */
export function letterTools({ job, mutate }: ToolContext) {
	const updateTitle: AgentTool = {
		name: 'update_title',
		label: 'Update title',
		description: 'Replace the job-tailored resume title (the headline role shown under the name).',
		parameters: Type.Object({ title: Type.String() }),
		execute: async (_id, params) => {
			const p = params as { title: string }
			const blocked = masterGuard(job)
			if (blocked) return blocked
			if (typeof p.title !== 'string') return err('title is required.')
			if (p.title.length > 160) return err('Title is too long (max 160 chars).')
			const before = job.title || ''
			mutate.setTitle(p.title)
			return ok(`Title updated (${before.length} → ${p.title.length} chars).`, { before, after: p.title })
		},
	}

	const updateSummary: AgentTool = {
		name: 'update_summary',
		label: 'Update summary',
		description: 'Replace the job-tailored professional summary (markdown). Keep it concise and JD-aligned.',
		parameters: Type.Object({ summary: Type.String() }),
		execute: async (_id, params) => {
			const p = params as { summary: string }
			const blocked = masterGuard(job)
			if (blocked) return blocked
			if (typeof p.summary !== 'string') return err('summary is required.')
			if (p.summary.length > 4000) return err('Summary is too long (max 4000 chars).')
			const before = (job.summary || '').length
			mutate.setSummary(p.summary)
			return ok(`Summary updated (${before} → ${p.summary.length} chars).`, { beforeChars: before })
		},
	}

	const updateCoverLetter: AgentTool = {
		name: 'update_cover_letter',
		label: 'Update cover letter',
		description:
			'Replace the cover letter body (markdown). Only use facts from the resume and JD. Header, recipient and signature render automatically.',
		parameters: Type.Object({ text: Type.String() }),
		execute: async (_id, params) => {
			const text = (params as { text: string }).text
			const blocked = masterGuard(job)
			if (blocked) return blocked
			if (typeof text !== 'string') return err('text is required.')
			if (text.length > 12000) return err('Cover letter is too long (max 12000 chars).')
			const before = (job.letter?.body || '').length
			mutate.setCoverLetter(text)
			return ok(`Cover letter updated (${before} → ${text.length} chars).`, { beforeChars: before })
		},
	}

	const LETTER_FIELDS = [
		'recipientTitle',
		'recipientAddress',
		'jobTitle',
		'postingNumber',
		'showReLine',
		'signoff',
		'dateMode',
		'dateCustom',
		'credentialLine',
	] as const

	const updateLetterField: AgentTool = {
		name: 'update_letter_field',
		label: 'Update letter field',
		description:
			'Update one structured cover-letter field (recipient, Re line, sign-off, date). Use update_cover_letter for the body text.',
		parameters: Type.Object({ field: Type.String(), value: Type.Union([Type.String(), Type.Boolean()]) }),
		execute: async (_id, params) => {
			const p = params as { field: string; value: string | boolean }
			const blocked = masterGuard(job)
			if (blocked) return blocked
			if (!(LETTER_FIELDS as readonly string[]).includes(p.field)) {
				return err(`Unknown letter field "${p.field}". Allowed: ${LETTER_FIELDS.join(', ')}.`)
			}
			if (p.field === 'showReLine') {
				if (typeof p.value !== 'boolean') return err('showReLine needs a boolean value.')
			} else if (p.field === 'dateMode') {
				if (p.value !== 'auto' && p.value !== 'custom') return err('dateMode must be "auto" or "custom".')
			} else {
				if (typeof p.value !== 'string') return err(`${p.field} needs a string value.`)
				if (p.value.length > 2000) return err(`${p.field} is too long (max 2000 chars).`)
			}
			mutate.setLetterField(p.field, p.value)
			return ok(`Letter field ${p.field} updated.`, { field: p.field, after: p.value })
		},
	}

	return { updateTitle, updateSummary, updateCoverLetter, updateLetterField }
}
