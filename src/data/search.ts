import { buildPreview } from './workspace'
import type { Job, MasterResume } from './types'

/** One highlighted run inside an excerpt: `hit` parts render inside `<mark>`. */
export interface ExcerptSegment {
	text: string
	hit: boolean
}

/** A single searchable field that matched the query. */
export interface FieldHit {
	key: string
	label: string
	segments: ExcerptSegment[]
	/** Plain excerpt text, for NHighlight. */
	text: string
	/** Literal hit strings, for NHighlight patterns. */
	patterns: string[]
	matchCount: number
	truncatedBefore: boolean
	truncatedAfter: boolean
}

/** A structured meta value (profile name, company, …) with inline match highlights. */
export interface MetaField {
	key: string
	label: string
	value: string
	/** Full-value highlight segments when matched, else null (shown plain). */
	segments: ExcerptSegment[] | null
	/** Plain value text, for NHighlight. */
	text: string
	/** Literal hit strings, for NHighlight patterns (empty when unmatched). */
	patterns: string[]
	matchCount: number
}

/** A document (one profile or one note) that matched the query. */
export interface SearchHit {
	kind: 'profile' | 'note'
	id: string
	title: string
	subtitle: string
	totalMatches: number
	/** Structured meta values, shown as labeled rows (profiles only; empty for notes). */
	meta: MetaField[]
	/** Long-form content matches, shown as excerpt blocks. */
	fields: FieldHit[]
}

export interface SearchDocumentField {
	key: string
	label: string
	value: string
}

export interface SearchDocument {
	kind: 'profile' | 'note'
	id: string
	title: string
	subtitle: string
	/** Long-form content: matched values become excerpt blocks. */
	fields: SearchDocumentField[]
	/** Structured meta: matched values are highlighted inline, all values shown. */
	metaFields?: SearchDocumentField[]
}

const EXCERPT_FULL_MAX = 280
const EXCERPT_WINDOW = 260
const EXCERPT_BEFORE = 90

/** Query form users type; matching ignores case and all whitespace. */
export function normalizeQuery(query: string): string {
	return (query || '').toLowerCase().replace(/\s+/g, '')
}

interface NormText {
	norm: string
	map: number[]
}

/** Lowercased, whitespace-stripped haystack plus norm-index → original-index map. */
function normalizeWithMap(text: string): NormText {
	let norm = ''
	const map: number[] = []
	for (let i = 0; i < text.length; i++) {
		const ch = text[i]
		if (/\s/.test(ch)) continue
		norm += ch.toLowerCase()
		map.push(i)
	}
	return { norm, map }
}

export interface OrigRange {
	start: number
	end: number
}

/** All match ranges (original string coords, end-exclusive) for a normalized query. */
export function findRanges(text: string, normQuery: string): OrigRange[] {
	if (!normQuery) return []
	if (!text) return []
	const { norm, map } = normalizeWithMap(text)
	if (!norm) return []
	const ranges: OrigRange[] = []
	let from = 0
	for (;;) {
		const at = norm.indexOf(normQuery, from)
		if (at === -1) break
		const start = map[at]
		const end = map[at + normQuery.length - 1] + 1
		ranges.push({ start, end })
		from = at + normQuery.length
		if (from >= norm.length) break
	}
	return ranges
}

/** Clip match ranges to an excerpt window and split into highlight segments. */
function toSegments(text: string, ranges: OrigRange[], start: number, end: number): ExcerptSegment[] {
	const clipped = ranges
		.filter((r) => r.end > start && r.start < end)
		.map((r) => ({ start: Math.max(r.start, start), end: Math.min(r.end, end) }))
		.sort((a, b) => a.start - b.start)
	const segments: ExcerptSegment[] = []
	let cursor = start
	for (const r of clipped) {
		if (r.start > cursor) segments.push({ text: text.slice(cursor, r.start), hit: false })
		if (r.end > Math.max(r.start, cursor)) {
			segments.push({ text: text.slice(Math.max(r.start, cursor), r.end), hit: true })
			cursor = r.end
		}
	}
	if (cursor < end) segments.push({ text: text.slice(cursor, end), hit: false })
	return segments.filter((s) => s.text.length > 0)
}

/** NHighlight consumes one plain string plus the literal hit strings. */
function highlightParts(segments: ExcerptSegment[]): { text: string; patterns: string[] } {
	return {
		text: segments.map((s) => s.text).join(''),
		patterns: [...new Set(segments.filter((s) => s.hit && s.text).map((s) => s.text))],
	}
}

/** Build one excerpt (context around the first hit) for a matching field value. */
export function excerptFor(text: string, normQuery: string): FieldHit | null {
	const ranges = findRanges(text, normQuery)
	if (!ranges.length) return null
	let start = 0
	let end = text.length
	if (text.length > EXCERPT_FULL_MAX) {
		start = Math.max(0, ranges[0].start - EXCERPT_BEFORE)
		if (start + EXCERPT_WINDOW > text.length) start = Math.max(0, text.length - EXCERPT_WINDOW)
		end = Math.min(text.length, start + EXCERPT_WINDOW)
	}
	const segments = toSegments(text, ranges, start, end)
	return {
		key: '',
		label: '',
		segments,
		...highlightParts(segments),
		matchCount: ranges.length,
		truncatedBefore: start > 0,
		truncatedAfter: end < text.length,
	}
}

/** Search pre-built documents; returns hits sorted by relevance (most matches first). */
export function searchDocuments(docs: SearchDocument[], query: string): SearchHit[] {
	const nq = normalizeQuery(query)
	if (!nq) return []
	const hits: SearchHit[] = []
	for (const doc of docs) {
		const fields: FieldHit[] = []
		const meta: MetaField[] = []
		let total = 0
		for (const field of doc.metaFields || []) {
			if (!field.value || !field.value.trim()) continue
			const ranges = findRanges(field.value, nq)
			if (ranges.length) {
				total += ranges.length
				const segments = toSegments(field.value, ranges, 0, field.value.length)
				meta.push({
					key: field.key,
					label: field.label,
					value: field.value,
					segments,
					...highlightParts(segments),
					matchCount: ranges.length,
				})
			} else {
				meta.push({
					key: field.key,
					label: field.label,
					value: field.value,
					segments: null,
					text: field.value,
					patterns: [],
					matchCount: 0,
				})
			}
		}
		for (const field of doc.fields) {
			if (!field.value || !field.value.trim()) continue
			const excerpt = excerptFor(field.value, nq)
			if (!excerpt) continue
			total += excerpt.matchCount
			fields.push({ ...excerpt, key: field.key, label: field.label })
		}
		if (fields.length || meta.some((m) => m.matchCount > 0)) {
			fields.sort((a, b) => b.matchCount - a.matchCount)
			hits.push({
				kind: doc.kind,
				id: doc.id,
				title: doc.title,
				subtitle: doc.subtitle,
				totalMatches: total,
				meta,
				fields,
			})
		}
	}
	hits.sort((a, b) => b.totalMatches - a.totalMatches || a.title.localeCompare(b.title))
	return hits
}

function nonEmpty(value: unknown): value is string {
	return typeof value === 'string' && value.trim().length > 0
}

/** Flatten one job (meta + letter + tailored resume content) into a search document. */
export function jobToDocument(job: Job, master: MasterResume): SearchDocument {
	const title = job.company ? `${job.company} — ${job.jobTitleTarget || job.name}` : job.name || 'Untitled job'
	const subtitle = job.kind === 'master' ? 'Master profile · shared content' : 'Job profile'
	// Structured meta: short identifying values shown as labeled rows on the card.
	const metaFields: SearchDocumentField[] = []
	const pushMeta = (key: string, label: string, value: unknown): void => {
		if (nonEmpty(value)) metaFields.push({ key, label, value })
	}
	pushMeta('name', 'Profile name', job.name)
	pushMeta('company', 'Company', job.company)
	pushMeta('role', 'Target role', job.jobTitleTarget)
	pushMeta('headline', 'Headline', job.title)
	// Long-form content: matched values shown as excerpt blocks on the card.
	const fields: SearchDocumentField[] = []
	const push = (key: string, label: string, value: unknown): void => {
		if (nonEmpty(value)) fields.push({ key, label, value })
	}
	push('summary', 'Summary', job.summary)
	push('jd', 'Job description', job.jobDescription)
	push('url', 'Job URL', job.jobUrl)
	if (job.letter) {
		push('letterBody', 'Cover letter', job.letter.body)
		const header = [
			job.letter.recipientTitle,
			job.letter.recipientAddress,
			job.letter.jobTitle,
			job.letter.postingNumber,
		]
			.filter((s) => nonEmpty(s))
			.join('\n')
		push('letterHeader', 'Letter header', header)
		const signoff = [job.letter.signoff, job.letter.credentialLine].filter((s) => nonEmpty(s)).join('\n')
		push('letterSignoff', 'Letter sign-off', signoff)
	}

	// Tailored resume content for this profile (overrides applied), so a search
	// for a skill or bullet finds the profiles that actually show it.
	try {
		const preview = buildPreview(master, job)
		const contactParts = [
			preview.contact.fullName,
			preview.contact.email,
			preview.contact.phone,
			preview.contact.location,
			preview.contact.website,
			preview.contact.linkedin,
		].filter((s) => nonEmpty(s))
		if (contactParts.length) fields.push({ key: 'contact', label: 'Contact', value: contactParts.join('\n') })
		for (const item of preview.experience || []) {
			const value = [
				item.role,
				item.company,
				item.location,
				[item.startDate, item.endDate].filter(Boolean).join(' – '),
				item.bullets,
			]
				.filter((s) => nonEmpty(s))
				.join('\n')
			if (value.trim())
				fields.push({
					key: `exp:${item.id}`,
					label: `Experience · ${item.role || 'Role'} @ ${item.company || 'Company'}`,
					value,
				})
		}
		for (const item of preview.projects || []) {
			const value = [
				item.name,
				item.link,
				item.tech,
				[item.startDate, item.endDate].filter(Boolean).join(' – '),
				item.bullets,
			]
				.filter((s) => nonEmpty(s))
				.join('\n')
			if (value.trim()) fields.push({ key: `proj:${item.id}`, label: `Project · ${item.name || 'Untitled'}`, value })
		}
		for (const item of preview.education || []) {
			const value = [
				item.school,
				[item.degree, item.field].filter((s) => nonEmpty(s)).join(' · '),
				item.gpa ? `GPA ${item.gpa}` : '',
				item.details,
			]
				.filter((s) => nonEmpty(s))
				.join('\n')
			if (value.trim()) fields.push({ key: `edu:${item.id}`, label: `Education · ${item.school || 'School'}`, value })
		}
		for (const item of preview.skills || []) {
			const value = [item.category, item.items].filter((s) => nonEmpty(s)).join(': ')
			if (value.trim()) fields.push({ key: `skill:${item.id}`, label: `Skills · ${item.category || 'Group'}`, value })
		}
		for (const section of preview.customSections || []) {
			for (const item of section.items || []) {
				const value = [item.heading, item.sub, item.dates, item.body].filter((s) => nonEmpty(s)).join('\n')
				if (value.trim())
					fields.push({
						key: `custom:${item.id}`,
						label: `${section.title || 'Section'} · ${item.heading || 'Item'}`,
						value,
					})
			}
		}
	} catch {
		/* preview is best-effort — meta/letter matches still count */
	}
	return { kind: 'profile', id: job.id, title, subtitle, metaFields, fields }
}

/** Build the searchable corpus: one document per job plus one per notebook note. */
export function collectSearchDocuments(jobs: Job[], master: MasterResume): SearchDocument[] {
	const docs: SearchDocument[] = (jobs || []).map((job) => jobToDocument(job, master))
	for (const note of master?.notes || []) {
		const fields: SearchDocumentField[] = []
		if (nonEmpty(note.title)) fields.push({ key: 'title', label: 'Title', value: note.title })
		if (nonEmpty(note.body)) fields.push({ key: 'body', label: 'Body', value: note.body })
		if (!fields.length) continue
		docs.push({
			kind: 'note',
			id: note.id,
			title: note.title?.trim() || 'Untitled note',
			subtitle: 'Notebook note',
			fields,
		})
	}
	return docs
}

export interface WorkspaceSearchResult {
	profiles: SearchHit[]
	notes: SearchHit[]
	all: SearchHit[]
}

/** Search across job profiles and notebook notes (case- and whitespace-insensitive). */
export function searchWorkspace(jobs: Job[], master: MasterResume, query: string): WorkspaceSearchResult {
	const docs = collectSearchDocuments(jobs, master)
	const all = searchDocuments(docs, query)
	return {
		profiles: all.filter((h) => h.kind === 'profile'),
		notes: all.filter((h) => h.kind === 'note'),
		all,
	}
}
