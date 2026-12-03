/**
 * Resume serialization: one walk over the preview, two renderings.
 *
 * `walkPreview` is the single ordered section walk shared by every consumer.
 * `serializeResumeSnapshot` is the structured form fed to the agent prompt
 * (item ids, shown counts, field=value pairs, caps) and must stay byte-stable.
 * `serializeResumeText` is the plain, ATS-facing resume text.
 */

import type {
	ContentItem,
	CustomItem,
	EducationItem,
	ExperienceItem,
	Job,
	PreviewResume,
	ProjectItem,
	SkillGroup,
} from './types'

/** Field budget per value in the structured snapshot. */
export const RESUME_FIELD_CHARS = 1200

/** Items shown per section in the structured snapshot before the `… +N more` cap. */
export const SNAPSHOT_ITEM_CAP = 12

export type SectionViewKind = 'experience' | 'projects' | 'education' | 'skills' | 'custom'

/**
 * One ordered section of the resume. A discriminated union so both renderers
 * can switch on `kind` and get correctly typed items without casts.
 */
export type SectionView =
	| { kind: 'experience'; title: string; items: ExperienceItem[] }
	| { kind: 'projects'; title: string; items: ProjectItem[] }
	| { kind: 'education'; title: string; items: EducationItem[] }
	| { kind: 'skills'; title: string; items: SkillGroup[] }
	| { kind: 'custom'; title: string; items: CustomItem[] }

/**
 * The one ordered body-section walk: experience, projects, education, skills,
 * then each user-created section. Empty sections are included — renderers
 * decide how to present them (the snapshot shows `(none shown)`, the plain
 * text renderer omits them).
 */
export function walkPreview(preview: PreviewResume): SectionView[] {
	const sections: SectionView[] = [
		{ kind: 'experience', title: 'Experience', items: preview.experience ?? [] },
		{ kind: 'projects', title: 'Projects', items: preview.projects ?? [] },
		{ kind: 'education', title: 'Education', items: preview.education ?? [] },
		{ kind: 'skills', title: 'Skills', items: preview.skills ?? [] },
	]
	for (const custom of preview.customSections ?? []) {
		sections.push({ kind: 'custom', title: custom.title, items: custom.items ?? [] })
	}
	return sections
}

/** Trim, and shorten to `max` with a trailing ellipsis. Shared with the agent context. */
export function truncate(text: string, max: number): string {
	if (!text) return ''
	const clean = text.trim()
	if (clean.length <= max) return clean
	return `${clean.slice(0, max).trimEnd()}…`
}

/** Fields the structured snapshot reports per section kind. */
const SNAPSHOT_FIELDS: Record<SectionViewKind, string[]> = {
	experience: ['role', 'company', 'startDate', 'endDate', 'bullets'],
	projects: ['name', 'tech', 'bullets'],
	education: ['school', 'degree', 'field', 'details'],
	skills: ['category', 'items'],
	custom: ['heading', 'sub', 'dates', 'body'],
}

/** `key=value` pairs for one item, skipping empty fields. */
function snapshotFields(item: ContentItem, fields: string[]): string {
	return fields
		.map((field) => {
			const value = (item as unknown as Record<string, unknown>)[field]
			if (value === undefined || value === null || value === '') return null
			return `${field}=${truncate(String(value), RESUME_FIELD_CHARS)}`
		})
		.filter((part): part is string => Boolean(part))
		.join(' | ')
}

function pushSnapshotSection(lines: string[], heading: string, items: ContentItem[], fields: string[]): void {
	lines.push(`${heading} (${items.length} shown):`)
	if (!items.length) {
		lines.push('  (none shown)')
		return
	}
	for (const item of items.slice(0, SNAPSHOT_ITEM_CAP)) {
		lines.push(`  - id=${item.id} ${snapshotFields(item, fields)}`)
	}
	if (items.length > SNAPSHOT_ITEM_CAP) lines.push(`  … +${items.length - SNAPSHOT_ITEM_CAP} more`)
}

const SNAPSHOT_UNAVAILABLE = '(resume snapshot unavailable)'

/** The structured snapshot embedded in the agent's system prompt. */
export function serializeResumeSnapshot(job: Job, preview: PreviewResume): string
/**
 * Structured snapshot with the unresolved-preview fallback: `null` (or a walk
 * that throws) renders `(resume snapshot unavailable)` between the header and
 * the overrides count.
 */
export function serializeResumeSnapshot(job: Job, preview: PreviewResume | null): string
export function serializeResumeSnapshot(job: Job, preview: PreviewResume | null): string {
	const lines: string[] = []
	lines.push(`Target title: ${job.title || '(none)'}`)
	if (job.company || job.jobTitleTarget) {
		lines.push(`Target: ${[job.company, job.jobTitleTarget].filter(Boolean).join(' — ')}`)
	}
	lines.push(`Summary: ${truncate(job.summary || '(none)', 600)}`)
	if (!preview) {
		lines.push(SNAPSHOT_UNAVAILABLE)
	} else {
		try {
			for (const section of walkPreview(preview)) {
				const heading = section.kind === 'custom' ? `Custom/${section.title}` : section.title
				pushSnapshotSection(lines, heading, section.items, SNAPSHOT_FIELDS[section.kind])
			}
		} catch {
			lines.push(SNAPSHOT_UNAVAILABLE)
		}
	}
	lines.push(`Overrides: ${Object.keys(job.overrides || {}).length} customized item(s)`)
	return lines.join('\n')
}

// --- Plain, ATS-facing rendering -------------------------------------------------

/** Strip the markdown the resume editor emits (bold, inline code, links). */
function cleanInline(text: string): string {
	return (text || '')
		.replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')
		.replace(/\[([^\]]+)\]\(([^)]+)\)/g, '$1 ($2)')
		.replace(/\*\*(.+?)\*\*/g, '$1')
		.replace(/`([^`]+)`/g, '$1')
		.trim()
}

const LIST_MARKER = /^(?:[-*+•]|\d+[.)])\s+/

/**
 * Normalize a markdown field into plain lines. Existing list markers are
 * folded to `- `; `bullet` forces every non-empty line to be a bullet.
 */
function plainLines(text: string, bullet = false): string[] {
	return (text || '')
		.split(/\r?\n/)
		.map((line) => line.trim())
		.filter(Boolean)
		.map((line) => {
			const marked = LIST_MARKER.test(line)
			const body = cleanInline(line.replace(LIST_MARKER, ''))
			if (!body) return ''
			return bullet || marked ? `- ${body}` : body
		})
		.filter(Boolean)
}

/** `start – end`, or `start – Present` for a current role. */
function dateRange(start: string, end: string, current = false): string {
	const from = (start || '').trim()
	const to = (end || '').trim() || (current ? 'Present' : '')
	if (from && to) return from === to ? from : `${from} – ${to}`
	return from || to
}

/** `head (dates)` without stray separators when pieces are missing. */
function headLine(head: string, dates: string): string {
	const parts = [head.trim(), dates ? `(${dates})` : ''].filter(Boolean)
	return parts.join(' ')
}

function contactLines(preview: PreviewResume): string[] {
	const contact = preview.contact
	const lines: string[] = []
	const name = (contact?.fullName || '').trim()
	if (name) lines.push(name)
	const title = (contact?.title || '').trim()
	if (title) lines.push(title)
	const details = [contact?.email, contact?.phone, contact?.location, contact?.website, contact?.linkedin]
		.map((value) => (value || '').trim())
		.filter(Boolean)
		.join(' | ')
	if (details) lines.push(details)
	return lines
}

/** Join per-item line blocks with a blank line between entries. */
function joinItemBlocks(blocks: string[][]): string[] {
	const lines: string[] = []
	for (const block of blocks) {
		if (!block.length) continue
		if (lines.length) lines.push('')
		lines.push(...block)
	}
	return lines
}

function experienceLines(items: ExperienceItem[]): string[] {
	return joinItemBlocks(
		items.map((item) => {
			const lines: string[] = []
			const head = [item.role, item.company, item.location]
				.map((part) => part.trim())
				.filter(Boolean)
				.join(' — ')
			const line = headLine(head, dateRange(item.startDate, item.endDate, item.current))
			if (line) lines.push(line)
			lines.push(...plainLines(item.bullets, true))
			return lines
		}),
	)
}

function projectLines(items: ProjectItem[]): string[] {
	return joinItemBlocks(
		items.map((item) => {
			const lines: string[] = []
			const head = [item.name, item.tech]
				.map((part) => part.trim())
				.filter(Boolean)
				.join(' — ')
			const line = headLine(head, dateRange(item.startDate, item.endDate))
			if (line) lines.push(line)
			const link = cleanInline(item.link)
			if (link) lines.push(link)
			lines.push(...plainLines(item.bullets, true))
			return lines
		}),
	)
}

function educationLines(items: EducationItem[]): string[] {
	return joinItemBlocks(
		items.map((item) => {
			const lines: string[] = []
			const study = [item.degree, item.field]
				.map((part) => part.trim())
				.filter(Boolean)
				.join(' ')
			const head = [study, item.school.trim()].filter(Boolean).join(' — ')
			const parts = [
				headLine(head, dateRange(item.startDate, item.endDate)),
				item.gpa.trim() ? `GPA ${item.gpa.trim()}` : '',
			].filter(Boolean)
			if (parts.length) lines.push(parts.join(' '))
			lines.push(...plainLines(item.details))
			return lines
		}),
	)
}

function skillLines(items: SkillGroup[]): string[] {
	return items
		.map((item) => {
			const category = cleanInline(item.category)
			const skills = cleanInline(item.items)
			if (category && skills) return `${category}: ${skills}`
			return category || skills
		})
		.filter(Boolean)
}

function customLines(items: CustomItem[]): string[] {
	return joinItemBlocks(
		items.map((item) => {
			const lines: string[] = []
			const head = [item.heading, item.sub]
				.map((part) => part.trim())
				.filter(Boolean)
				.join(' — ')
			const line = headLine(head, (item.dates || '').trim())
			if (line) lines.push(line)
			lines.push(...plainLines(item.body))
			return lines
		}),
	)
}

/** Content lines for one walked section, before its heading. */
function sectionLines(section: SectionView): string[] {
	switch (section.kind) {
		case 'experience':
			return experienceLines(section.items)
		case 'projects':
			return projectLines(section.items)
		case 'education':
			return educationLines(section.items)
		case 'skills':
			return skillLines(section.items)
		case 'custom':
			return customLines(section.items)
	}
}

/**
 * Plain, ATS-facing resume text: contact block, summary, then every non-empty
 * section in resume order. Empty sections are omitted; markdown markers are
 * normalized away and bullets become `- ` lines.
 */
export function serializeResumeText(preview: PreviewResume): string {
	const blocks: string[] = []
	const header = contactLines(preview)
	if (header.length) blocks.push(header.join('\n'))
	const summary = plainLines(preview.contact?.summary || '')
	if (summary.length) blocks.push(['SUMMARY', ...summary].join('\n'))
	for (const section of walkPreview(preview)) {
		if (!section.items.length) continue
		const lines = sectionLines(section)
		if (!lines.length) continue
		const heading = section.title.trim().toUpperCase() || section.kind.toUpperCase()
		blocks.push([heading, ...lines].join('\n'))
	}
	return blocks.join('\n\n')
}
