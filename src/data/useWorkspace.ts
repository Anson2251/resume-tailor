import { computed, reactive, ref, watch } from 'vue'
import { getStore } from './store'
import { SECTION_FACTORY, appendMasterItem, blankCustomItem, isSectionKey, uid, writeField } from './resume'
import { blankJob, blankWorkspace, cloneJob, migrate, sampleWorkspace } from './workspace'
import { patchNoteInList } from '../agent/tools'
import type { JobMutations } from '../agent/tools'
import type { ContentItem, ExperienceItem, Job, MasterResume, MemoryNote, Profile, ProjectItem } from './types'

/**
 * The workspace store (F1): one module-level singleton for reactive workspace
 * state and every mutation of it. Not to be confused with `data/store/`, which
 * is the persistence backend (SQLite / IndexedDB).
 *
 * App.vue keeps layout, panes, dialogs, print/export and the settings
 * bootstrap; everything that changes resume content lives here (see 0.3.0 §F1).
 */

/** Normalized workspace as persisted: v3 contract plus the legacy profiles mirror. */
export type WorkspaceData = ReturnType<typeof blankWorkspace>

const workspace = reactive<WorkspaceData>(blankWorkspace())

const activeJob = computed(() => workspace.jobs.find((j) => j.id === workspace.activeJobId) || workspace.jobs[0])

/** Alias: form/preview components consume the Job as a Profile (Job extends Profile). */
const activeProfile = computed(() => activeJob.value)

// --- Persistence -----------------------------------------------------------

let loaded = false
let persistTimer: ReturnType<typeof setTimeout> | null = null

/** Flip the persistence gate on: only called once the initial restore finished. */
export function markWorkspaceLoaded(): void {
	loaded = true
}

/** Plain-JSON copy of the workspace, safe to persist or put in a zip export. */
export function workspaceSnapshot(): WorkspaceData {
	return JSON.parse(JSON.stringify(workspace)) as WorkspaceData
}

export async function persistWorkspaceNow(): Promise<void> {
	if (!loaded) return
	// jobs is the source of truth; mirror into legacy profiles so old
	// readers stay compatible.
	workspace.profiles.splice(0, workspace.profiles.length, ...workspace.jobs)
	workspace.activeProfileId = workspace.activeJobId
	try {
		await getStore().setDoc('workspace', workspaceSnapshot())
	} catch {
		/* store write failed — ignore, next save will retry */
	}
}

// One debounced funnel for workspace writes on both platforms, so token
// streaming into a chat draft coalesces instead of hammering the store.
export function schedulePersist(): void {
	if (!loaded) return
	if (persistTimer !== null) clearTimeout(persistTimer)
	persistTimer = setTimeout(() => {
		persistTimer = null
		void persistWorkspaceNow()
	}, 300)
}

// --- Whole-workspace replacement ------------------------------------------

/** Restore a stored doc. `null` means first run → sample data. */
export function restoreWorkspace(raw: unknown | null): void {
	const restored = raw ? migrate(raw) : null
	Object.assign(workspace, restored ?? sampleWorkspace())
}

export function clearWorkspace(): void {
	Object.assign(workspace, blankWorkspace())
}

// --- Jobs ------------------------------------------------------------------

export interface NewJobPayload {
	company: string
	role: string
}

/** Create a job from the active profile's current styling and content view. */
export function createJob(payload: NewJobPayload): Job {
	const from = activeProfile.value
	const name = payload.role || payload.company || `Job ${workspace.jobs.length}`
	// A new job starts with all master content shown, and the current
	// title/summary/template/accent/paper/sections as its starting point.
	const job = blankJob(name, workspace.master, {
		template: from.template,
		accent: from.accent,
		font: from.font,
		columns: from.columns,
		density: from.density,
		paperSize: from.paperSize,
		title: from.title,
		summary: from.summary,
		sections: JSON.parse(JSON.stringify(from.sections ?? [])),
		company: payload.company,
		jobTitleTarget: payload.role,
	})
	workspace.jobs.push(job)
	workspace.profiles.push(job)
	workspace.activeJobId = job.id
	workspace.activeProfileId = job.id
	return job
}

/**
 * Duplicate a job (fresh conversations, same tailoring). Returns the copy plus
 * the id it came from so the caller can copy the JD blob bytes.
 */
export function duplicateJob(id: string): { copy: Job; sourceId: string } | null {
	const source = workspace.jobs.find((j) => j.id === id) || activeJob.value
	if (!source) return null
	const copy = cloneJob(source)
	workspace.jobs.push(copy)
	workspace.profiles.push(copy)
	workspace.activeJobId = copy.id
	workspace.activeProfileId = copy.id
	return { copy, sourceId: source.id }
}

export interface JobUpdatePayload {
	id: string
	name: string
	company: string
	role: string
}

export function updateJob(payload: JobUpdatePayload): void {
	const job = workspace.jobs.find((j) => j.id === payload.id)
	if (!job) return
	// Master carries shared content only — no company/role to edit.
	if (job.kind === 'master') {
		if (payload.name) job.name = payload.name
		return
	}
	if (payload.name) job.name = payload.name
	job.company = payload.company
	job.jobTitleTarget = payload.role
}

// --- Job removal + undo ----------------------------------------------------

export interface WorkspaceUndoSnapshot {
	jobs: Job[]
	activeJobId: string
}

const undoSnapshot = ref<WorkspaceUndoSnapshot | null>(null)
let undoTimer: ReturnType<typeof setTimeout> | null = null
let undoExpiredHandler: (() => void) | null = null

/** Called after the 5s undo window closes (the caller prunes orphaned JD blobs). */
export function onUndoExpired(handler: () => void): void {
	undoExpiredHandler = handler
}

/** Remove a job now, keeping a 5s undo snapshot. Returns false for Master. */
export function removeJobNow(index: number, id: string): boolean {
	const job = workspace.jobs[index]
	if (!job || job.kind === 'master') return false
	undoSnapshot.value = {
		jobs: JSON.parse(JSON.stringify(workspace.jobs)) as Job[],
		activeJobId: workspace.activeJobId,
	}
	if (undoTimer !== null) clearTimeout(undoTimer)
	undoTimer = setTimeout(() => {
		undoSnapshot.value = null
		undoExpiredHandler?.()
	}, 5000)
	workspace.jobs.splice(index, 1)
	workspace.profiles.splice(
		workspace.profiles.findIndex((p) => p.id === id),
		1,
	)
	if (workspace.activeJobId === id) {
		workspace.activeJobId = workspace.jobs[0].id
		workspace.activeProfileId = workspace.jobs[0].id
	}
	return true
}

export function undoRemove(): void {
	if (!undoSnapshot.value) return
	const snap = undoSnapshot.value
	undoSnapshot.value = null
	if (undoTimer !== null) {
		clearTimeout(undoTimer)
		undoTimer = null
	}
	workspace.jobs.splice(0, workspace.jobs.length, ...snap.jobs)
	workspace.profiles.splice(0, workspace.profiles.length, ...snap.jobs)
	workspace.activeJobId = snap.activeJobId
	workspace.activeProfileId = snap.activeJobId
}

// --- Master items ----------------------------------------------------------

export function findItemList(key: string): ContentItem[] | undefined {
	if (isSectionKey(key)) return workspace.master[key]
	return workspace.master.customSections.find((s) => s.id === key)?.items
}

function viewOrderFor(profile: Profile, key: string): string[] | undefined {
	if (isSectionKey(key)) return profile.view[key]
	return profile.view.custom?.[key]
}

/** Show a master item on a job's view at the end of its section (idempotent). */
function showItemOnJob(job: Job, section: 'experience' | 'projects', id: string): void {
	const view = job.view[section]
	if (Array.isArray(view) && !view.includes(id)) view.push(id)
}

/** Add a blank item to a master section and show it on the active profile. */
export function addBlankItem(key: string): void {
	if (isSectionKey(key)) {
		const item = SECTION_FACTORY[key]()
		appendMasterItem(workspace.master, key, item)
		// Show the new item on the active profile, at the end of the section.
		activeProfile.value.view[key].push(item.id)
		return
	}
	const section = workspace.master.customSections.find((s) => s.id === key)
	if (!section) return
	const item = blankCustomItem()
	section.items.push(item)
	// Show the new item on the active profile, at the end of the section.
	const custom = (activeProfile.value.view.custom ??= {})
	;(custom[key] ??= []).push(item.id)
}

/**
 * Append a filled experience/project item (Mira's add tools) to the shared
 * Master and show it on `job`. Returns the new id, or null for other sections.
 */
export function addItemWithFields(
	job: Job,
	section: 'experience' | 'projects',
	fields: Record<string, string | boolean>,
): string | null {
	const text = (value: unknown): string => (typeof value === 'string' ? value : '')
	const id = uid()
	if (section === 'experience') {
		const item: ExperienceItem = {
			id,
			role: text(fields.role),
			company: text(fields.company),
			location: text(fields.location),
			startDate: text(fields.startDate),
			endDate: text(fields.endDate),
			current: fields.current === true,
			bullets: text(fields.bullets),
		}
		workspace.master.experience.push(item)
	} else if (section === 'projects') {
		const item: ProjectItem = {
			id,
			name: text(fields.name),
			link: text(fields.link),
			tech: text(fields.tech),
			startDate: text(fields.startDate),
			endDate: text(fields.endDate),
			bullets: text(fields.bullets),
		}
		workspace.master.projects.push(item)
	} else {
		return null
	}
	showItemOnJob(job, section, id)
	return id
}

/** Remove an item from the master and from every job's view + overrides. */
export function removeItem({ key, id }: { key: string; id: string }): void {
	const list = findItemList(key)
	const index = list?.findIndex((item) => item.id === id) ?? -1
	if (index !== -1) list?.splice(index, 1)
	// Remove references from every job so no dangling ids are saved.
	for (const profile of workspace.jobs) {
		const order = viewOrderFor(profile, key)
		const i = order?.indexOf(id) ?? -1
		if (i !== -1) order?.splice(i, 1)
		if (profile.overrides) delete profile.overrides[id]
	}
}

// --- User-created sections -------------------------------------------------

/** Create a section on the master and show it on every job. */
export function createSection(title: string): void {
	const section = { id: uid(), title, items: [blankCustomItem()] }
	workspace.master.customSections.push(section)
	// Every job gets the new section (shown, at the end) under its name.
	for (const profile of workspace.jobs) {
		profile.sections.push({ id: section.id, title, visible: true, direction: 'col' as const })
		const custom = (profile.view.custom ??= {})
		custom[section.id] = section.items.map((item) => item.id)
	}
}

/** Remove a custom section from the master and every job. */
export function removeSectionNow(index: number, id: string, itemIds: Set<string>): void {
	workspace.master.customSections.splice(index, 1)
	// Remove references from every job so no dangling ids are saved.
	for (const profile of workspace.jobs) {
		profile.sections = (profile.sections || []).filter((s) => s.id !== id)
		if (profile.view.custom) delete profile.view.custom[id]
		if (profile.overrides) for (const itemId of itemIds) delete profile.overrides[itemId]
	}
}

// --- Tailoring workflow ----------------------------------------------------

/** Explicit "analysis done" declaration: the user's button or Mira's mark_analyzed tool. */
export function markJobAnalyzed(job: Job, by: 'user' | 'mira'): void {
	job.workflow = {
		...(job.workflow || { analyzed: false, analyzedBy: null, ready: false }),
		analyzed: true,
		analyzedBy: by,
	}
}

/** Explicit "ready to export" declaration — never inferred. */
export function markJobReady(job: Job): void {
	job.workflow = { ...(job.workflow || { analyzed: false, analyzedBy: null, ready: false }), ready: true }
}

// --- Overrides -------------------------------------------------------------

/** Drop every per-job override on the active profile. */
export function resetOverrides(): void {
	activeProfile.value.overrides = {}
}

// --- Agent write surface ----------------------------------------------------

/** Find a master item by id across standard and custom sections. */
function masterItem(master: MasterResume, id: string): ContentItem | undefined {
	for (const key of ['experience', 'projects', 'education', 'skills'] as const) {
		const found = master[key].find((item) => item.id === id)
		if (found) return found
	}
	for (const section of master.customSections || []) {
		const found = (section.items || []).find((item) => item.id === id)
		if (found) return found
	}
	return undefined
}

/**
 * The domain write surface Mira's tools call (F1b). Domain mutations live here
 * so AgentPanel holds no copy of them; the panel supplies only `confirmHide`,
 * because that is a UI dialog.
 */
export function jobMutations(job: Job, master: MasterResume): Omit<JobMutations, 'confirmHide'> {
	return {
		applyOverride: (itemId, patch) => {
			if (job.kind === 'master') {
				const item = masterItem(master, itemId)
				if (!item) return
				for (const [field, value] of Object.entries(patch)) writeField(item, field, value)
				return
			}
			job.overrides[itemId] = { ...(job.overrides[itemId] || {}), ...patch }
		},
		addItem: (section, fields) => addItemWithFields(job, section, fields),
		setCoverLetter: (text) => {
			job.letter.body = text
		},
		setLetterField: (field, value) => {
			const letter = job.letter as unknown as Record<string, unknown>
			if (field in letter) letter[field] = value
		},
		setVisibility: (section, ids) => {
			const view = job.view as unknown as Record<string, unknown>
			if (section === 'custom') return
			if (Array.isArray(view[section])) view[section] = ids
		},
		setTitle: (title) => {
			job.title = title
		},
		setSummary: (summary) => {
			job.summary = summary
		},
		saveNote: ({ id, title, body }) => {
			const notes = (master.notes ??= [])
			const cleanId = typeof id === 'string' ? id.trim() : ''
			const cleanTitle = title.trim().slice(0, 120)
			const cleanBody = body.slice(0, 8000)
			let note: MemoryNote | undefined = cleanId ? notes.find((n) => n.id === cleanId) : undefined
			note ??= notes.find((n) => (n.title || '').trim() === cleanTitle && cleanTitle !== '')
			if (note) {
				note.title = cleanTitle
				note.body = cleanBody
				note.updatedAt = Date.now()
				return note
			}
			const fresh = {
				id: cleanId || `note-${Date.now()}-${Math.floor(Math.random() * 1e9)}`,
				title: cleanTitle,
				body: cleanBody,
				updatedAt: Date.now(),
			}
			notes.push(fresh)
			return fresh
		},
		deleteNote: (id) => {
			const notes = master.notes || []
			const index = notes.findIndex((n) => n.id === id)
			if (index === -1) return false
			notes.splice(index, 1)
			return true
		},
		patchNote: (id, search, replace) => patchNoteInList((master.notes ??= []), id, search, replace),
		markAnalyzed: (by) => markJobAnalyzed(job, by),
	}
}

// --- Composable ------------------------------------------------------------

let watching = false

/**
 * Access the singleton store. The first call installs the deep persistence
 * watch; both App and AgentPanel must see the same objects, so this is never
 * per-call state.
 */
export function useWorkspace() {
	if (!watching) {
		watching = true
		watch(workspace, schedulePersist, { deep: true })
		// Keep the legacy profile pointer aligned when the rail switches jobs.
		watch(
			() => workspace.activeJobId,
			(id) => {
				workspace.activeProfileId = id
			},
		)
	}
	return {
		workspace,
		activeJob,
		activeProfile,
		undoSnapshot,
	}
}
