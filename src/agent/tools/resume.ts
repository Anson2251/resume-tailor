import { Type } from '@earendil-works/pi-ai'
import type { AgentTool } from '@earendil-works/pi-agent-core'
import { readField } from '../../data/resume'
import type { ContentItem } from '../../data/types'
import { applyOverrides, buildPreview } from '../../data/workspace'
import { truncate } from '../context'
import { allMasterItems, err, fieldAllowed, masterGuard, ok, type ToolContext } from './types'

/**
 * Resume tools: the grounded read with hidden-item reporting, field rewrites,
 * the two add-item tools, and section visibility.
 */
export function resumeTools({ job, master, mutate }: ToolContext) {
	/** Master items of one section that are hidden on this job (overrides applied). */
	const hiddenItems = (section: string, sections: Record<string, unknown>): ContentItem[] => {
		const shown = new Set((sections[section] as ContentItem[] | undefined)?.map((item) => item.id) ?? [])
		const all: ContentItem[] = (() => {
			if (section === 'experience') return master.experience
			if (section === 'projects') return master.projects
			if (section === 'education') return master.education
			if (section === 'skills') return master.skills
			return master.customSections.find((s) => s.id === section)?.items ?? []
		})()
		return applyOverrides(
			all.filter((item) => !shown.has(item.id)),
			job.overrides,
		)
	}

	const readResume: AgentTool = {
		name: 'read_resume',
		label: 'Read resume',
		description:
			'Read the full tailored resume for the active job: title, summary, and every shown item with its id and fields. Pass section (experience|projects|education|skills or a custom section id) to narrow it. Pass includeHidden:true to also see Master items hidden on this job (overrides applied) — e.g. to suggest unhiding relevant ones with set_visibility.',
		parameters: Type.Object({
			section: Type.Optional(Type.String()),
			includeHidden: Type.Optional(Type.Boolean()),
		}),
		execute: async (_id, params) => {
			const p = params as { section?: string; includeHidden?: boolean }
			try {
				const preview = buildPreview(master, job)
				const sections: Record<string, unknown> = {
					experience: preview.experience,
					projects: preview.projects,
					education: preview.education,
					skills: preview.skills,
				}
				for (const custom of preview.customSections || []) sections[custom.id] = custom.items
				const payload: Record<string, unknown> = {
					title: job.title,
					summary: truncate(job.summary || '', 2000),
					overrides: Object.keys(job.overrides || {}).length,
					letter: {
						recipientTitle: job.letter?.recipientTitle || null,
						jobTitle: job.letter?.jobTitle || null,
						bodyChars: (job.letter?.body || '').length,
						body: truncate(job.letter?.body || '', 4000),
					},
				}
				if (p.section) {
					if (!(p.section in sections)) return err(`Unknown section "${p.section}".`)
					payload.section = p.section
					payload.items = sections[p.section]
					if (p.includeHidden === true) payload.hidden = hiddenItems(p.section, sections)
				} else {
					payload.shownCounts = {
						experience: preview.experience.length,
						projects: preview.projects.length,
						education: preview.education.length,
						skills: preview.skills.length,
					}
					payload.sections = sections
					if (p.includeHidden === true) {
						const hidden: Record<string, unknown> = {}
						for (const key of Object.keys(sections)) hidden[key] = hiddenItems(key, sections)
						payload.hiddenCounts = Object.fromEntries(
							Object.entries(hidden).map(([key, items]) => [key, (items as unknown[]).length]),
						)
						payload.hidden = hidden
					}
				}
				return ok(JSON.stringify(payload), {})
			} catch (e) {
				return err(`Could not read the resume: ${e instanceof Error ? e.message : String(e)}`)
			}
		},
	}

	const rewriteField: AgentTool = {
		name: 'propose_bullet_rewrite',
		label: 'Rewrite field',
		description:
			'Rewrite one resume field (e.g. experience bullets, project highlights). On a job this saves a per-job override; on Master it refines the shared wording for every job. Get valid item ids from read_resume first.',
		parameters: Type.Object({ itemId: Type.String(), field: Type.String(), value: Type.String() }),
		execute: async (_id, params) => {
			const p = params as { itemId: string; field: string; value: string }
			if (!p.itemId || !p.field || typeof p.value !== 'string') {
				return err('itemId, field and value are all required.')
			}
			if (p.value.length > 8000) return err('Value is too long (max 8000 chars). Keep rewrites concise.')
			const check = fieldAllowed(p.itemId, p.field, master)
			if ('error' in check) return err(check.error)
			const found = allMasterItems(master).get(p.itemId)
			const before = found ? readField(found.item, p.field) : undefined
			const overrideBefore = job.overrides?.[p.itemId]?.[p.field]
			mutate.applyOverride(p.itemId, { [p.field]: p.value })
			return ok(
				`Override applied: ${p.itemId}.${p.field} (${String(before ?? '').length} → ${p.value.length} chars).`,
				{
					itemId: p.itemId,
					field: p.field,
					before: overrideBefore ?? before ?? null,
					after: p.value,
				},
			)
		},
	}

	/** Short text fields (role, company, dates…) share one cap; bullets get the rewrite-sized budget. */
	const SHORT_FIELD_CHARS = 160
	const BULLETS_CHARS = 8000

	const asText = (value: unknown): string => (typeof value === 'string' ? value : '')

	function cleanShort(value: unknown, label: string): string | { error: string } {
		const text = asText(value).trim()
		if (text.length > SHORT_FIELD_CHARS) return { error: `"${label}" is too long (max ${SHORT_FIELD_CHARS} chars).` }
		return text
	}

	const addExperienceItem: AgentTool = {
		name: 'add_experience_item',
		label: 'Add experience',
		description:
			'Add one new experience entry to the Master resume (shown on the active job). Only add facts the user gave you — never invent employers, dates, metrics, or outcomes. Ask the user to supply the true facts first and only call this after they confirm.',
		parameters: Type.Object({
			role: Type.String(),
			company: Type.String(),
			location: Type.Optional(Type.String()),
			startDate: Type.Optional(Type.String()),
			endDate: Type.Optional(Type.String()),
			current: Type.Optional(Type.Boolean()),
			bullets: Type.Optional(Type.String()),
		}),
		execute: async (_id, params) => {
			const p = params as {
				role: unknown
				company: unknown
				location?: unknown
				startDate?: unknown
				endDate?: unknown
				current?: unknown
				bullets?: unknown
			}
			const role = asText(p.role).trim()
			const company = asText(p.company).trim()
			if (!role) return err('role is required — only add experience the user told you about.')
			if (!company) return err('company is required — only add experience the user told you about.')
			const fields: Record<string, string | boolean> = { role, company }
			for (const [key, label] of [
				['location', 'location'],
				['startDate', 'startDate'],
				['endDate', 'endDate'],
			] as const) {
				const cleaned = cleanShort(p[key], label)
				if (typeof cleaned !== 'string') return err(cleaned.error)
				if (cleaned) fields[key] = cleaned
			}
			const bullets = asText(p.bullets)
			if (bullets.length > BULLETS_CHARS)
				return err(`bullets are too long (max ${BULLETS_CHARS} chars). Keep them concise.`)
			if (bullets.trim()) fields.bullets = bullets
			if (p.current === true) fields.current = true
			const id = mutate.addItem('experience', fields)
			if (!id) return err('Could not add the experience entry.')
			return ok(`Experience added: "${role}" at "${company}" (id=${id}). Saved to Master and shown on this job.`, {
				id,
				section: 'experience',
			})
		},
	}

	const addProjectItem: AgentTool = {
		name: 'add_project_item',
		label: 'Add project',
		description:
			'Add one new project entry to the Master resume (shown on the active job). Only add facts the user gave you — never invent names, tech, dates, or outcomes. Ask the user to supply the true facts first and only call this after they confirm.',
		parameters: Type.Object({
			name: Type.String(),
			link: Type.Optional(Type.String()),
			tech: Type.Optional(Type.String()),
			startDate: Type.Optional(Type.String()),
			endDate: Type.Optional(Type.String()),
			bullets: Type.Optional(Type.String()),
		}),
		execute: async (_id, params) => {
			const p = params as {
				name: unknown
				link?: unknown
				tech?: unknown
				startDate?: unknown
				endDate?: unknown
				bullets?: unknown
			}
			const name = asText(p.name).trim()
			if (!name) return err('name is required — only add projects the user told you about.')
			const fields: Record<string, string | boolean> = { name }
			for (const [key, label] of [
				['link', 'link'],
				['tech', 'tech'],
				['startDate', 'startDate'],
				['endDate', 'endDate'],
			] as const) {
				const cleaned = cleanShort(p[key], label)
				if (typeof cleaned !== 'string') return err(cleaned.error)
				if (cleaned) fields[key] = cleaned
			}
			const bullets = asText(p.bullets)
			if (bullets.length > BULLETS_CHARS)
				return err(`bullets are too long (max ${BULLETS_CHARS} chars). Keep them concise.`)
			if (bullets.trim()) fields.bullets = bullets
			const id = mutate.addItem('projects', fields)
			if (!id) return err('Could not add the project entry.')
			return ok(`Project added: "${name}" (id=${id}). Saved to Master and shown on this job.`, {
				id,
				section: 'projects',
			})
		},
	}

	const setVisibility: AgentTool = {
		name: 'set_visibility',
		label: 'Set visibility',
		description:
			'Set which item ids are shown for one resume section. Get current ids from read_resume. Hiding more than half pops a confirmation dialog and waits for the user.',
		parameters: Type.Object({ section: Type.String(), ids: Type.Array(Type.String()) }),
		execute: async (_id, params) => {
			const p = params as { section: string; ids: string[] }
			const blocked = masterGuard(job)
			if (blocked) return blocked
			const view = job.view as unknown as Record<string, string[]>
			const shown = view[p.section]
			if (!Array.isArray(shown)) {
				return err(`Unknown section "${p.section}". Use a repeatable section id from read_resume (not "summary").`)
			}
			const byId = allMasterItems(master)
			const unknown = p.ids.filter((id) => !byId.has(id))
			if (unknown.length) return err(`Unknown item ids: ${unknown.join(', ')}.`)
			const wrongSection = p.ids.filter((id) => byId.get(id)?.section !== p.section)
			if (wrongSection.length) {
				return err(`These ids do not belong to section "${p.section}": ${wrongSection.join(', ')}.`)
			}
			if (shown.length > 0 && p.ids.length < shown.length / 2) {
				const hidden = shown.length - p.ids.length
				const confirmed = await mutate.confirmHide(hidden, shown.length)
				if (!confirmed) {
					return ok(`Cancelled: hiding ${hidden} of ${shown.length} items was declined — nothing changed.`, {
						cancelled: true,
						section: p.section,
					})
				}
				const removed = shown.filter((id) => !p.ids.includes(id))
				const added = p.ids.filter((id) => !shown.includes(id))
				mutate.setVisibility(p.section, p.ids)
				return ok(
					`Visibility updated for ${p.section} (confirmed): ${p.ids.length} shown (+${added.length}/-${removed.length}).`,
					{ section: p.section, added, removed, confirmed: true },
				)
			}
			const removed = shown.filter((id) => !p.ids.includes(id))
			const added = p.ids.filter((id) => !shown.includes(id))
			mutate.setVisibility(p.section, p.ids)
			return ok(`Visibility updated for ${p.section}: ${p.ids.length} shown (+${added.length}/-${removed.length}).`, {
				section: p.section,
				added,
				removed,
			})
		},
	}

	return { readResume, rewriteField, addExperienceItem, addProjectItem, setVisibility }
}
